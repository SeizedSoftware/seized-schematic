//! Measuring distances in harness 3D documents (T10.39; spec HPRJ-087): the key points a
//! Key point measurement snaps to, and the one a click ray comes nearest. The measurement
//! itself (its points, the links and the total) is a state of the open view.

use seized_geom::view3d::{Vec3, v3};

use crate::harness_auxiliary as ax;
use crate::harness_doc as hd;
use crate::harness_paths as hpa;
use crate::object::{Document, ObjectId};

/// Document `document`'s key points: where its shown parts are placed, every point of its
/// shown paths (their ends among them), and the snap points of its auxiliary objects.
pub fn key_points(doc: &Document, document: ObjectId) -> Vec<Vec3> {
    let owned = owned_key_points(doc, document).into_iter();
    owned.map(|(_, p)| p).collect()
}

/// [`key_points`], each with the object that moves when it does: a path's control points
/// move on their own, its ends with the path.
pub fn owned_key_points(doc: &Document, document: ObjectId) -> Vec<(ObjectId, Vec3)> {
    let mut out = Vec::new();
    for o in doc.children(document).filter(|o| !hd::hidden(o)) {
        if o.class == hd::PLACEMENT_CLASS {
            let p = hd::position(o);
            out.push((o.id, v3(p[0], p[1], p[2])));
        } else if o.class == hd::PATH_CLASS {
            let own = hpa::control_points(doc, o.id);
            for (k, p) in hpa::points(doc, o).iter().enumerate() {
                let cp = k.checked_sub(1).and_then(|k| own.get(k));
                out.push((cp.map_or(o.id, |c| c.id), p.at));
            }
        } else if o.class == ax::CLASS {
            let points = ax::snap_points(o).into_iter();
            out.extend(points.map(|p| (o.id, v3(p[0], p[1], p[2]))));
        }
    }
    out
}

/// The key point of `points` nearest the ray from `origin` along `dir` (unit length), when
/// it passes within `tolerance` of one; ahead of the eye only.
pub fn nearest(points: &[Vec3], origin: Vec3, dir: Vec3, tolerance: f64) -> Option<Vec3> {
    points
        .iter()
        .filter_map(|p| {
            let t = (*p - origin).dot(dir);
            (t >= 0.0).then(|| (*p, (*p - (origin + dir * t)).length()))
        })
        .filter(|(_, d)| *d <= tolerance)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(p, _)| p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ray_snaps_to_the_key_point_it_passes_nearest_within_the_tolerance() {
        let pts = [v3(0.0, 0.0, 0.0), v3(10.0, 0.0, 0.0), v3(0.0, 0.0, -50.0)];
        let down = v3(0.0, 0.0, -1.0);
        let at = |x: f64| nearest(&pts, v3(x, 0.5, 100.0), down, 2.0);
        assert_eq!(at(9.0), Some(v3(10.0, 0.0, 0.0)));
        assert_eq!(at(0.5), Some(v3(0.0, 0.0, 0.0)));
        assert_eq!(at(5.0), None);
        // Behind the eye: not taken.
        assert_eq!(nearest(&pts, v3(0.0, 0.0, -60.0), down, 2.0), None);
        // A chain of three points totals its two links.
        let (links, total) = seized_geom::primitives::chain(&[
            v3(0.0, 0.0, 0.0),
            v3(30.0, 40.0, 0.0),
            v3(30.0, 40.0, 10.0),
        ]);
        assert_eq!(links, vec![50.0, 10.0]);
        assert_eq!(total, 60.0);
    }
}
