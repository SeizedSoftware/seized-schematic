//! Free routing and pipings (T8.20, ADR-0136; spec RTE-021, MFG-046, FLU-034): a connection
//! routed along its own curve outside the routing path network, a pipe along an orthogonal
//! piping run with 90° elbows, and the editing of runs: segments, bending positions and
//! bend radii.

use crate::command::Change;
use crate::connection::{self, ConnectionRef, End};
use crate::device_tag::Completion;
use crate::object::{Document, Object, ObjectId};
use crate::placement3d as p3;
use crate::route3d::{EndPoint, Options, Route};
use crate::routing_aids3d::{self as ra, CurvePoint};
use crate::routing3d as r3;
use crate::value::Value;
use seized_geom::view3d::{Vec3, v3};

/// On a curve or piping run: the connection it routes freely.
pub const CONNECTION_KEY: &str = "free_route3d_connection";
/// A piping run (MFG-046): axis-parallel segments joined by elbows.
pub const RUN_CLASS: &str = "piping_run3d";
pub const RUN_POINTS_KEY: &str = "piping_run3d_points";
/// The elbows' bend radii, mm, blank-separated; 0 for the default.
pub const RADII_KEY: &str = "piping_run3d_radii";
/// How far a piping run leaves and enters its connection points straight, mm.
pub const STUB: f64 = 20.0;
/// The part's lower bending radius limit (MFG-046).
pub const MIN_RADIUS_KEY: &str = "part.min_bending_radius";

/// Whether `o` is a curve or piping run of one connection.
pub fn is_free(o: &Object) -> bool {
    !o.text(CONNECTION_KEY).is_empty()
}

/// The curve or piping run routing connection `k` freely.
pub fn shape_of(doc: &Document, k: ObjectId) -> Option<&Object> {
    let id = k.to_string();
    doc.of_class(ra::CURVE_CLASS)
        .chain(doc.of_class(RUN_CLASS))
        .find(|o| o.text(CONNECTION_KEY) == id)
}

/// The line of curve or piping run `o`; none for anything else.
pub fn shape_line(o: &Object) -> Option<Vec<Vec3>> {
    let line = match o.class.as_str() {
        ra::CURVE_CLASS => ra::polyline(&ra::curve_points(o)),
        RUN_CLASS => Run::of(o).points,
        _ => return None,
    };
    (line.len() > 1).then_some(line)
}

/// Whether connection `k` is a pipe (MFG-046), which runs orthogonally.
pub fn is_pipe(k: &Object) -> bool {
    k.text(connection::DEFINITION_KEY).rsplit('/').next() == Some("pipe")
}

/// The free curve from `ps` leaving along `ds` to `pt` entering against `dt` (RTE-021):
/// both end gradients scaled to the distance between the ends, and one control point
/// midway between the points a third of that distance out along each end's direction, its
/// gradient taken from its neighbours (a curve has at least three points, RTE-014).
pub fn initial_curve(ps: Vec3, ds: Vec3, pt: Vec3, dt: Vec3) -> Vec<CurvePoint> {
    let span = (pt - ps).length().max(1.0);
    let unit = |d: Vec3| d * (1.0 / d.length().max(1e-12));
    let middle = ((ps + unit(ds) * (span / 3.0)) + (pt + unit(dt) * (span / 3.0))) * 0.5;
    vec![
        CurvePoint {
            at: ps,
            gradient: unit(ds) * span,
            bending: 1.0,
        },
        CurvePoint::at(middle),
        CurvePoint {
            at: pt,
            gradient: unit(dt) * -span,
            bending: 1.0,
        },
    ]
}

/// The nearest axis to `d`, as a unit vector with its sign.
fn axis(d: Vec3) -> Vec3 {
    let (x, y, z) = (d.x.abs(), d.y.abs(), d.z.abs());
    if x >= y && x >= z {
        v3(d.x.signum(), 0.0, 0.0)
    } else if y >= z {
        v3(0.0, d.y.signum(), 0.0)
    } else {
        v3(0.0, 0.0, d.z.signum())
    }
}

/// Drops repeated points and the middle of three collinear ones.
pub(crate) fn simplify(points: Vec<Vec3>) -> Vec<Vec3> {
    let mut out: Vec<Vec3> = Vec::new();
    for p in points {
        if out.last().is_some_and(|q| (*q - p).length() < 1e-6) {
            continue;
        }
        if out.len() >= 2 {
            let (a, b) = (out[out.len() - 2], out[out.len() - 1]);
            let (u, w) = (b - a, p - b);
            if u.cross(w).length() < 1e-6 * u.length().max(1.0) * w.length().max(1.0)
                && u.dot(w) > 0.0
            {
                out.pop();
            }
        }
        out.push(p);
    }
    out
}

