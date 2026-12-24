//! Working with the mouse in harness 3D documents (HPRJ-065, HPRJ-074, HPRJ-078, HPRJ-079,
//! HPRJ-080, HWS-023, ADR-0280): highlighting and tooltips under the pointer, the selection
//! frame, the handles that move, turn and scale the selection, the points of the selected
//! path dragged to where they go, and the right button. Nothing here changes the scene until
//! the button is let go: what a drag does so far is drawn over it (ADR-0236).

use eframe::egui;
use seized_core::harness_doc as hd;
use seized_core::harness_doc_exchange as hx;
use seized_core::harness_fixed_length as fl;
use seized_core::harness_manipulate as hm;
use seized_core::harness_paths::{self as hpa, End, EndSide};
use seized_core::harness_prefs as prefs;
use seized_core::harness_visibility as vis;
use seized_core::harness_window3d as w3;
use seized_core::harness_workdesk as wd;
use seized_core::object::ObjectId;
use seized_geom::primitives::Placement;
use seized_geom::view3d::Vec3;

use crate::handles3d::{
    self, AXES, Grip, HOVER, Handle, Handles, PREVIEW, frame_marks, framed, grab, grip_marks,
    grips, lines, motion, moved,
};
use crate::harness_aim_ui::{Aids, Aim, Ghost, On};
use crate::harness_route_ui::Step;
use crate::harness_scene_ui::{Scene, Shapes};
use crate::i18n::I18n;
use crate::state::AppState;
use crate::viewport3d::{Click, Dragged, Mark3d, screen};

/// Point `k` of a path: 0 its start, then its control points, then its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PathPoint {
    pub path: ObjectId,
    pub k: usize,
}

/// What a drag holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Grabbed {
    Handle(Handle),
    Point(PathPoint),
    Frame,
}

/// The mouse in the open document.
#[derive(Debug, Default)]
pub struct Mouse {
    pub scene: Scene,
    pub aids: Aids,
    pub ghost: Ghost,
    pub handles: Option<Handles>,
    /// The handles follow the first object's own axes.
    pub local: bool,
    /// The next drag is Zoom to area's frame.
    pub zoom_area: bool,
    /// The chosen point of the one selected path.
    pub point: Option<PathPoint>,
    /// The chosen active dimension: its path and segment.
    pub dimension: Option<PathPoint>,
    /// The side of it that stays when its length changes.
    pub anchor: wd::Anchor,
    /// The end of the selected path its shape is read from, marked with Ctrl+click.
    pub from_end: Option<PathPoint>,
    /// The alignment the space bar starts again.
    pub repeat: Option<crate::harness_align_ui::Kind>,
    grabbed: Option<Grabbed>,
    hovered: Option<ObjectId>,
}

impl AppState {
    /// The selectable objects under `c`, nearest first (HPRJ-080). What is not drawn is not
    /// picked (HPRJ-065).
    pub(crate) fn harness_objects_under(&mut self, c: &Click) -> Vec<ObjectId> {
        let Some(shapes) = self.harness_shapes() else {
            return Vec::new();
        };
        let Ok(doc) = self.project_doc() else {
            return Vec::new();
        };
        shapes
            .pick(&c.ray(), self.view3d.reach())
            .into_iter()
            .filter(|id| doc.get(*id).is_some_and(hd::selectable))
            .collect()
    }

    /// The points of the one selected path, with where they are.
    fn harness_path_points(&self) -> Vec<(PathPoint, Vec3)> {
        let ([path], Ok(doc)) = (&self.selection3d[..], self.project_doc()) else {
            return Vec::new();
        };
        let Some(o) = doc.get(*path).filter(|o| o.class == hd::PATH_CLASS) else {
            return Vec::new();
        };
        hpa::points(doc, o)
            .into_iter()
            .enumerate()
            .map(|(k, p)| (PathPoint { path: *path, k }, p.at))
            .collect()
    }

    /// The point of the selected path under `c`.
    pub(crate) fn harness_point_under(&self, c: &Click) -> Option<PathPoint> {
        let (ray, reach) = (c.ray(), self.view3d.reach());
        self.harness_path_points()
            .into_iter()
            .map(|(p, at)| (ray.beside(at), p))
            .filter(|((t, d), _)| *t >= 0.0 && *d <= reach)
            .min_by(|a, b| (a.0).1.total_cmp(&(b.0).1))
            .map(|(_, p)| p)
    }

    /// The chosen point, while its path is still the selection.
    pub(crate) fn chosen_harness_point(&self) -> Option<(PathPoint, Vec3)> {
        let chosen = self.harness_mouse.point?;
        self.harness_path_points()
            .into_iter()
            .find(|(p, _)| *p == chosen)
    }

