//! The handle of a ribbon cable's fold (HPRJ-078): at a simply folded control point two arms
//! show the way the cable comes in and the way it goes out, with the angle between them.
//! Either is turned on its own: what of the cable lies on its side turns along.

use seized_core::harness_doc as hd;
use seized_core::harness_paths as hpa;
use seized_core::harness_ribbon::Fold;
use seized_core::harness_workdesk as wd;
use seized_core::object::Object;
use seized_geom::design;
use seized_geom::model3d::Quat;
use seized_geom::view3d::{Vec3, v3};

use crate::handles3d::{self, Grip, HOVER, Handle, PREVIEW, STEP};
use crate::harness_mouse_ui::PathPoint;
use crate::state::AppState;
use crate::viewport3d::{Click, Dragged, Mark3d};

/// How flat the plane of a fold may be seen (the sine of the angle to it).
const FLAT: f64 = 0.1;

/// A fold with its handle.
pub(crate) struct FoldPoint {
    pub point: PathPoint,
    at: Vec3,
    /// The directions back along the way in, and along the way out.
    arms: [Vec3; 2],
}

impl FoldPoint {
    fn neighbour(&self, side: usize) -> usize {
        if side == 0 {
            self.point.k - 1
        } else {
            self.point.k + 1
        }
    }

    /// The angle between the way in and the way out, degrees: 0 where the cable runs on.
    fn angle(arms: [Vec3; 2]) -> f64 {
        (-arms[0]).dot(arms[1]).clamp(-1.0, 1.0).acos().to_degrees()
    }
}

impl AppState {
    /// The chosen point, when it is a simple fold of a ribbon cable.
    pub(crate) fn harness_fold_point(&self) -> Option<FoldPoint> {
        let (point, at) = self.chosen_harness_point()?;
        let doc = self.project_doc().ok()?;
        let o = doc.get(point.path)?;
        let cp = *hpa::control_points(doc, o.id).get(point.k.checked_sub(1)?)?;
        if !matches!(Fold::of(cp), Fold::Simple { .. }) {
            return None;
        }
        let points = hpa::points(doc, o);
        let arm = |k: usize| points.get(k).map(|p| (p.at - at).normalized());
        Some(FoldPoint {
            point,
            at,
            arms: [arm(point.k - 1)?, arm(point.k + 1)?],
        })
    }

    pub(crate) fn harness_fold_grips(&self, size: f64) -> Vec<Grip> {
        self.harness_fold_point().map_or(Vec::new(), |f| {
            (0..2)
                .map(|side| Grip {
                    handle: Handle::Arm(side),
                    points: vec![f.at, f.at + f.arms[side] * size],
                    area: false,
                    color: HOVER,
                })
                .collect()
        })
    }

    /// How drag `d` turns arm `side`: in the plane of the fold, or where that is seen from its
    /// edge, or there is none, in the plane of the screen; in steps with Ctrl.
    fn harness_fold_turn(&self, f: &FoldPoint, side: usize, d: &Dragged) -> Option<Quat> {
        let away = self.view3d.camera.basis().2;
        let own = f.arms[0].cross(f.arms[1]);
        let n = if own.length() > 1e-6 && own.normalized().dot(away).abs() > FLAT {
            own.normalized()
        } else {
            away
        };
        let on = |c: &Click| design::ray_plane(c.origin, c.dir, f.at, n);
        let to = on(&d.to)?;
        let from = f.at + f.arms[side];
        let turned = design::angle_about((f.at, f.at + n), from, to)?;
        let deg = if d.to.ctrl {
            (turned / STEP).round() * STEP
        } else {
            turned
        };
        Some(Quat::axis_angle(n, deg))
    }

    pub(crate) fn drop_harness_fold(&mut self, side: usize, d: &Dragged) -> Result<(), String> {
        let Some(f) = self.harness_fold_point() else {
            return Ok(());
        };
        let Some(turn) = self.harness_fold_turn(&f, side, d) else {
            return Ok(());
        };
        let doc = self.project_doc()?;
        let o = doc.get(f.point.path).ok_or("No such path")?;
        let cs = wd::bend(doc, o, f.point.k, f.neighbour(side), turn)?;
        self.harness_project_commit("Fold ribbon cable", cs)
    }

    /// The angle of the fold, and while an arm is dragged the cable as it would run.
    pub(crate) fn harness_fold_marks(
        &self,
        out: &mut Vec<Mark3d>,
        drag: Option<(usize, &Dragged)>,
    ) {
        let Some(f) = self.harness_fold_point() else {
            return;
        };
        let mut arms = f.arms;
        if let Some((side, d)) = drag
            && let Some(turn) = self.harness_fold_turn(&f, side, d)
        {
            arms[side] = turn.rotate(arms[side]);
            self.bent_path_marks(out, f.point, f.neighbour(side), turn);
        }
        out.push(handles3d::text(
            f.at,
            format!("{:.1}°", FoldPoint::angle(arms)),
        ));
    }

    /// The path of `base` as it runs once what lies beyond its neighbour `next` has turned.
    pub(crate) fn bent_path_marks(
        &self,
        out: &mut Vec<Mark3d>,
        base: PathPoint,
        next: usize,
        turn: Quat,
    ) -> Option<Vec3> {
        let doc = self.project_doc().ok()?;
        let o: &Object = doc.get(base.path).filter(|o| o.class == hd::PATH_CLASS)?;
        let mut points = hpa::points(doc, o);
        for (k, [x, y, z]) in wd::bent(doc, o, base.k, next, turn).unwrap_or_default() {
            points[k].at = v3(x, y, z);
        }
        out.push(Mark3d::Line {
            points: hpa::evaluate_through(o, &points).polyline,
            color: PREVIEW,
            width: 3.0,
        });
        points.get(next).map(|p| p.at)
    }
}