/// The orthogonal piping run from `ps` leaving along `ds` to `pt` entering against `dt`
/// (MFG-046): a stub out of each point, then X, Y and Z in turn.
pub fn orthogonal_run(ps: Vec3, ds: Vec3, pt: Vec3, dt: Vec3) -> Vec<Vec3> {
    let a = ps + axis(ds) * STUB;
    let b = pt + axis(dt) * STUB;
    let mut pts = vec![ps, a];
    let mut at = a;
    for k in 0..3 {
        let mut next = at;
        match k {
            0 => next.x = b.x,
            1 => next.y = b.y,
            _ => next.z = b.z,
        }
        pts.push(next);
        at = next;
    }
    pts.push(pt);
    simplify(pts)
}

/// A piping run's points and its elbows' radii.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub points: Vec<Vec3>,
    /// One per elbow (interior point), mm; 0 for the default.
    pub radii: Vec<f64>,
}

impl Run {
    pub fn new(points: Vec<Vec3>) -> Run {
        let n = points.len().saturating_sub(2);
        Run {
            points,
            radii: vec![0.0; n],
        }
    }

    pub fn of(o: &Object) -> Run {
        let points: Vec<Vec3> = o
            .text(RUN_POINTS_KEY)
            .split(';')
            .filter_map(|p| {
                let mut it = p.split(',').map(|x| x.trim().parse::<f64>());
                Some(v3(it.next()?.ok()?, it.next()?.ok()?, it.next()?.ok()?))
            })
            .collect();
        let n = points.len().saturating_sub(2);
        let mut radii: Vec<f64> = o
            .text(RADII_KEY)
            .split_whitespace()
            .filter_map(|r| r.parse().ok())
            .collect();
        radii.resize(n, 0.0);
        Run { points, radii }
    }