    /// A click on a point of the selected path chooses it. `true` when taken.
    pub(crate) fn choose_harness_point(&mut self, c: &Click) -> bool {
        let under = self.harness_point_under(c);
        // HPRJ-072: Ctrl marks the end the path's shape is read from.
        let last = self.harness_path_points().len().saturating_sub(1);
        if let Some(p) = under.filter(|p| c.ctrl && (p.k == 0 || p.k == last)) {
            self.harness_mouse.from_end = Some(p);
            return true;
        }
        let under = under.filter(|_| !c.ctrl && !c.alt);
        self.harness_mouse.point = under;
        under.is_some()
    }

    /// Moves point `p` of a path to `to`: a control point within the rules of its workdesk
    /// and its fixed lengths, an end where it is free.
    pub(crate) fn move_harness_point(&mut self, p: PathPoint, to: [f64; 3]) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let doc = self.project_doc()?;
        let o = doc.get(p.path).ok_or("No such path")?;
        let cp = (p.k > 0)
            .then(|| hpa::control_points(doc, o.id).get(p.k - 1).map(|c| c.id))
            .flatten();
        if let Some(cp) = cp {
            return self.move_harness_control_point(cp, to);
        }
        let height = hpa::points(doc, o).get(p.k).map(|c| c.at.z);
        let step = self.settings.dec(wd::GRID_DISTANCE_SETTING);
        let to = wd::on_grid(doc, document, to, height, step);
        let cs = wd::move_point(doc, o, p.k, to)?;
        self.harness_project_commit("Move path end", cs)
    }

    /// Puts point `p` of a path where it was dragged to: a wire's end onto the pin aimed at,
    /// else as [`Self::move_harness_point`].
    fn drop_harness_point(&mut self, p: PathPoint, aim: Aim) -> Result<(), String> {
        let doc = self.project_doc()?;
        let o = doc.get(p.path).ok_or("No such path")?;
        let last = hpa::points(doc, o).len() - 1;
        let side = match p.k {
            0 => Some(EndSide::A),
            k if k == last => Some(EndSide::B),
            _ => None,
        };
        // HWS-003: a cable's end takes what is in it along.
        if let (Some(side), On::Pin(to @ End::Pin { placement, pin })) = (side, aim.on)
            && o.text(hd::PATH_KIND_KEY) == hpa::PathKind::Cable.key()
        {
            if seized_core::harness_levels::above(doc, o).is_none() {
                return self.attach_harness_cable(p.path, side, placement, pin);
            }
            let level = seized_core::harness_levels::Level { path: p.path, side };
            let document = self.required_harness_document()?;
            let cs = seized_core::harness_levels::connect(doc, document, level, &[], to)?;
            return self.harness_project_commit("Connect cable level", cs);
        }
        let wire = o.text(hd::PATH_KIND_KEY) == hpa::PathKind::Wire.key();
        if let (Some(side), On::Pin(to), true) = (side, aim.on, wire) {
            let from = hpa::end(o, side);
            if from == to {
                return Ok(());
            }
            if matches!(from, End::Free(_)) {
                let cs = hpa::end_changes(p.path, side, to);
                return self.harness_project_commit("Reconnect", cs);
            }
            return self.reconnect_harness_wire(p.path, from, to);
        }
        self.move_harness_point(p, aim.point())
    }

    /// The selected objects the handles move.
    fn harness_movable(&self) -> Vec<ObjectId> {
        let Ok(doc) = self.project_doc() else {
            return Vec::new();
        };
        self.selection3d
            .iter()
            .copied()
            .filter(|id| doc.get(*id).is_some_and(hm::movable))
            .collect()
    }

    /// The one selected imported model, which can be scaled (HPRJ-078).
    pub(crate) fn harness_scalable(&self) -> Option<ObjectId> {
        let ([id], Ok(doc)) = (&self.selection3d[..], self.project_doc()) else {
            return None;
        };
        doc.get(*id).filter(|o| hx::is_imported(o)).map(|o| o.id)
    }

    /// Where the handles stand: at the chosen point, else at the selection.
    fn harness_handle_frame(&self) -> Option<Placement> {
        if let Some((_, t)) = self.chosen_harness_point() {
            return Some(Placement {
                t,
                ..Placement::default()
            });
        }
        let ids = self.harness_movable();
        hm::handle_frame(self.project_doc().ok()?, &ids, self.harness_mouse.local)
    }

    fn harness_grips(&self) -> Vec<Grip> {
        if self.harness_waits_for_points() {
            return Vec::new();
        }
        let reach = self.settings.int(prefs::HANDLE_REACH_SETTING) as f64;
        let size = self.view3d.points(reach);
        if let Some((_, at)) = self.harness_pattern_set() {
            return vec![handles3d::pattern_grip(at, size)];
        }
        let point = self.chosen_harness_point().is_some();
        let mode = self.harness_mouse.handles.filter(|m| match m {
            Handles::Move => true,
            // A point has a place only.
            Handles::Rotate => !point,
            Handles::Scale => !point && self.harness_scalable().is_some(),
        });
        let mut out = match (mode, self.harness_handle_frame()) {
            (Some(m), Some(frame)) => grips(m, &frame, size),
            _ => Vec::new(),
        };
        // Longer than the other handles, so that they stay apart.
        out.extend(self.harness_fold_grips(size * 1.5));
        out
    }

    /// What dragging handle `h` does so far: the motion, and the frame it is seen from.
    fn harness_motion(&self, h: Handle, d: &Dragged) -> Option<(Placement, Placement)> {
        let frame = self.harness_handle_frame()?;
        let m = motion(h, &frame, &self.view3d.camera, &d.from, &d.to)?;
        Some((m, frame))
    }

    fn drop_harness_handle(&mut self, h: Handle, d: &Dragged) -> Result<(), String> {
        match h {
            Handle::Pattern => {
                self.turn_harness_pattern(d);
                return Ok(());
            }
            Handle::Arm(side) => return self.drop_harness_fold(side, d),
            _ => {}
        }
        let Some((m, frame)) = self.harness_motion(h, d) else {
            return Ok(());
        };
        if let Some((p, at)) = self.chosen_harness_point() {
            let to = at + m.t;
            return self.move_harness_point(p, [to.x, to.y, to.z]);
        }
        let ids = self.harness_movable();
        let local = self.harness_mouse.local;
        match h {
            Handle::Axis(_) | Handle::Plane(_) => {
                self.move_harness_objects(&ids, [m.t.x, m.t.y, m.t.z], false)
            }
            Handle::Ring(k) => {
                let degrees = handles3d::turned(&m, frame.q.rotate(AXES[k]));
                self.rotate_harness_objects(&ids, k, degrees, local)
            }
            Handle::Scale => {
                let id = self.harness_scalable().ok_or("Select an imported model")?;
                let now = self.project_doc()?.get(id).map_or(1.0, hx::scale);
                self.scale_harness_model(id, now * m.scale)
            }
            Handle::Pattern | Handle::Arm(_) => Ok(()),
        }
    }

    /// Where the dragged point goes.
    fn harness_point_aim(&mut self, p: PathPoint, d: &Dragged) -> Option<Aim> {
        let at = self
            .harness_path_points()
            .into_iter()
            .find(|(q, _)| *q == p)?
            .1;
        self.harness_aim(&d.to, Some(at))
    }

    fn harness_dragged(&mut self, d: &Dragged) -> Result<(), String> {
        // HWS-032: the drag turns the path; where it goes is drawn meanwhile.
        if self.harness_bends() {
            return if d.done {
                self.bend_harness_to(&d.to)
            } else {
                Ok(())
            };
        }
        let grabbed = match self.harness_mouse.grabbed {
            Some(g) => g,
            None => {
                let at = self.view3d.pixels(&d.from);
                let free = !self.harness_mouse.zoom_area && !self.harness_waits_for_points();
                let handle = || grab(&self.harness_grips(), &self.view3d.camera, at);
                let g = match free.then(handle).flatten() {
                    Some(h) => Grabbed::Handle(h),
                    None => free
                        .then(|| self.harness_point_under(&d.from))
                        .flatten()
                        .map_or(Grabbed::Frame, Grabbed::Point),
                };
                self.harness_mouse.grabbed = Some(g);
                g
            }
        };
        if !d.done {
            return Ok(());
        }
        self.harness_mouse.grabbed = None;
        match grabbed {
            Grabbed::Handle(h) => self.drop_harness_handle(h, d),
            Grabbed::Point(p) => {
                self.harness_mouse.point = Some(p);
                match self.harness_point_aim(p, d) {
                    Some(aim) => self.drop_harness_point(p, aim),
                    None => Ok(()),
                }
            }
            Grabbed::Frame if self.harness_mouse.zoom_area => {
                self.harness_mouse.zoom_area = false;
                let (a, b) = (self.view3d.pixels(&d.from), self.view3d.pixels(&d.to));
                let (x, y) = self.view3d.size_px;
                let size = (f64::from(x), f64::from(y));
                self.view3d.camera.zoom_area(a, b, size);
                Ok(())
            }
            Grabbed::Frame => {
                if !self.harness_waits_for_points() {
                    self.select_harness_frame(d);
                }
                Ok(())
            }
        }
    }

    /// The selection frame (HPRJ-080): drawn to the right it takes what lies inside, to the
    /// left what it touches too, as in layout spaces; with Ctrl added to the selection.
    pub(crate) fn select_harness_frame(&mut self, d: &Dragged) {
        let Some(shapes) = self.harness_shapes() else {
            return;
        };
        let (a, b) = (self.view3d.pixels(&d.from), self.view3d.pixels(&d.to));
        let camera = self.view3d.camera;
        let Ok(doc) = self.project_doc() else { return };
        // An object of several bodies lies inside when all of them do.
        let mut taken: Vec<(ObjectId, bool)> = Vec::new();
        for s in &shapes.all {
            if !doc.get(s.id).is_some_and(hd::selectable) {
                continue;
            }
            let on = framed(&s.mesh, &camera, a, b);
            match taken.iter_mut().find(|t| t.0 == s.id) {
                Some(t) if b.0 < a.0 => t.1 |= on,
                Some(t) => t.1 &= on,
                None => taken.push((s.id, on)),
            }
        }
        if !d.to.ctrl {
            self.selection3d.clear();
        }
        self.harness_mouse.point = None;
        for (id, _) in taken.into_iter().filter(|t| t.1) {
            if !self.selection3d.contains(&id) {
                self.selection3d.push(id);
            }
        }
    }

    /// The right button ends what is running (HWS-001: finishing a path) or, in interactive
    /// visibility, hides what it is pressed on (HPRJ-065). `true` when it was taken.
    fn harness_secondary(&mut self, c: &Click) -> Result<bool, String> {
        if let Some(d) = &self.harness_drawing {
            if d.draft.start.is_none() {
                self.harness_drawing = None;
            } else if let Err(e) = self.finish_harness_path(None)
                && let Some(d) = &mut self.harness_drawing
            {
                d.message = Some(e);
            }
            return Ok(true);
        }
        // HWS-052: the settings of a prototype are accepted, as with Continue.
        if self.harness_prototype_asks() {
            // What stands in the way is shown beside them.
            let _ = self.continue_harness_prototype();
            return Ok(true);
        }
        if self.harness_add_point.take().is_some() || self.end_harness_clicks() {
            return Ok(true);
        }
        if let Some(r) = &self.harness_route_clicks {
            if matches!(&r.step, Step::Manual(s) if !s.is_empty()) {
                self.finish_manual_route()?;
            } else {
                self.harness_route_clicks = None;
            }
            return Ok(true);
        }
        let measure = self.harness_panel.as_mut().map(|p| &mut p.measure);
        if let Some(m) = measure.filter(|m| m.active) {
            if !m.links.end() {
                m.stop();
            }
            return Ok(true);
        }
        if let Some(n) = self.harness_navigator.as_mut().filter(|n| n.armed) {
            n.armed = false;
            return Ok(true);
        }
        if self.end_hub_placing() {
            return Ok(true);
        }
        let under = self.harness_objects_under(c).first().copied();
        let interactive = self
            .harness_panel
            .as_ref()
            .is_some_and(|p| p.view.interactive);
        if let (true, Some(id)) = (interactive, under) {
            if !self.project_doc()?.get(id).is_some_and(hd::hidden) {
                self.toggle_harness_state(id, hd::HIDDEN_KEY)?;
            }
            return Ok(true);
        }
        if let Some(id) = under.filter(|id| !self.selection3d.contains(id)) {
            self.selection3d = vec![id];
        }
        Ok(false)
    }

    /// Follows the mouse over the 3D view of the open document; called each frame after the
    /// view.
    pub(crate) fn harness_mouse_3d(&mut self, resp: &egui::Response, i: &I18n) {
        let ctx = &resp.ctx;
        if resp.clicked() || resp.secondary_clicked() || resp.drag_started() {
            // Delete and the clipboard are for the view now, not for a page.
            self.canvas.has_keys = false;
        }
        self.harness_command_keys(ctx);
        self.harness_mouse_keys(ctx);
        if let Some(d) = self.view3d.dragged {
            let r = self.harness_dragged(&d);
            self.harness_report(r);
        }
        let ended = match self.view3d.secondary.take() {
            Some(c) => {
                let r = self.harness_secondary(&c);
                let ended = !matches!(r, Ok(false));
                self.harness_report(r.map(drop));
                ended
            }
            None => false,
        };
        if !ended && !self.harness_waits_for_points() {
            self.harness_context_menu(resp, i);
        }
        let hover = self.view3d.hover;
        self.harness_mouse.hovered = hover
            .filter(|_| self.view3d.dragged.is_none())
            .and_then(|c| self.harness_objects_under(&c).first().copied());
        let hint =
            self.harness_mouse.hovered.zip(hover).and_then(|(id, c)| {
                crate::harness_trays_ui::hint(self.project_doc().ok()?, id, &c)
            });
        if let Some(text) = hint {
            resp.clone().on_hover_ui_at_pointer(|ui| {
                ui.label(text);
            });
        }
        // While the wheel button turns the view there is no hover: it keeps turning about
        // the object the turn began over.
        if hover.is_some() {
            let under: Vec<ObjectId> = self.harness_mouse.hovered.into_iter().collect();
            self.view3d.pivot = self
                .harness_shapes()
                .and_then(|s| s.bounds(&under))
                .map(|(lo, hi)| (lo + hi) * 0.5);
        }
        let mut marks = match self.open_harness_document_id() {
            Some(document) => self.harness_marks(document, ctx),
            None => Vec::new(),
        };
        marks.extend(self.harness_pointer_marks(hover.as_ref()));
        if marks != self.view3d.overlay {
            self.view3d.overlay = marks;
            ctx.request_repaint();
        }
    }

    /// The commands of the object under the right button (HPRJ-026).
    fn harness_context_menu(&mut self, resp: &egui::Response, i: &I18n) {
        let mut asks: Vec<crate::harness_library_ui::Ask> = Vec::new();
        egui::Popup::context_menu(resp).show(|ui| match self.selection3d.first() {
            Some(id) => crate::harness_menu_ui::menu(self, ui, i, *id, &mut asks),
            None => crate::harness_menu_ui::empty_menu(ui, i, &mut asks),
        });
        for a in asks {
            let r = a(self);
            self.harness_report(r);
        }
    }

    /// What went wrong is said in the document panel.
    pub(crate) fn harness_report(&mut self, r: Result<(), String>) {
        if let Err(e) = r {
            match &mut self.harness_panel {
                Some(p) => p.message = Some(e),
                None => self.report_error(e),
            }
        }
    }

    /// Before a command that waits for clicks: whichever waited until now is over, or it would
    /// take the new one's clicks.
    pub(crate) fn harness_clicks_anew(&mut self) {
        self.end_harness_clicks();
        self.harness_drawing = None;
        self.harness_route_clicks = None;
        self.harness_prototype = None;
        // HPRJ-087: a measurement goes with the next command.
        if let Some(p) = &mut self.harness_panel {
            p.measure.stop();
        }
    }

    /// Whether a command waits for a click in the view.
    pub(crate) fn harness_clicks_wait(&self) -> bool {
        self.harness_waits_for_points()
            || self.harness_reshape.is_some()
            || self.harness_attaching.is_some()
            || self.harness_points.is_some()
            || self.harness_align.is_some()
            || self.harness_bend.is_some()
            || self.harness_background_placing.is_some()
            || self.harness_cutting_pick.is_some()
            || self.harness_reconnect.is_some()
    }

    /// Ends the commands that wait for clicks one after the other. `true` when one did.
    fn end_harness_clicks(&mut self) -> bool {
        self.harness_reshape.take().is_some()
            | self.harness_attaching.take().is_some()
            | self.harness_adding.take().is_some()
            | self.harness_points.take().is_some()
            | self.harness_align.take().is_some()
            | self.harness_aid.take().is_some()
            | self.harness_bend.take().is_some()
            | self.harness_background_placing.take().is_some()
            | self.harness_cutting_pick.take().is_some()
            | self.harness_reconnect.take().is_some()
            | self.end_hub_placing()
            | self.end_harness_prototype()
    }

    /// Esc lets go of the point, then the handles; Delete takes the chosen control point,
    /// else the selection away.
    fn harness_mouse_keys(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() || !self.view3d.hovered {
            return;
        }
        if self.harness_aid.is_some() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.harness_aid = None;
            return;
        }
        if let Some(m) = self
            .harness_panel
            .as_mut()
            .map(|p| &mut p.measure)
            .filter(|m| m.active)
        {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                m.stop();
            } else if ctx.input(|i| i.key_pressed(egui::Key::Delete)) {
                m.links.clear();
            }
            return;
        }
        if self.harness_waits_for_points() {
            return;
        }
        if !self.harness_clicks_wait() && ctx.input(|i| i.key_pressed(egui::Key::Space)) {
            let r = self.repeat_harness_align();
            self.harness_report(r);
            return;
        }
        let (esc, del) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::Escape),
                i.key_pressed(egui::Key::Delete),
            )
        });
        if esc && self.end_harness_clicks() {
            return;
        }
        let m = &mut self.harness_mouse;
        if esc && m.dimension.take().is_some() {
            return;
        }
        if esc && !std::mem::take(&mut m.zoom_area) && m.point.take().is_none() {
            m.handles = None;
            // HPRJ-065: what was shown stays shown.
            if let Some(p) = &mut self.harness_panel {
                p.view.interactive = false;
            }
        }
        if del && !self.selection3d.is_empty() {
            let r = match self.chosen_harness_point() {
                Some((p, _)) => self.remove_harness_point(p),
                None if self.chosen_harness_dimension().is_some() => {
                    let d = self.harness_mouse.dimension.expect("just seen");
                    self.delete_harness_dimension(d.path, d.k)
                }
                None => self.delete_harness_selection(),
            };
            self.harness_report(r);
        }
    }

    fn remove_harness_point(&mut self, p: PathPoint) -> Result<(), String> {
        let doc = self.project_doc()?;
        let cp =
            p.k.checked_sub(1)
                .and_then(|n| hpa::control_points(doc, p.path).get(n).map(|c| c.id))
                .ok_or("A path keeps its two ends")?;
        let cs = hpa::remove_control_point(doc, cp)?;
        self.harness_mouse.point = None;
        self.harness_project_commit("Remove control point", cs)
    }

    /// The objects outlined: under the mouse in the view and in the tree, with the organizers
    /// a path runs in when the whole path is shown (HPRJ-079).
    fn harness_hot(&self) -> Vec<ObjectId> {
        let Ok(doc) = self.project_doc() else {
            return Vec::new();
        };
        let view = self
            .harness_mouse
            .hovered
            .filter(|_| self.settings.bool(vis::HOVER_SETTING));
        let tree = self
            .harness_panel
            .as_ref()
            .and_then(|p| p.hovered)
            .filter(|_| self.settings.bool(vis::TREE_SETTING));
        let whole = self.settings.bool(vis::WHOLE_PATH_SETTING);
        [view, tree]
            .into_iter()
            .flatten()
            .filter_map(|id| doc.get(id))
            .flat_map(|o| if whole { vis::whole(o) } else { vec![o.id] })
            .collect()
    }

    /// What the mouse and the running command draw over the scene.
    fn harness_pointer_marks(&mut self, hover: Option<&Click>) -> Vec<Mark3d> {
        let mut out = Vec::new();
        let (Some(shapes), Some(document)) =
            (self.harness_shapes(), self.open_harness_document_id())
        else {
            return out;
        };
        self.annotation_marks_3d(&mut out, document);
        // HPRJ-079: a permanent highlight is seen through what stands before it.
        let looks = self.harness_looks(document);
        for (id, color) in &looks.highlighted {
            let color = color.map_or(screen(looks.colors.permanent), |[r, g, b]| {
                egui::Color32::from_rgb(r, g, b)
            });
            outline(&mut out, &shapes, *id, color);
        }
        let waits = self.harness_waits_for_points();
        if !waits {
            for id in self.harness_hot() {
                outline(&mut out, &shapes, id, screen(looks.colors.hovered));
            }
        }
        self.route_marks(&mut out);
        self.harness_command_marks(&mut out, hover);
        self.harness_align_marks(&mut out, &shapes, hover);
        let held = match self.harness_mouse.grabbed {
            Some(Grabbed::Handle(h)) => self.view3d.dragged.map(|d| (h, d)),
            _ => None,
        };
        let ring = held.as_ref().filter(|(h, _)| *h == Handle::Pattern);
        self.harness_pattern_marks(&mut out, &shapes, ring.map(|(_, d)| d));
        let arm = held.as_ref().and_then(|(h, d)| match h {
            Handle::Arm(side) => Some((*side, d)),
            _ => None,
        });
        self.harness_fold_marks(&mut out, arm);
        let from_end = self.harness_mouse.from_end;
        let chosen = self.harness_mouse.point;
        out.extend(
            self.harness_path_points()
                .into_iter()
                .map(|(p, at)| Mark3d::Point {
                    at,
                    color: if from_end == Some(p) { HOVER } else { PREVIEW },
                    filled: chosen == Some(p) || from_end == Some(p),
                }),
        );
        self.harness_drag_marks(&mut out, &shapes, hover);
        let pointer = self.view3d.dragged.map(|d| d.to).or(hover.copied());
        if let Some(c) = pointer {
            self.harness_bend_marks(&mut out, &c);
            self.harness_background_marks(&mut out, &c);
        }
        let tip = self
            .harness_mouse
            .hovered
            .filter(|_| !waits && self.settings.bool(vis::HOVER_SETTING));
        if let (Some(c), Some(id), Ok(doc)) = (hover, tip, self.project_doc())
            && let Some(o) = doc.get(id)
        {
            out.push(handles3d::text(c.origin, vis::tooltip(doc, o)));
        }
        out
    }

    /// The annotations' texts and their lines to what they are about (HWS-021).
    fn annotation_marks_3d(&self, out: &mut Vec<Mark3d>, document: ObjectId) {
        use seized_core::harness_auxiliary as ax;
        let hidden = self
            .harness_panel
            .as_ref()
            .is_some_and(|p| p.find.hide_auxiliary);
        let (false, Ok(doc)) = (hidden, self.project_doc()) else {
            return;
        };
        let vec = |[x, y, z]: [f64; 3]| seized_geom::view3d::v3(x, y, z);
        for o in ax::annotations(doc, document)
            .into_iter()
            .filter(|o| !hd::hidden(o))
        {
            if let Some((a, b)) = ax::leader(doc, o) {
                out.push(Mark3d::Line {
                    points: vec![vec(a), vec(b)],
                    color: PREVIEW,
                    width: 1.0,
                });
            }
            let at = vec(hm::origin(doc, o));
            out.push(handles3d::text(at, o.text(ax::TEXT_KEY).to_string()));
        }
    }

    /// The segments clicked so far for Manual route, its first point for the semi-automatic
    /// one (HPRJ-054, HPRJ-056), the stretch Route path segment takes (HPRJ-055), and what
    /// Merge control points moves (HPRJ-077).
    fn route_marks(&self, out: &mut Vec<Mark3d>) {
        if let Some(at) = self.harness_first_spot() {
            out.push(Mark3d::Point {
                at,
                color: HOVER,
                filled: true,
            });
        }
        let (Some(r), Ok(doc)) = (&self.harness_route_clicks, self.project_doc()) else {
            return;
        };
        match &r.step {
            Step::Manual(segments) => {
                for s in segments {
                    let Some(o) = doc.get(s.organizer) else {
                        continue;
                    };
                    if let Some(points) = seized_core::harness_course::segment(doc, o, s.index) {
                        out.push(Mark3d::Line {
                            points,
                            color: HOVER,
                            width: 5.0,
                        });
                    }
                }
            }
            Step::Segment(Some((path, k))) => {
                let points = doc.get(*path).map(|o| hpa::points(doc, o));
                if let Some(w) = points.as_ref().and_then(|p| p.get(*k..k + 2)) {
                    out.push(Mark3d::Line {
                        points: w.iter().map(|p| p.at).collect(),
                        color: HOVER,
                        width: 5.0,
                    });
                }
            }
            Step::Between(Some(at)) => out.push(Mark3d::Point {
                at: *at,
                color: HOVER,
                filled: true,
            }),
            _ => {}
        }
    }

    /// The handles, what a drag does so far, and the frame being drawn.
    fn harness_drag_marks(
        &mut self,
        out: &mut Vec<Mark3d>,
        shapes: &Shapes,
        hover: Option<&Click>,
    ) {
        let grabbed = self.harness_mouse.grabbed;
        let grips = self.harness_grips();
        let active = match grabbed {
            Some(Grabbed::Handle(h)) => Some(h),
            _ => hover.and_then(|c| grab(&grips, &self.view3d.camera, self.view3d.pixels(c))),
        };
        grip_marks(out, grips, active);
        let Some(d) = self.view3d.dragged.filter(|d| !d.done) else {
            return;
        };
        match grabbed {
            Some(Grabbed::Handle(h)) => {
                let marks = self.harness_motion_marks(shapes, h, &d);
                out.extend(marks.unwrap_or_default());
            }
            Some(Grabbed::Point(p)) => {
                let from = self.harness_path_points();
                let from = from.iter().find(|(q, _)| *q == p).map(|x| x.1);
                if let (Some(from), Some(aim)) = (from, self.harness_point_aim(p, &d)) {
                    self.moved_path_marks(out, p, aim.at);
                    handles3d::measured(out, &[from, aim.at]);
                }
            }
            Some(Grabbed::Frame) => {
                frame_marks(out, &self.view3d.camera, &d, self.harness_mouse.zoom_area);
            }
            None => {}
        }
    }

    /// The path of point `p` as it runs with that point at `to`.
    fn moved_path_marks(&self, out: &mut Vec<Mark3d>, p: PathPoint, to: Vec3) {
        let Some((doc, o)) = self
            .project_doc()
            .ok()
            .and_then(|d| Some((d, d.get(p.path)?)))
        else {
            return;
        };
        let mut points = hpa::points(doc, o);
        if let Some(c) = points.get_mut(p.k) {
            c.at = to;
        }
        out.push(Mark3d::Line {
            points: hpa::evaluate_through(o, &points).polyline,
            color: PREVIEW,
            width: 3.0,
        });
    }

    fn harness_motion_marks(&self, shapes: &Shapes, h: Handle, d: &Dragged) -> Option<Vec<Mark3d>> {
        let mut out = Vec::new();
        let (m, frame) = self.harness_motion(h, d)?;
        if let Some((p, at)) = self.chosen_harness_point() {
            self.moved_path_marks(&mut out, p, at + m.t);
            handles3d::measured(&mut out, &[at, at + m.t]);
            return Some(out);
        }
        let document = self.open_harness_document_id()?;
        let doc = self.project_doc().ok()?;
        let ids = self.harness_movable();
        let degrees = match h {
            Handle::Ring(k) => handles3d::turned(&m, frame.q.rotate(AXES[k])),
            _ => 0.0,
        };
        match h {
            // Each about its own origin and axis.
            Handle::Ring(k) if self.harness_mouse.local => {
                for id in &ids {
                    let own = hm::handle_frame(doc, &[*id], true)?;
                    let turn = w3::turn(own.t, own.q.rotate(AXES[k]), degrees);
                    let with = hm::moving(doc, document, &[*id]);
                    let edges = shapes.of(&with).flat_map(|s| s.edges());
                    lines(&mut out, edges.map(|e| moved(e, &turn)), PREVIEW);
                }
            }
            _ => {
                let with = hm::moving(doc, document, &ids);
                let edges = shapes.of(&with).flat_map(|s| s.edges());
                lines(&mut out, edges.map(|e| moved(e, &m)), PREVIEW);
            }
        }
        // HPRJ-074: what the drag does to the fixed lengths, and why it would be refused.
        let changes = match h {
            Handle::Axis(_) | Handle::Plane(_) => {
                hm::move_objects(doc, document, &ids, [m.t.x, m.t.y, m.t.z], false)
            }
            Handle::Ring(k) => {
                hm::rotate_objects(doc, document, &ids, k, degrees, self.harness_mouse.local)
            }
            Handle::Scale | Handle::Pattern | Handle::Arm(_) => Ok(Vec::new()),
        };
        let mut label = match h {
            Handle::Axis(_) | Handle::Plane(_) => format!("{:.2} mm", m.t.length()),
            Handle::Ring(_) => format!("{degrees:.1}°"),
            Handle::Scale => format!("× {:.3}", m.scale),
            Handle::Pattern | Handle::Arm(_) => String::new(),
        };
        match changes {
            Ok(cs) if !self.harness_shows_lengths() => drop(cs),
            Ok(cs) => {
                for (text, within) in fl::live(doc, document, &cs) {
                    label += &format!("\n{}{text}", if within { "" } else { "! " });
                }
            }
            Err(why) => label += &format!("\n{why}"),
        }
        out.push(handles3d::text(m.apply(frame.t), label));
        Some(out)
    }
}

