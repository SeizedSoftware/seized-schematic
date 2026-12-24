//! Bend path segment (HWS-032, HPRJ-038): on a workdesk, click the point a path bends at and
//! the point beside it. A radial grid appears about the first; what lies beyond it turns with
//! the mouse from sector to sector, until a click or the end of a drag. Again until Esc.

use eframe::egui;
use seized_core::harness_doc as hd;
use seized_core::harness_paths as hpa;
use seized_core::harness_workdesk as wd;
use seized_core::object::ObjectId;
use seized_geom::view3d::{Vec3, v3};

use crate::handles3d::{self, PREVIEW};
use crate::harness_mouse_ui::PathPoint;
use crate::state::AppState;
use crate::viewport3d::{Click, Mark3d};

/// What is chosen so far.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Bend {
    /// The point the path bends at.
    base: Option<PathPoint>,
    /// The point beside it, on the side that turns.
    next: Option<usize>,
}

impl AppState {
    /// Starts Bend path segment; the chosen point of a path is the base.
    pub fn start_harness_bend(&mut self) -> Result<(), String> {
        let document = self.required_harness_document()?;
        if !wd::is_workdesk(self.project_doc()?, document) {
            return Err("Paths are bent on a workdesk".into());
        }
        let base = self.chosen_harness_point().map(|(p, _)| p);
        self.harness_clicks_anew();
        self.harness_mouse.handles = None;
        self.harness_bend = Some(Bend { base, next: None });
        Ok(())
    }

    /// Whether the mouse turns the path now.
    pub(crate) fn harness_bends(&self) -> bool {
        self.harness_bend.is_some_and(|b| b.next.is_some())
    }

    /// Takes the 3D view's click during Bend path segment. `true` when taken.
    pub(crate) fn take_harness_bend_click(&mut self) -> bool {
        if self.open_harness_document_id().is_none() || self.harness_bend.is_none() {
            return false;
        }
        let Some(c) = self.view3d.clicked.take() else {
            return false;
        };
        let r = self.harness_bend_click(&c);
        self.harness_report(r);
        true
    }

    fn harness_bend_click(&mut self, c: &Click) -> Result<(), String> {
        let b = self.harness_bend.unwrap_or_default();
        if b.next.is_some() {
            return self.bend_harness_to(c);
        }
        let Some(p) = self.harness_point_under(c) else {
            // Another path, whose points then show.
            let under = self.harness_objects_under(c);
            let doc = self.project_doc()?;
            let path = under
                .into_iter()
                .find(|id| doc.get(*id).is_some_and(|o| o.class == hd::PATH_CLASS))
                .ok_or("Click a point of a path")?;
            self.selection3d = vec![path];
            self.harness_bend = Some(Bend::default());
            return Ok(());
        };
        self.harness_bend = Some(match b.base {
            Some(base) if base.path == p.path && base.k.abs_diff(p.k) == 1 => Bend {
                next: Some(p.k),
                ..b
            },
            Some(base) if base.path == p.path && base != p => {
                return Err("Choose a point beside the first one".into());
            }
            _ => Bend {
                base: Some(p),
                next: None,
            },
        });
        self.harness_mouse.point = self.harness_bend.and_then(|b| b.base);
        Ok(())
    }

    /// Turns the path to where `c` points.
    pub(crate) fn bend_harness_to(&mut self, c: &Click) -> Result<(), String> {
        let (path, base, next, degrees) = self.harness_bend_at(c).ok_or("Nothing to bend")?;
        let doc = self.project_doc()?;
        let o = doc.get(path).ok_or("No such path")?;
        let cs = wd::bend(doc, o, base, next, degrees)?;
        self.harness_project_commit("Bend path segment", cs)
    }

    /// The path, the two points and by how much the pointer at `c` turns them, on the radial
    /// grid's sectors.
    fn harness_bend_at(&self, c: &Click) -> Option<(ObjectId, usize, usize, f64)> {
        let b = self.harness_bend?;
        let (base, next) = (b.base?, b.next?);
        let doc = self.project_doc().ok()?;
        let o = doc.get(base.path)?;
        let at = hpa::points(doc, o).get(base.k)?.at;
        let to = c.ray().on_plane(at, v3(0.0, 0.0, 1.0))? - at;
        let grid = wd::radial(doc, self.open_harness_document_id()?);
        let (_, angle) = grid.snap(to.length(), to.y.atan2(to.x).to_degrees(), 0.0);
        let now = wd::segment_angle(doc, o, base.k, next)?;
        // The short way round.
        let turn = (angle - now + 180.0).rem_euclid(360.0) - 180.0;
        Some((base.path, base.k, next, turn))
    }

    /// The path as the pointer turns it, and by how much.
    pub(crate) fn harness_bend_marks(&self, out: &mut Vec<Mark3d>, c: &Click) {
        let Some((path, base, next, degrees)) = self.harness_bend_at(c) else {
            return;
        };
        let Some((doc, o)) = self
            .project_doc()
            .ok()
            .and_then(|d| Some((d, d.get(path)?)))
        else {
            return;
        };
        let mut points = hpa::points(doc, o);
        for (k, [x, y, z]) in wd::bent(doc, o, base, next, degrees).unwrap_or_default() {
            points[k].at = v3(x, y, z);
        }
        out.push(Mark3d::Line {
            points: hpa::evaluate_through(o, &points).polyline,
            color: PREVIEW,
            width: 3.0,
        });
        out.push(handles3d::text(points[next].at, format!("{degrees:.1}°")));
    }

    /// The radial grid's centre while a path is being bent, and how far it reaches: past the
    /// neighbour.
    pub(crate) fn harness_bend_centre(&self) -> Option<(Vec3, f64)> {
        let b = self.harness_bend?;
        let (base, next) = (b.base?, b.next?);
        let doc = self.project_doc().ok()?;
        let points = hpa::points(doc, doc.get(base.path)?);
        let at = points.get(base.k)?.at;
        Some((at, (points.get(next)?.at - at).length()))
    }
}

/// What Bend path segment asks for.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(b) = state.harness_bend else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    egui::Window::new(i.tr("Bend path segment"))
        .id(egui::Id::unique("harness_bend"))
        .open(&mut open)
        .resizable(false)
        .anchor(egui::Align2::LEFT_BOTTOM, [12.0, -40.0])
        .show(ctx, |ui| {
            ui.label(i.tr(match (b.base, b.next) {
                (None, _) => "Click the point the path bends at",
                (_, None) => "Click the point beside it, on the side that turns",
                _ => "Turn it with the mouse, then click",
            }));
        });
    if !open {
        state.harness_bend = None;
    }
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError, KeyScope};
    r.register(
        ActionDef::new(
            "harness.bend_segment",
            "Bend path segment",
            "Turn the rest of a path about one of its points on the workdesk's radial grid",
        )
        .scope(KeyScope::View3d),
        |s: &mut AppState, _| s.start_harness_bend().map_err(ActionError::Failed),
    );
}