    fn values(&self) -> [(&'static str, Value); 2] {
        [
            (
                RUN_POINTS_KEY,
                Value::Text(
                    self.points
                        .iter()
                        .map(|p| format!("{:.3},{:.3},{:.3}", p.x, p.y, p.z))
                        .collect::<Vec<_>>()
                        .join(";"),
                ),
            ),
            (
                RADII_KEY,
                Value::Text(
                    self.radii
                        .iter()
                        .map(|r| format!("{r}"))
                        .collect::<Vec<_>>()
                        .join(" "),
                ),
            ),
        ]
    }

    /// The changes storing it on run `id`.
    pub fn set(&self, id: ObjectId) -> Vec<Change> {
        self.values()
            .into_iter()
            .map(|(k, v)| Change::set(id, k, v))
            .collect()
    }

    /// The number of elbows.
    pub fn elbows(&self) -> usize {
        self.points.len().saturating_sub(2)
    }

    /// The directions elbow `e` leads from and to, and the angle between them, rad.
    fn turn(&self, e: usize) -> Option<(Vec3, Vec3, f64)> {
        let [a, p, b] = self.points.get(e..e + 3)?.try_into().ok()?;
        let (u, w): (Vec3, Vec3) = ((p - a).normalized(), (b - p).normalized());
        Some((u, w, u.dot(w).clamp(-1.0, 1.0).acos()))
    }

    /// The angle elbow `e` turns the pipe by, degrees.
    pub fn angle(&self, e: usize) -> Option<f64> {
        Some(self.turn(e)?.2.to_degrees())
    }

    /// The unit direction from elbow `e` to the inside of its bend; none where the pipe
    /// runs straight through.
    pub fn inward(&self, e: usize) -> Option<Vec3> {
        let (u, w, _) = self.turn(e)?;
        let d = w - u;
        (d.length() > 1e-6).then(|| d.normalized())
    }

    /// The bend of elbow `e` at `radius`: the points of its arc.
    pub fn arc(&self, e: usize, radius: f64) -> Option<Vec<Vec3>> {
        const STEPS: u32 = 12;
        let (u, w, turn) = self.turn(e)?;
        let start = self.points[e + 1] - u * (radius * (turn / 2.0).tan());
        let across = (w - u * u.dot(w)).normalized();
        Some(
            (0..=STEPS)
                .map(|k| turn * f64::from(k) / f64::from(STEPS))
                .map(|t| start + u * (radius * t.sin()) + across * (radius * (1.0 - t.cos())))
                .collect(),
        )
    }

    /// The length along the run, mm: an elbow of radius r that turns by the angle a shortens
    /// the corner by 2r·tan(a/2) − ra, at 90° 2r − πr/2 (ADR-0136); `default` stands for
    /// radius 0.
    pub fn length(&self, default: f64) -> f64 {
        let straight: f64 = self.points.windows(2).map(|w| (w[1] - w[0]).length()).sum();
        let arcs: f64 = self
            .radii
            .iter()
            .enumerate()
            .filter_map(|(e, r)| {
                let r = if *r > 0.0 { *r } else { default };
                let turn = self.turn(e)?.2;
                Some(2.0 * r * (turn / 2.0).tan() - r * turn)
            })
            .sum();
        straight - arcs
    }

    fn axis_parallel(a: Vec3, b: Vec3) -> bool {
        let d = b - a;
        [d.x, d.y, d.z].iter().filter(|c| c.abs() > 1e-6).count() <= 1
    }

    /// Change bending positions (MFG-046): segment `k` (points k and k+1) moved by `delta`
    /// along one axis, its neighbours stretching. Not the first or last segment, and only
    /// while the neighbours that are axis-parallel stay so.
    pub fn move_segment(&self, k: usize, delta: Vec3) -> Result<Run, String> {
        let n = self.points.len();
        if k == 0 || k + 2 >= n {
            return Err("The first and last segments end in connection points".into());
        }
        if !Run::axis_parallel(v3(0.0, 0.0, 0.0), delta) {
            return Err("Move along X, Y or Z".into());
        }
        let mut out = self.clone();
        out.points[k] = out.points[k] + delta;
        out.points[k + 1] = out.points[k + 1] + delta;
        let skewed = |j: usize| {
            Run::axis_parallel(self.points[j], self.points[j + 1])
                && !Run::axis_parallel(out.points[j], out.points[j + 1])
        };
        if skewed(k - 1) || skewed(k + 1) {
            return Err("The neighbouring segments would not stay axis-parallel".into());
        }
        Ok(out)
    }

    /// Elbow `e` moved by `delta` along the axis of the segment before or after it
    /// (MFG-046): the segment on its other side goes with it.
    pub fn move_elbow(&self, e: usize, delta: Vec3) -> Result<Run, String> {
        let (u, w, _) = self.turn(e).ok_or("No such elbow")?;
        let along = |d: Vec3| d.cross(delta).length() < 1e-6 * delta.length().max(1.0);
        if along(u) {
            self.move_segment(e + 1, delta)
        } else if along(w) {
            self.move_segment(e, delta)
        } else {
            Err("Move an elbow along one of its segments".into())
        }
    }

    /// Elbow `e` turning the pipe by `degrees` (MFG-046): it moves along the segment before
    /// it, and the segment after it runs from there to where it ended.
    pub fn set_angle(&self, e: usize, degrees: f64) -> Result<Run, String> {
        if !(1.0..=179.0).contains(&degrees) {
            return Err("Enter an angle between 1° and 179°".into());
        }
        let (u, ..) = self.turn(e).ok_or("No such elbow")?;
        let (a, b) = (self.points[e], self.points[e + 2]);
        let ahead = (b - a).dot(u);
        let aside = (b - a - u * ahead).length();
        let to = ahead - aside / degrees.to_radians().tan();
        if aside < 1e-6 || to < 1e-6 {
            return Err("The segment before the elbow is too short for this angle".into());
        }
        let mut out = self.clone();
        out.points[e + 1] = a + u * to;
        Ok(out)
    }

    /// New bending position (MFG-046): segment `k` in thirds, the middle third moved by
    /// `offset` across the segment: four new elbows.
    pub fn insert_bend(&self, k: usize, offset: Vec3) -> Result<Run, String> {
        if k + 1 >= self.points.len() {
            return Err("No such segment".into());
        }
        let (a, b) = (self.points[k], self.points[k + 1]);
        let d = b - a;
        if offset.length() < 1e-6
            || !Run::axis_parallel(v3(0.0, 0.0, 0.0), offset)
            || d.dot(offset).abs() > 1e-6
        {
            return Err("Offset the bend along an axis across the segment".into());
        }
        let p1 = a + d * (1.0 / 3.0);
        let p2 = a + d * (2.0 / 3.0);
        let mut out = self.clone();
        out.points
            .splice(k + 1..k + 1, [p1, p1 + offset, p2 + offset, p2]);
        // Elbow j sits at point j + 1: the new ones follow elbow k − 1.
        out.radii.splice(k..k, [0.0; 4]);
        Ok(out)
    }

    /// Delete bending position (MFG-046): elbow `e` (point e + 1) removed, its neighbours
    /// joined by one straight segment.
    pub fn delete_bend(&self, e: usize) -> Result<Run, String> {
        if e >= self.elbows() {
            return Err("No such elbow".into());
        }
        let mut out = self.clone();
        out.points.remove(e + 1);
        out.radii.remove(e);
        Ok(out)
    }

    /// The elbows whose radius is below `min` (MFG-046: shown bright blue); radius 0 takes
    /// `default`.
    pub fn tight(&self, min: f64, default: f64) -> Vec<usize> {
        self.radii
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                let r = if **r > 0.0 { **r } else { default };
                r + 1e-9 < min
            })
            .map(|(e, _)| e)
            .collect()
    }
}

