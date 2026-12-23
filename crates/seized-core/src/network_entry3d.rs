//! How a connection enters the 3D routing network (T14.9, ADR-0238; spec RTE-003, RTE-023,
//! RTE-025, RTE-027): opposite its connection point, the path split there; the way from
//! the point to that place; and what bends take off its length.

use crate::object::ObjectId;
use crate::routing3d::{Edge, Entry, Network};
use seized_geom::view3d::Vec3;

/// How far a wire leaves its connection point before it turns, where there is room, mm
/// (RTE-003's baseline clearance).
const CLEARANCE: f64 = 10.0;

/// The cosine of the widest angle to the searched direction at which a path still lies
/// ahead of a point (45°).
const AHEAD: f64 = std::f64::consts::FRAC_1_SQRT_2;

/// Bends this close to 90° (the cosine) are perpendicular: the network's nodes lie up to
/// the duct tolerance beside the paths they join.
const PERPENDICULAR: f64 = 0.1;

/// Points closer than this are the same.
const SAME: f64 = 1e-6;

/// A place where a connection can enter the network.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Place {
    edge: usize,
    /// The part of the edge before it, 0 to 1.
    t: f64,
    pub(crate) at: Vec3,
    /// The duct, path or aid entered.
    pub(crate) source: ObjectId,
}

/// The place nearest `p` where a connection may enter `net`; with `ahead`, of those lying in
/// that direction from `p`; with `only`, of that duct's or aid's (RTE-023).
pub(crate) fn nearest(
    net: &Network,
    p: Vec3,
    ahead: Option<Vec3>,
    only: Option<ObjectId>,
) -> Option<Place> {
    net.edges
        .iter()
        .enumerate()
        .filter(|(_, e)| only.is_none_or(|s| s == e.source))
        .filter_map(|(edge, e)| {
            let (a, d) = (net.nodes[e.a], net.nodes[e.b] - net.nodes[e.a]);
            let foot = ((p - a).dot(d) / d.dot(d).max(SAME * SAME)).clamp(0.0, 1.0);
            let t = match e.entry {
                Entry::Along => foot,
                Entry::Ends => foot.round(),
                Entry::Closed => return None,
            };
            Some(Place {
                edge,
                t,
                at: a + d * t,
                source: e.source,
            })
        })
        .filter(|c| {
            ahead.is_none_or(|s| {
                let way = c.at - p;
                way.length() < SAME || way.dot(s) >= AHEAD * way.length()
            })
        })
        .min_by(|x, y| (x.at - p).length().total_cmp(&(y.at - p).length()))
}

/// The node of `net` at `place`, its edge split there unless it is one of the edge's ends.
pub(crate) fn enter(net: &mut Network, place: &Place) -> usize {
    let e = net.edges[place.edge];
    for n in [e.a, e.b] {
        if (net.nodes[n] - place.at).length() < SAME {
            return n;
        }
    }
    net.nodes.push(place.at);
    let node = net.nodes.len() - 1;
    net.edges[place.edge] = Edge {
        b: node,
        length: e.length * place.t,
        ..e
    };
    net.edges.push(Edge {
        a: node,
        length: e.length * (1.0 - place.t),
        ..e
    });
    node
}

/// How far a wire of `diameter` leaves its connection point before it turns, with
/// `clearance` between the point and what it turns towards (RTE-003): 10 mm or its minimum
/// bending radius, but no more than half the clearance, and never less than half its own
/// thickness.
pub(crate) fn entry_distance(clearance: f64, diameter: f64, min_radius: Option<f64>) -> f64 {
    CLEARANCE
        .max(min_radius.unwrap_or(0.0))
        .min(clearance / 2.0)
        .max(diameter / 2.0)
}

/// The corners between connection point `p`, left along the unit direction `d`, and `to` on
/// the network (RTE-027's orthogonal form): out until level with `to`, or by `distance`
/// where that is farther; across; and back to it where it went past.
pub(crate) fn corners(p: Vec3, d: Vec3, to: Vec3, distance: f64) -> Vec<Vec3> {
    let level = (to - p).dot(d);
    let across = (to - p) - d * level;
    if level >= 0.0 && across.length() < SAME {
        return Vec::new();
    }
    let out = p + d * level.max(distance);
    let mut corners: Vec<Vec3> = Vec::new();
    let mut last = p;
    for c in [out, out + across] {
        if (c - last).length() > SAME && (c - to).length() > SAME {
            corners.push(c);
            last = c;
        }
    }
    corners
}