/// Object `id` outlined: a path along its line, all else by its edges.
fn outline(out: &mut Vec<Mark3d>, shapes: &Shapes, id: ObjectId, color: egui::Color32) {
    if let Some(l) = shapes.line(id) {
        out.push(Mark3d::Line {
            points: l.to_vec(),
            color,
            width: 4.0,
        });
        return;
    }
    let ids = [id];
    let edges = shapes.of(&ids).flat_map(|s| s.edges().iter().copied());
    lines(out, edges, color);
}

/// The lines above the view of a harness document: the handles, their axes and the design
/// aids (HPRJ-078, HWS-001).
pub fn bar(state: &mut AppState, ui: &mut egui::Ui, i: &I18n) {
    use crate::harness_aim_ui::Lock;
    let scalable = state.harness_scalable().is_some();
    let waits = state.harness_waits_for_points();
    let m = &mut state.harness_mouse;
    ui.horizontal_wrapped(|ui| {
        for (h, label, on) in [
            (None, "Select", true),
            (Some(Handles::Move), "Move", true),
            (Some(Handles::Rotate), "Rotate", true),
            (Some(Handles::Scale), "Scale", scalable),
        ] {
            let b = egui::Button::selectable(m.handles == h, i.tr(label));
            if ui.add_enabled(on, b).clicked() {
                m.handles = h;
            }
        }
        if m.handles.is_some() {
            ui.checkbox(&mut m.local, i.tr("Local axes"));
        }
        ui.separator();
        for (on, label) in [
            (&mut m.aids.surface, "On surfaces"),
            (&mut m.aids.free, "In free space"),
            (&mut m.aids.key_point, "On key points"),
        ] {
            ui.toggle_value(on, i.tr(label));
        }
        if waits {
            ui.separator();
            for (k, name) in ["X", "Y", "Z"].into_iter().enumerate() {
                let lock = Some(Lock::Axis(k));
                if ui
                    .selectable_label(m.aids.lock == lock, name)
                    .on_hover_text(i.tr("Only along this axis"))
                    .clicked()
                {
                    m.aids.lock = if m.aids.lock == lock { None } else { lock };
                }
            }
            for (k, name) in [(2, "XY"), (1, "XZ"), (0, "YZ")] {
                let lock = Some(Lock::Plane(k));
                if ui
                    .selectable_label(m.aids.lock == lock, name)
                    .on_hover_text(i.tr("Only in this plane"))
                    .clicked()
                {
                    m.aids.lock = if m.aids.lock == lock { None } else { lock };
                }
            }
        }
    });
}