/// The minimum bending radius of connection `k`'s part (MFG-046), when given.
pub fn min_radius(doc: &Document, k: &Object) -> Option<f64> {
    let p = crate::wiring3d::wire_part(doc, k)?;
    match p.get(MIN_RADIUS_KEY)? {
        Value::Dec(x) | Value::Coord(x) => Some(*x),
        Value::Quantity(q) => Some(q.value_in(crate::units::UnitGroup::Length.base())),
        Value::Text(t) => t.replace(',', ".").trim().parse().ok(),
        _ => None,
    }
    .filter(|r| *r > 0.0)
}

/// How far a screw connection's point may lie from the device's point it is screwed into, mm.
const SCREWED_IN: f64 = 1.0;

/// Whether 3D item `o` is a screw connection (FLU-034): placed as a fluid distributor, or
/// with a part of that subgroup.
fn is_screw_connection(doc: &Document, o: &Object) -> bool {
    let definition = o.text(crate::function::DEFINITION_KEY).rsplit('/').next();
    definition == Some("part_placement_fluid_distributor")
        || p3::part_of(doc, o)
            .is_some_and(|p| p.text(crate::parts::SUBGROUP_KEY) == "screw_connections")
}

/// The connections ending at `end`, in the order they were made.
fn ending_at(doc: &Document, end: End) -> Vec<ObjectId> {
    let mut out: Vec<ObjectId> = connection::connections(doc)
        .filter(|k| k.source() == Some(end) || k.target() == Some(end))
        .map(|k| k.0.id)
        .collect();
    out.sort();
    out
}

/// Where connection `k` leaves `item` at `end` (FLU-034): with a screw connection screwed
/// into the device's point, at the fitting's next free point. The connections of one
/// device point take the fitting's points in the order they were made, so that routing them
/// again changes nothing; those beyond its last point share it.
fn free_end(doc: &Document, item: &Object, k: &Object, end: End, c: &Completion) -> EndPoint {
    let own = crate::route3d::end_point(doc, item, &designation_of(doc, end), c);
    if !crate::fluid_line::trade_of(k).is_fluid() {
        return own;
    }
    let distance = |p: &r3::Point| (p.position - own.position).length();
    let Some(space) = p3::layout_space_of(doc, item) else {
        return own;
    };
    let fitting = p3::items_in(doc, space)
        .into_iter()
        .filter(|o| o.id != item.id && is_screw_connection(doc, o))
        .find_map(|o| {
            let mut points = r3::points(doc, o, c);
            let screwed = points.iter().position(|p| distance(p) <= SCREWED_IN)?;
            points.remove(screwed);
            (!points.is_empty()).then_some((o, points))
        });
    let Some((fitting, points)) = fitting else {
        return own;
    };
    let place = ending_at(doc, end).iter().position(|id| *id == k.id);
    let point = &points[place.unwrap_or(0).min(points.len() - 1)];
    crate::route3d::end_point(doc, fitting, &point.designation, c)
}

fn designation_of(doc: &Document, end: End) -> String {
    doc.get(end.function)
        .map(|f| crate::routing::designation(f, end.point))
        .unwrap_or_default()
}

/// Connection `k`'s ends: placements, layout space, positions and directions.
struct Ends<'d> {
    source: &'d Object,
    target: &'d Object,
    space: ObjectId,
    ps: Vec3,
    ds: Vec3,
    pt: Vec3,
    dt: Vec3,
    directions: [Option<crate::routing3d::RoutingDirection>; 2],
}

fn ends<'d>(doc: &'d Document, k: &ConnectionRef<'_>, c: &Completion) -> Option<Ends<'d>> {
    let (s, t) = (k.source()?, k.target()?);
    let (si, space) = crate::route3d::placement_of(doc, s.function, c)?;
    let (ti, space_t) = crate::route3d::placement_of(doc, t.function, c)?;
    if space != space_t {
        return None;
    }
    let from = free_end(doc, si, k.0, s, c);
    let to = free_end(doc, ti, k.0, t, c);
    Some(Ends {
        source: si,
        target: ti,
        space,
        ps: from.position,
        ds: from.direction,
        pt: to.position,
        dt: to.direction,
        directions: [from.routing, to.routing],
    })
}

/// The connections `among` with both ends placed in layout space `space` and no route there,
/// from connection point to connection point (RTE-024).
pub fn unrouted(
    doc: &Document,
    space: ObjectId,
    among: &[ObjectId],
    c: &Completion,
) -> Vec<(ObjectId, Vec3, Vec3)> {
    among
        .iter()
        .filter_map(|id| doc.get(*id).and_then(ConnectionRef::of))
        .filter(crate::route3d::routable)
        .filter(|k| {
            !crate::routing::routing_connection_of(doc, k.0.id)
                .is_some_and(crate::route3d::is_routed)
        })
        .filter_map(|k| {
            let e = ends(doc, &k, c)?;
            (e.space == space).then_some((k.0.id, e.ps, e.pt))
        })
        .collect()
}