/// The length of polyline `points`.
pub(crate) fn length(points: &[Vec3]) -> f64 {
    points.windows(2).map(|w| (w[1] - w[0]).length()).sum()
}

/// What the perpendicular bends of `points` take off its length when each is a quarter
/// circle of `radius` (RTE-027): 2r − πr/2 a bend, as an elbow does (ADR-0136). A bend with
/// less room than `radius` before the next one is as wide as fits.
pub(crate) fn bend_reduction(points: &[Vec3], radius: f64) -> f64 {
    let points = crate::free_route3d::simplify(points.to_vec());
    let legs: Vec<Vec3> = points.windows(2).map(|w| w[1] - w[0]).collect();
    let last = legs.len().saturating_sub(1);
    // Two bends share the leg between them.
    let room = |k: usize| legs[k].length() * if k == 0 || k == last { 1.0 } else { 0.5 };
    (1..legs.len())
        .filter(|k| {
            let (u, v) = (legs[k - 1], legs[*k]);
            u.dot(v).abs() <= PERPENDICULAR * u.length() * v.length()
        })
        .map(|k| {
            let r = radius.min(room(k - 1)).min(room(k));
            2.0 * r - std::f64::consts::FRAC_PI_2 * r
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_geom::view3d::v3;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn the_entry_distance_takes_at_most_half_the_clearance() {
        // RTE-003: 10 mm where there is room, inside the gap where there is not.
        assert!(close(entry_distance(100.0, 3.0, None), 10.0));
        assert!(close(entry_distance(12.0, 3.0, None), 6.0));
        assert!(close(entry_distance(8.0, 3.0, None), 4.0));
        // A stiff wire goes farther out, and none lies inside its device.
        assert!(close(entry_distance(100.0, 8.0, Some(32.0)), 32.0));
        assert!(close(entry_distance(40.0, 8.0, Some(32.0)), 20.0));
        assert!(close(entry_distance(2.0, 8.0, Some(32.0)), 4.0));
    }

    #[test]
    fn a_wire_leaves_along_its_direction_then_turns() {
        let (o, up, front) = (v3(0.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0));
        let legs = |d: Vec3, to: Vec3| {
            let mut p = vec![o];
            p.extend(corners(o, d, to, 10.0));
            p.push(to);
            length(&p)
        };
        // Straight ahead.
        assert!(close(legs(up, v3(0.0, 50.0, 0.0)), 50.0));
        // Ahead and 20 deeper: 50 out, 20 across.
        assert!(close(legs(up, v3(0.0, 50.0, -20.0)), 70.0));
        // Beside, 30 behind the front: 10 out, 50 across, 40 back.
        assert!(close(legs(front, v3(0.0, 50.0, -30.0)), 100.0));
        // Behind: 10 out and 60 back.
        assert!(close(legs(up, v3(0.0, -50.0, 0.0)), 70.0));
    }

    #[test]
    fn only_perpendicular_bends_shorten_and_none_more_than_its_room() {
        // RTE-027: 2·10 − π·10/2 = 4.292 a bend.
        let one = 20.0 - std::f64::consts::PI * 5.0;
        let u = [
            v3(0.0, 0.0, 0.0),
            v3(0.0, 50.0, 0.0),
            // A node within a straight piece is no bend.
            v3(40.0, 50.0, 0.0),
            v3(100.0, 50.0, 0.0),
            v3(100.0, 0.0, 0.0),
        ];
        assert!(close(bend_reduction(&u, 10.0), 2.0 * one));
        // 8 mm between two bends: each has 4 mm.
        let step = [
            v3(0.0, 0.0, 0.0),
            v3(0.0, 50.0, 0.0),
            v3(8.0, 50.0, 0.0),
            v3(8.0, 100.0, 0.0),
        ];
        assert!(close(bend_reduction(&step, 10.0), 2.0 * one * 0.4));
        let slanted = [v3(0.0, 0.0, 0.0), v3(50.0, 50.0, 0.0), v3(150.0, 50.0, 0.0)];
        assert!(close(bend_reduction(&slanted, 10.0), 0.0));
    }
}