/// The route of connection `k` along its free shape `shape` (ADR-0136).
pub(crate) fn route_along(
    doc: &Document,
    k: &ConnectionRef<'_>,
    shape: &Object,
    o: &Options,
    c: &Completion,
) -> Option<Route> {
    let e = ends(doc, k, c)?;
    let (points, inside) = if shape.class == RUN_CLASS {
        let run = Run::of(shape);
        let l = run.length(0.0);
        (run.points, l)
    } else {
        let line = ra::polyline(&ra::curve_points(shape));
        let l = line.windows(2).map(|w| (w[1] - w[0]).length()).sum();
        (line, l)
    };
    Some(Route {
        connection: k.0.id,
        space: e.space,
        source: e.source.id,
        target: e.target.id,
        track: vec![shape.id],
        points,
        length: o
            .with_extra(inside, crate::fluid_line::trade_of(k.0))
            .round(),
        directions: e.directions,
    })
}

/// Free routing (RTE-021, MFG-046, FLU-034): connections `ids` given a new curve, or a
/// piping run when they are pipes, between their connection points, replacing an earlier
/// one, and routed along it. Connections whose ends are not placed in one layout space are
/// skipped.
pub fn free_route(
    doc: &Document,
    root: ObjectId,
    ids: &[ObjectId],
    o: &Options,
    c: &Completion,
) -> (Vec<Change>, crate::route3d::Summary) {
    let mut out = Vec::new();
    let mut summary = crate::route3d::Summary::default();
    let mut scratch = doc.clone();
    for id in ids {
        let Some(k) = doc.get(*id).and_then(ConnectionRef::of) else {
            continue;
        };
        if !crate::route3d::routable(&k) {
            continue;
        }
        let Some(e) = ends(doc, &k, c) else {
            summary.unrouted += 1;
            continue;
        };
        let mut changes = Vec::new();
        if let Some(old) = shape_of(doc, *id) {
            changes.push(Change::Remove(old.id));
        }
        let shape = if is_pipe(k.0) {
            let run = Run::new(orthogonal_run(e.ps, e.ds, e.pt, e.dt));
            let mut s = Object::new(RUN_CLASS);
            s.parent = Some(e.space);
            for (key, v) in run.values() {
                s.props.insert_raw(key, 0, v);
            }
            s
        } else {
            match ra::curve(e.space, &initial_curve(e.ps, e.ds, e.pt, e.dt)) {
                Ok(s) => s,
                Err(_) => {
                    summary.unrouted += 1;
                    continue;
                }
            }
        };
        let mut shape = shape;
        shape
            .props
            .insert_raw(CONNECTION_KEY, 0, Value::Text(id.to_string()));
        changes.push(Change::Insert(shape.clone()));
        crate::compress::apply_all(&mut scratch, &changes);
        out.extend(changes);
        let Some(r) = route_along(&scratch, &k, &shape, o, c) else {
            continue;
        };
        summary.routed += 1;
        let ch = crate::route3d::write(&scratch, root, &r, None);
        crate::compress::apply_all(&mut scratch, &ch);
        out.extend(ch);
    }
    (out, summary)
}

/// The connections routed freely along shape `id`.
pub fn connection_of(doc: &Document, id: ObjectId) -> Option<ObjectId> {
    doc.get(id)?.text(CONNECTION_KEY).parse().ok().map(ObjectId)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::Choice;
    use crate::phase_busbar::tests::unplaced;
    use crate::route3d::tests::P;
    use crate::trade::Trade;

    fn axis_parallel(points: &[Vec3]) -> bool {
        points.windows(2).all(|w| Run::axis_parallel(w[0], w[1]))
    }

    #[test]
    fn a_free_routed_connection_follows_its_curve() {
        // RTE-021 AC: free-route a connection, move a control point, the length updates.
        // FLU-034 AC: the curve is created and adjustable.
        let mut p = P::new();
        let a = p.device("-K1", (100.0, 600.0));
        let b = p.device("-K2", (600.0, 300.0));
        let k = p.wire(a, b, "BU");
        unplaced(&mut p, k);
        let (c, o) = (Completion::default(), Options::default());
        let (ch, s) = free_route(&p.s.doc, p.root, &[k], &o, &c);
        p.s.commit_system("free", ch).unwrap();
        assert_eq!(s.routed, 1);
        let curve = shape_of(&p.s.doc, k).unwrap().id;
        assert_eq!(connection_of(&p.s.doc, curve), Some(k));
        let r = p.routed(k);
        assert_eq!(crate::topology::track(r), [curve]);
        let before = p.length(k);
        assert!(before > 0.0);
        // It leaves the source along the source point's direction.
        let pts = ra::curve_points(p.s.doc.get(curve).unwrap());
        let item = crate::route3d::placement_of(&p.s.doc, a, &c).unwrap().0;
        let dir = crate::route3d::end_point(&p.s.doc, item, "A1", &c).direction;
        assert!((ra::end_direction(&pts, false) - dir).length() < 1e-6);
        // Not part of the network: no other connection runs along it.
        let net = crate::routing3d::network(&p.s.doc, p.space, crate::routing3d::DEFAULT_TOLERANCE);
        assert!(net.edges.iter().all(|e| e.source != curve));
        // A new control point far off: Route keeps the curve and the length grows.
        let more = ra::add_point(&pts, v3(350.0, 900.0, 0.0));
        p.s.commit("point", vec![ra::set_curve(curve, &more).unwrap()])
            .unwrap();
        let summary = p.route(None, &o);
        assert_eq!(summary.routed, 1, "{summary:?}");
        assert_eq!(crate::topology::track(p.routed(k)), [curve]);
        assert!(p.length(k) > before + 100.0, "{} > {before}", p.length(k));
        // Delete route takes the curve with it.
        let ch = crate::route3d::delete_routes(&p.s.doc, &[k]);
        p.s.commit_system("delete", ch).unwrap();
        assert!(shape_of(&p.s.doc, k).is_none());
        assert!(crate::routing::routing_connection_of(&p.s.doc, k).is_none());
    }

    #[test]
    fn tubes_leave_at_the_next_free_point_of_a_screw_connection() {
        // FLU-034: a fitting in the valve's point A1 gives it two outlets.
        let mut p = P::new();
        let a = p.device("-V1", (100.0, 600.0));
        let b = p.device("-V2", (600.0, 300.0));
        let f = p.device("-X1", (100.0, 700.0));
        let tubes = [0, 1, 2].map(|_| p.wire(a, b, "BU"));
        let c = Completion::default();
        let item = |p: &P, f| crate::route3d::placement_of(&p.s.doc, f, &c).unwrap().0.id;
        let (valve, fitting) = (item(&p, a), item(&p, f));
        let starts = |p: &P| {
            tubes.map(|k| {
                let k = ConnectionRef::of(p.s.doc.get(k).unwrap()).unwrap();
                ends(&p.s.doc, &k, &c).unwrap().ps
            })
        };
        let point = crate::route3d::end_point(&p.s.doc, p.s.doc.get(valve).unwrap(), "A1", &c);
        assert_eq!(starts(&p), [point.position; 3]);
        // Its own points: one in the valve's, and two outlets.
        let frame = p3::world(&p.s.doc, p.s.doc.get(fitting).unwrap()).inverse();
        let hydraulic = Value::Int(Trade::Hydraulics.code());
        let mut changes = vec![
            Change::set(fitting, r3::LOCAL_KEY, Value::Bool(true)),
            Change::set(
                fitting,
                crate::function::DEFINITION_KEY,
                Value::Text("x/part_placement_fluid_distributor".into()),
            ),
        ];
        changes.extend(tubes.map(|k| Change::set(k, crate::trade::KEY, hydraulic.clone())));
        let outlets = [("P", 0.0), ("1", 25.0), ("2", 40.0)];
        for (k, (name, up)) in outlets.into_iter().enumerate() {
            let at = frame.apply(point.position + v3(0.0, up, 0.0));
            let mut o = Object::new(crate::part_data::POINT_CLASS);
            o.parent = Some(fitting);
            let values = [
                (crate::part_data::POINT_POSITION_KEY, Value::Int(k as i64)),
                (
                    crate::part_data::POINT_DESIGNATION_KEY,
                    Value::Text(name.into()),
                ),
                (r3::POSITION_KEYS[0], Value::Coord(at.x)),
                (r3::POSITION_KEYS[1], Value::Coord(at.y)),
                (r3::POSITION_KEYS[2], Value::Coord(at.z)),
            ];
            for (key, v) in values {
                o.props.insert_raw(key, 0, v);
            }
            changes.push(Change::Insert(o));
        }
        p.s.commit_system("fitting", changes).unwrap();
        let up = starts(&p).map(|at| (at.y - point.position.y).round());
        assert_eq!(up, [25.0, 40.0, 40.0], "the third shares the last one");
    }

    #[test]
    fn a_pipe_is_routed_orthogonally_and_its_run_is_edited() {
        // MFG-046: a pipe's free route is axis-parallel segments with 90° elbows.
        let mut p = P::new();
        let a = p.device("-V1", (100.0, 600.0));
        let b = p.device("-V2", (600.0, 300.0));
        let k = p.wire(a, b, "");
        unplaced(&mut p, k);
        p.s.commit_system(
            "pipe",
            vec![Change::set(
                k,
                connection::DEFINITION_KEY,
                Value::Text(
                    "general/general_special_functions/connection/connection_definition/pipe"
                        .into(),
                ),
            )],
        )
        .unwrap();
        let (c, o) = (Completion::default(), Options::default());
        let (ch, _) = free_route(&p.s.doc, p.root, &[k], &o, &c);
        p.s.commit_system("free", ch).unwrap();
        let shape = shape_of(&p.s.doc, k).unwrap();
        assert_eq!(shape.class, RUN_CLASS);
        let (shape, run) = (shape.id, Run::of(shape));
        assert!(axis_parallel(&run.points), "{:?}", run.points);
        assert!(run.elbows() >= 2);
        assert_eq!(
            p.length(k),
            o.with_extra(run.length(0.0), Trade::ElectricalEngineering)
                .round()
        );
        // Route keeps the run.
        p.route(None, &o);
        assert_eq!(crate::topology::track(p.routed(k)), [shape]);
    }

    #[test]
    fn a_hose_rerouted_longer_updates_its_type_code() {
        // FLU-044 AC: the hose line takes its routed length and its type code follows.
        use crate::hose;
        let mut p = P::new();
        let a = p.device("-V1", (100.0, 600.0));
        let b = p.device("-V2", (600.0, 600.0));
        let k = p.wire(a, b, "");
        unplaced(&mut p, k);
        let mut line = Object::new(crate::function::CLASS);
        line.parent = Some(p.root);
        for (key, v) in [
            (
                crate::function::DEFINITION_KEY,
                crate::cable::ConduitKind::HoseLine.definition_key(),
            ),
            (crate::identifier::Block::Device.key(), "H1".to_string()),
        ] {
            line.props.insert_raw(key, 0, Value::Text(v));
        }
        line.props
            .insert_raw(crate::function::MAIN_KEY, 0, Value::Bool(true));
        let line_id = line.id;
        p.s.commit_system(
            "hose",
            vec![
                Change::Insert(line),
                Change::set(
                    k,
                    crate::identifier::Block::Device.key(),
                    Value::Text("H1".into()),
                ),
            ],
        )
        .unwrap();
        let (c, o, scheme) = (
            Completion::default(),
            Options::default(),
            hose::Scheme::din_20066(),
        );
        // Configured in the hose line configurator, the length a placeholder.
        let mut row = hose::read(&p.s.doc, &[line_id], &c).pop().unwrap();
        row.pressure = Some(140.0);
        row.diameter = Some(10.0);
        row.hose_type = "2SN".into();
        row.left = "N".into();
        row.right = "N90".into();
        row.torsion = Some(90.0);
        row.length = Some(1.0);
        let (ch, _) = hose::write_back(&p.s.doc, None, &[row], &scheme, &c).unwrap();
        p.s.commit_system("configure", ch).unwrap();
        let (ch, _) = free_route(&p.s.doc, p.root, &[k], &o, &c);
        p.s.commit_system("free", ch).unwrap();
        let ch = hose::routed_lengths(&p.s.doc, None, &scheme, &c).unwrap();
        p.s.commit_system("lengths", ch).unwrap();
        let length = |p: &P| hose::read(&p.s.doc, &[line_id], &c)[0].length.unwrap();
        let code = |p: &P| {
            crate::part_reference::rows(&p.s.doc, line_id)[3]
                .number
                .clone()
        };
        let first = length(&p);
        assert_eq!(first, p.length(k));
        assert!(code(&p).contains(&format!("{first}")), "{}", code(&p));
        assert!(
            hose::routed_lengths(&p.s.doc, None, &scheme, &c)
                .unwrap()
                .is_empty(),
            "unchanged"
        );
        // Rerouted longer: a control point far off.
        let curve = shape_of(&p.s.doc, k).unwrap().id;
        let pts = ra::curve_points(p.s.doc.get(curve).unwrap());
        let more = ra::add_point(&pts, v3(350.0, 950.0, 0.0));
        p.s.commit("point", vec![ra::set_curve(curve, &more).unwrap()])
            .unwrap();
        p.route(None, &o);
        let ch = hose::routed_lengths(&p.s.doc, None, &scheme, &c).unwrap();
        p.s.commit_system("lengths", ch).unwrap();
        let second = length(&p);
        assert!(second > first, "{second} > {first}");
        assert!(code(&p).contains(&format!("{second}")), "{}", code(&p));
    }

    #[test]
    fn a_bend_on_a_300_mm_segment_gives_four_elbows() {
        // MFG-046 AC.
        let run = Run::new(vec![
            v3(0.0, 0.0, 0.0),
            v3(0.0, 50.0, 0.0),
            v3(300.0, 50.0, 0.0),
            v3(300.0, 100.0, 0.0),
        ]);
        assert_eq!(run.elbows(), 2);
        let bent = run.insert_bend(1, v3(0.0, 0.0, 40.0)).unwrap();
        assert_eq!(bent.elbows(), 6);
        assert_eq!(bent.radii.len(), 6);
        assert!(axis_parallel(&bent.points));
        assert_eq!(bent.points[2], v3(100.0, 50.0, 0.0));
        assert_eq!(bent.points[3], v3(100.0, 50.0, 40.0));
        assert!((bent.length(0.0) - run.length(0.0) - 80.0).abs() < 1e-9);
        assert!(
            run.insert_bend(1, v3(10.0, 0.0, 0.0)).is_err(),
            "along the segment"
        );
        // Delete bending position: one elbow fewer.
        assert_eq!(bent.delete_bend(0).unwrap().elbows(), 5);
        assert!(bent.delete_bend(6).is_err());
    }

    #[test]
    fn an_elbow_takes_a_typed_angle() {
        // MFG-046: at 45° the elbow comes 100 mm back along the pipe; the end stays.
        let run = Run::new(vec![
            v3(0.0, 0.0, 0.0),
            v3(0.0, 300.0, 0.0),
            v3(100.0, 300.0, 0.0),
            v3(100.0, 300.0, 50.0),
        ]);
        let mut bent = run.set_angle(0, 45.0).unwrap();
        assert!((bent.points[1] - v3(0.0, 200.0, 0.0)).length() < 1e-9);
        assert_eq!(bent.points[2..], run.points[2..]);
        assert!((bent.angle(0).unwrap() - 45.0).abs() < 1e-9);
        assert!((bent.angle(1).unwrap() - 90.0).abs() < 1e-9);
        // Its arc is shorter than its corner by 2r·tan(22.5°) − πr/4.
        let sharp = bent.length(0.0);
        bent.radii[0] = 10.0;
        let less = 20.0 * 22.5_f64.to_radians().tan() - 10.0 * std::f64::consts::FRAC_PI_4;
        assert!((sharp - bent.length(0.0) - less).abs() < 1e-9);
        // The next segment can be moved out of the slanted one's way.
        assert!(
            bent.move_segment(1, v3(0.0, 0.0, 10.0)).is_err(),
            "the stub"
        );
        let back = bent.set_angle(0, 90.0).unwrap();
        assert!((back.points[1] - run.points[1]).length() < 1e-9);
        assert!(run.set_angle(0, 10.0).is_err(), "567 mm back");
        assert!(run.set_angle(0, 0.0).is_err());
        assert!(run.set_angle(2, 45.0).is_err());
    }

    #[test]
    fn segments_move_with_their_neighbours_and_radii_shorten_the_run() {
        // MFG-046: change bending positions; the bend radius and the minimum.
        let run = Run::new(vec![
            v3(0.0, 0.0, 0.0),
            v3(0.0, 50.0, 0.0),
            v3(300.0, 50.0, 0.0),
            v3(300.0, 100.0, 0.0),
        ]);
        let moved = run.move_segment(1, v3(0.0, 20.0, 0.0)).unwrap();
        assert_eq!(moved.points[1], v3(0.0, 70.0, 0.0));
        assert_eq!(moved.points[2], v3(300.0, 70.0, 0.0));
        assert!(
            run.move_segment(0, v3(10.0, 0.0, 0.0)).is_err(),
            "first segment"
        );
        assert!(
            run.move_segment(1, v3(0.0, 0.0, 10.0)).is_err(),
            "neighbours skew"
        );
        assert!(
            run.move_segment(1, v3(1.0, 1.0, 0.0)).is_err(),
            "not along an axis"
        );
        let mut r = run.clone();
        r.radii = vec![10.0, 0.0];
        let l = 2.0 * 10.0 - std::f64::consts::FRAC_PI_2 * 10.0;
        assert!((r.length(0.0) - (run.length(0.0) - l)).abs() < 1e-9);
        // The first elbow along the segment before and after it, and no other way.
        let along = run.move_elbow(0, v3(0.0, 20.0, 0.0)).unwrap();
        assert_eq!(along, moved);
        assert!(run.move_elbow(0, v3(10.0, 0.0, 0.0)).is_err(), "the stub");
        assert!(run.move_elbow(0, v3(0.0, 0.0, 10.0)).is_err());
        assert_eq!(run.inward(0), Some(v3(1.0, -1.0, 0.0).normalized()));
        let arc = r.arc(0, 10.0).unwrap();
        assert!((arc[0] - v3(0.0, 40.0, 0.0)).length() < 1e-9);
        assert!((arc[12] - v3(10.0, 50.0, 0.0)).length() < 1e-9);
        assert_eq!(
            r.tight(15.0, 20.0),
            [0],
            "10 mm below 15; the default 20 is not"
        );
    }
}
