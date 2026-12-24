//! What the mouse picks in the 3D view (T14.8, ADR-0235; spec P3D-008, P3D-012, P3D-039):
//! selecting items by click and by frame, and turning the pointer into the surface point, edge,
//! face or item a running command asks for.

use std::collections::HashSet;

use eframe::egui::{self, Color32};
use seized_core::arrange3d as ar;
use seized_core::copper as cu;
use seized_core::edit3d as e3;
use seized_core::logic3d::{self as lg, Kind};
use seized_core::mechanics3d as m3;
use seized_core::object::{Document, Object, ObjectId};
use seized_core::placement3d as p3;
use seized_core::routing3d as r3;
use seized_geom::model3d::Rigid;
use seized_geom::pick3d::{Body, FaceHit, Ray, SnapKind, SnapPoint};
use seized_geom::view3d::{Vec3, v3};

use crate::state::AppState;
use crate::tools3d_ui::{Command, Running};
use crate::viewport3d::{Click, Dragged, Mark3d};
use crate::wiring_commands3d_ui::Hit;

/// The colours of what is drawn over the scene.
pub const HOVER_COLOR: Color32 = Color32::from_rgb(30, 110, 220);
pub const PREVIEW_COLOR: Color32 = Color32::from_rgb(20, 140, 60);
pub const REFUSED_COLOR: Color32 = Color32::from_rgb(210, 30, 30);
pub const SNAP_COLOR: Color32 = Color32::from_rgb(230, 120, 0);
pub const LINE_COLOR: Color32 = Color32::from_rgb(150, 40, 170);

/// An item with more edges than this is outlined by its box while the mouse is over it.
const MAX_HOVER_EDGES: usize = 400;
/// Crossings of mounting grids offered as snap points at most.
const MAX_GRID_SNAPS: usize = 5000;

/// What a step of a command picks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Want {
    /// A point of a mounting surface.
    Surface,
    /// Where moved items go: onto a mounting surface, else along what they stand on.
    Drop,
    /// Any point: a snap point, a point of a face or of the ground.
    Point,
    /// A point of the layout space's ground.
    Ground,
    /// An edge of an item, an auxiliary line or an axis of a mounting aid; its end nearer the
    /// mouse comes last.
    Edge,
    /// A snap point, else an edge, else any point (P3D-040).
    PointOrEdge,
    /// A face of an item.
    Face,
    /// A length-variable item: a rail or a duct.
    LengthItem,
    /// Any point, the snap points of the routing paths first (RTE-013).
    PathPoint,
    /// A manual routing path.
    Path,
    /// A connection point, else the item that has the face under the mouse (P3D-035).
    ConnectionPoint,
    /// A path, aid, grip or arrow of the routing commands (ADR-0243).
    Wiring(crate::wiring_commands3d_ui::Target),
    /// A grip, arrow or place of the copper commands (ADR-0252).
    Copper(crate::copper_commands3d_ui::Target),
}

/// Something picked.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pick {
    pub at: Vec3,
    pub item: Option<ObjectId>,
    /// The mounting surface, and the point in its coordinates.
    pub surface: Option<(ObjectId, (f64, f64))>,
    /// Out of the face picked; upwards on the ground.
    pub normal: Vec3,
    pub face: Option<usize>,
    pub edge: Option<(Vec3, Vec3)>,
    pub snap: Option<SnapKind>,
    /// The connection point picked.
    pub point: Option<ObjectId>,
    /// Which part of the item: a control point, corner, segment, elbow or axis.
    pub part: Option<usize>,
    /// The mounting point, base point or mounting grid that takes what is placed, turned as
    /// it is itself (P3D-018).
    pub aid: Option<ObjectId>,
}

/// How far something can be moved at once along a line, mm.
pub(crate) const FAR: f64 = 1e5;

impl Pick {
    /// Point `at`, on nothing.
    pub fn at(at: Vec3) -> Pick {
        Pick {
            at,
            item: None,
            surface: None,
            normal: v3(0.0, 0.0, 1.0),
            face: None,
            edge: None,
            snap: None,
            point: None,
            part: None,
            aid: None,
        }
    }

    /// The point half way to `other`, picked the same way (P3D-012: Ctrl picks two points).
    pub fn half_way(&self, other: &Pick) -> Pick {
        let mut p = *other;
        p.aid = None;
        p.at = (self.at + other.at) * 0.5;
        p.surface = match (self.surface, other.surface) {
            (Some((a, x)), Some((b, y))) if a == b => {
                Some((a, ((x.0 + y.0) / 2.0, (x.1 + y.1) / 2.0)))
            }
            (_, s) => s,
        };
        p
    }
}

/// What limits a pick.
#[derive(Debug, Clone, Default)]
pub struct Limits {
    /// The mounting surface the command stays on.
    pub surface: Option<ObjectId>,
    /// Items not picked: the ones being moved.
    pub without: HashSet<ObjectId>,
    /// Where the moved items were picked up, and out of what they stand on.
    pub from: Option<(Vec3, Vec3)>,
}

/// The first point of the ground the mouse is over. Looking along the ground there is none:
/// then the point below what is seen in the middle of the scene.
fn ground(ray: &Ray, z: f64) -> Vec3 {
    let (origin, up) = (v3(0.0, 0.0, z), v3(0.0, 0.0, 1.0));
    let p = if ray.dir.z.abs() > 1e-3 {
        ray.on_plane(origin, up)
    } else {
        ray.on_plane(origin, ray.dir)
    };
    let p = p.unwrap_or(origin);
    v3(p.x, p.y, z)
}

/// Which of two points the mouse means, by how far along the ray and beside it they lie: the
/// one nearer the ray, of two in line the front one.
pub(crate) fn nearer(a: (f64, f64), b: (f64, f64)) -> std::cmp::Ordering {
    if (a.1 - b.1).abs() < 1e-6 {
        a.0.total_cmp(&b.0)
    } else {
        a.1.total_cmp(&b.1)
    }
}

/// The lines around box `lo..hi` at `t`.
pub fn box_marks(t: &Rigid, lo: Vec3, hi: Vec3, color: Color32) -> Vec<Mark3d> {
    let c = |x: f64, y: f64, z: f64| t.apply(v3(x, y, z));
    let ring = |z: f64| {
        vec![
            c(lo.x, lo.y, z),
            c(hi.x, lo.y, z),
            c(hi.x, hi.y, z),
            c(lo.x, hi.y, z),
            c(lo.x, lo.y, z),
        ]
    };
    let mut lines = vec![ring(lo.z), ring(hi.z)];
    for (x, y) in [(lo.x, lo.y), (hi.x, lo.y), (hi.x, hi.y), (lo.x, hi.y)] {
        lines.push(vec![c(x, y, lo.z), c(x, y, hi.z)]);
    }
    lines
        .into_iter()
        .map(|points| line(points, color, 2.0))
        .collect()
}

pub fn line(points: Vec<Vec3>, color: Color32, width: f32) -> Mark3d {
    Mark3d::Line {
        points,
        color,
        width,
    }
}

/// The outline of `body`, drawn while the mouse is over it.
fn body_marks(body: &Body<ObjectId>) -> Vec<Mark3d> {
    let edges = &body.model.edges;
    if edges.is_empty() || edges.len() > MAX_HOVER_EDGES {
        return body.bounds().map_or(Vec::new(), |(lo, hi)| {
            box_marks(&body.at, lo, hi, HOVER_COLOR)
        });
    }
    edges
        .iter()
        .map(|e| {
            let points = e.iter().map(|p| body.at.apply(*p)).collect();
            line(points, HOVER_COLOR, 1.5)
        })
        .collect()
}

/// Aid `o` as drawn when it is selected, or carried along by `t`.
pub fn aid_marks(doc: &Document, o: &Object, t: &Rigid, color: Color32) -> Vec<Mark3d> {
    if is_outline(o) {
        return surface_marks(doc, o, color);
    }
    if lg::kind(o) == Some(Kind::MountingGrid) {
        // Its outline: a mark on every crossing would hide the panel below a fine grid.
        let w = t.then_inner(&lg::world(doc, o));
        let (x, y) = lg::grid_points(doc, o)
            .into_iter()
            .fold((0.0, 0.0), |(x, y): (f64, f64), p| (x.max(p.0), y.max(p.1)));
        let corners = [(0.0, 0.0), (x, 0.0), (x, y), (0.0, y), (0.0, 0.0)];
        let points = corners.map(|(x, y)| w.apply(v3(x, y, 0.0)));
        return vec![line(points.into(), color, 3.0)];
    }
    match e3::aid_shape(doc, o) {
        Some(e3::AidShape::Line(a, b)) => vec![line(vec![t.apply(a), t.apply(b)], color, 3.0)],
        Some(e3::AidShape::Points(points)) => points
            .into_iter()
            .map(|p| Mark3d::Point {
                at: t.apply(p),
                color,
                filled: true,
            })
            .collect(),
        None => Vec::new(),
    }
}

/// `p` put onto the crossing of mounting grid `grid` nearest it, when within `reach`.
pub fn on_grid(doc: &Document, grid: &Object, p: &Pick, reach: f64) -> Option<Pick> {
    let at = lg::grid_snap(doc, grid, p.at, reach)?.translation;
    let surface = doc.get(grid.parent?)?;
    let on = lg::world(doc, surface).inverse().apply(at);
    Some(Pick {
        at,
        surface: Some((surface.id, (on.x, on.y))),
        snap: Some(SnapKind::Aid),
        aid: Some(grid.id),
        ..*p
    })
}

/// Whether `o` is a mounting surface or a placement area: outlined, and selected by its
/// outline.
fn is_outline(o: &Object) -> bool {
    matches!(
        lg::kind(o),
        Some(Kind::MountingSurface | Kind::PlacementArea)
    )
}

/// The outline of mounting surface or placement area `surface`.
pub fn surface_marks(doc: &Document, surface: &Object, color: Color32) -> Vec<Mark3d> {
    let w = lg::world(doc, surface);
    let mut points: Vec<Vec3> = lg::outline(surface)
        .into_iter()
        .map(|(x, y)| w.apply(v3(x, y, 0.0)))
        .collect();
    points.extend(points.first().copied());
    vec![line(points, color, 2.0)]
}

/// The snap points of the mounting aids of `space` (P3D-028, P3D-030, P3D-032, P3D-039):
/// mounting and base points, grid crossings, and the ends and crossings of auxiliary lines.
fn aids(
    doc: &Document,
    space: ObjectId,
    shown: &dyn Fn(ObjectId) -> bool,
) -> Vec<SnapPoint<ObjectId>> {
    let mut out = Vec::new();
    let mut add = |at: Vec3, id: Option<ObjectId>| {
        out.push(SnapPoint {
            at,
            kind: SnapKind::Aid,
            id,
        });
    };
    let mut grid = 0;
    for item in p3::items_in(doc, space).into_iter().filter(|o| shown(o.id)) {
        for o in lg::of_item(doc, item.id) {
            match lg::kind(o) {
                Some(Kind::MountingPoint | Kind::BasePoint) => {
                    add(lg::world(doc, o).translation, Some(item.id));
                }
                Some(Kind::MountingLine) => {
                    for d in [0.0, f64::INFINITY] {
                        add(lg::along_line(doc, o, d).translation, Some(item.id));
                    }
                }
                Some(Kind::MountingGrid) if grid < MAX_GRID_SNAPS => {
                    let w = lg::world(doc, o);
                    for (x, y) in lg::grid_points(doc, o) {
                        add(w.apply(v3(x, y, 0.0)), Some(item.id));
                        grid += 1;
                    }
                }
                _ => {}
            }
        }
    }
    for o in doc.children(space).filter(|o| o.class == e3::AUX_CLASS) {
        let (a, b) = e3::aux_ends(o);
        add(a, None);
        add(b, None);
    }
    for p in e3::intersections(doc, space, 0.5) {
        add(p, None);
    }
    out
}

/// How far the axes of mounting and base points reach to either side, mm.
const AXIS_ARM: f64 = 50.0;

impl AppState {
    /// The point nearest the mouse on the line through `from` along `axis`: a snap point's
    /// projection, else on the grid.
    pub(crate) fn pick_along(&self, from: Vec3, axis: Vec3, c: &Click) -> Option<Pick> {
        let snapped = self
            .pick_3d(Want::Point, c, &Limits::default())
            .filter(|p| p.snap.is_some());
        let by = match &snapped {
            Some(p) => (p.at - from).dot(axis),
            None => {
                let at = c.ray().nearest_on(from - axis * FAR, from + axis * FAR);
                let by = (at - from).dot(axis);
                self.grid_3d().map_or(by, |step| (by / step).round() * step)
            }
        };
        Some(Pick {
            snap: snapped.and_then(|p| p.snap),
            ..Pick::at(from + axis * by)
        })
    }

    /// The lines of `space` that count as edges though no item has them (P3D-023, P3D-039):
    /// auxiliary lines, and while the mounting aids show the axes of mounting and base points.
    pub(crate) fn axes_3d(&self, doc: &Document, space: ObjectId) -> Vec<(Vec3, Vec3)> {
        let lines = doc.children(space).filter(|o| o.class == e3::AUX_CLASS);
        let mut out: Vec<(Vec3, Vec3)> = lines.map(e3::aux_ends).collect();
        if !self.view3d.show_aids {
            return out;
        }
        for body in &self.view3d.picker.bodies {
            for o in lg::of_item(doc, body.id) {
                if matches!(lg::kind(o), Some(Kind::MountingPoint | Kind::BasePoint)) {
                    let w = lg::world(doc, o);
                    let arm = |x, y, z| {
                        let a = v3(x, y, z) * AXIS_ARM;
                        (w.apply(-a), w.apply(a))
                    };
                    out.extend([arm(1.0, 0.0, 0.0), arm(0.0, 1.0, 0.0), arm(0.0, 0.0, 1.0)]);
                }
            }
        }
        out
    }

    /// The layout space open in the 3D view, when the mouse works on it: a harness document
    /// and a part's 3D window have commands of their own.
    pub(crate) fn mouse_space(&self) -> Option<ObjectId> {
        let space = self.view3d.layout_space?;
        self.session()?
            .doc
            .get(space)
            .filter(|o| o.class == seized_core::layout_space::CLASS)
            .map(|o| o.id)
    }

    /// The aid under the mouse that is edited by itself: an auxiliary line, and while the
    /// mounting aids show, one of those (P3D-033, P3D-039).
    pub(crate) fn aid_under(&self, ray: &Ray) -> Option<ObjectId> {
        let space = self.mouse_space()?;
        let doc = &self.session()?.doc;
        let reach = self.view3d.reach();
        let bodies: &[_] = if self.view3d.show_aids {
            &self.view3d.picker.bodies
        } else {
            &[]
        };
        bodies
            .iter()
            .flat_map(|b| lg::of_item(doc, b.id))
            .chain(doc.children(space))
            .filter_map(|o| {
                let near = match e3::aid_shape(doc, o)? {
                    e3::AidShape::Line(a, b) => ray.beside(ray.nearest_on(a, b)),
                    e3::AidShape::Points(points) => points
                        .into_iter()
                        .map(|p| ray.beside(p))
                        .min_by(|a, b| nearer(*a, *b))?,
                };
                Some((near, o.id))
            })
            .filter(|((_, beside), _)| *beside <= reach)
            .min_by(|(a, _), (b, _)| nearer(*a, *b))
            .map(|(_, id)| id)
    }

    /// The mounting surface or placement area whose outline is under the mouse while the
    /// mounting aids show (P3D-033). Apart from [`AppState::aid_under`], since they are not
    /// moved: an item dragged by its edge is.
    fn outline_under(&self, ray: &Ray) -> Option<ObjectId> {
        let doc = &self.session()?.doc;
        let reach = self.view3d.reach();
        let bodies = self.view3d.picker.bodies.iter();
        bodies
            .filter(|_| self.view3d.show_aids)
            .flat_map(|b| lg::of_item(doc, b.id))
            .filter(|o| is_outline(o))
            .filter_map(|o| {
                let w = lg::world(doc, o);
                let corners: Vec<Vec3> = lg::outline(o)
                    .into_iter()
                    .map(|(x, y)| w.apply(v3(x, y, 0.0)))
                    .collect();
                let next = corners.iter().cycle().skip(1);
                let near = corners
                    .iter()
                    .zip(next)
                    .map(|(a, b)| ray.beside(ray.nearest_on(*a, *b)))
                    .min_by(|a, b| nearer(*a, *b))?;
                Some((near, o.id))
            })
            .filter(|((_, beside), _)| *beside <= reach)
            .min_by(|(a, _), (b, _)| nearer(*a, *b))
            .map(|(_, id)| id)
    }

    /// The selected mounting surfaces and placement areas.
    pub(crate) fn selected_surfaces_3d(&self) -> Vec<ObjectId> {
        let doc = self.session().map(|s| &s.doc);
        let is = |id: &ObjectId| doc.and_then(|d| d.get(*id)).is_some_and(is_outline);
        self.selection3d.iter().copied().filter(is).collect()
    }

    /// The selected auxiliary lines and mounting aids.
    pub(crate) fn selected_aids_3d(&self) -> Vec<ObjectId> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        let is_aid = |id: &ObjectId| {
            let o = s.doc.get(*id);
            o.is_some_and(|o| e3::aid_shape(&s.doc, o).is_some())
        };
        let ids = self.selection3d.iter().copied();
        ids.filter(is_aid).collect()
    }

    /// The selected items with those grouped with them (P3D-023).
    pub(crate) fn selected_items_3d(&self) -> Vec<ObjectId> {
        self.session().map_or(Vec::new(), |s| {
            crate::edit3d_ui::with_groups(&s.doc, &self.selection3d)
        })
    }

    /// A click selects the item in front with its group, Ctrl adds or removes it, a click on
    /// nothing selects nothing.
    /// An auxiliary line or mounting aid under the mouse comes before the item behind it.
    pub(crate) fn select_3d_click(&mut self, c: &Click) {
        let ray = c.ray();
        if let Some(aid) = self.aid_under(&ray).or_else(|| self.outline_under(&ray)) {
            if !c.ctrl {
                self.selection3d = vec![aid];
            } else if self.selection3d.contains(&aid) {
                self.selection3d.retain(|id| *id != aid);
            } else {
                self.selection3d.push(aid);
            }
            return;
        }
        match self.routing_under(&c.ray()) {
            Some(Hit::Wire(id)) => return self.select_wire_3d(id, c.ctrl),
            Some(Hit::Aid(id)) => return self.select_3d(&[id], c.ctrl),
            None => {}
        }
        if !c.ctrl {
            self.wiring_ui.marked.clear();
        }
        let hit = self.view3d.picker.face(&c.ray()).map(|h| h.id);
        // MFG-025: a busbar stands for its copper bundle; with Shift it is taken alone.
        let ids = match (hit, self.session()) {
            (Some(id), Some(s)) if !c.shift => cu::with_bundle(&s.doc, id),
            _ => hit.into_iter().collect(),
        };
        self.select_3d(&ids, c.ctrl);
    }

    /// Selects items `ids` with their groups; `toggle` adds them or, when all are selected,
    /// takes them out.
    pub(crate) fn select_3d(&mut self, ids: &[ObjectId], toggle: bool) {
        let ids = self.session().map_or(Vec::new(), |s| {
            let mut all = crate::edit3d_ui::with_groups(&s.doc, ids);
            // A routing aid is no item: it is in no group.
            let aid = |id: &ObjectId| {
                s.doc
                    .get(*id)
                    .is_some_and(seized_core::routing_aids3d::is_aid)
            };
            all.extend(ids.iter().copied().filter(aid));
            all
        });
        if !toggle {
            self.selection3d = ids;
        } else if ids.iter().all(|id| self.selection3d.contains(id)) {
            self.selection3d.retain(|id| !ids.contains(id));
        } else {
            let new = ids.into_iter().filter(|id| !self.selection3d.contains(id));
            let new: Vec<ObjectId> = new.collect();
            self.selection3d.extend(new);
        }
    }

    /// A frame drawn to the right selects what lies inside, one drawn to the left what it
    /// touches too.
    pub(crate) fn select_3d_frame(&mut self, d: &Dragged) {
        let (a, b) = (self.view3d.pixels(&d.from), self.view3d.pixels(&d.to));
        let ids = self
            .view3d
            .picker
            .framed(&self.view3d.camera, a, b, b.0 < a.0);
        self.select_3d(&ids, d.to.ctrl);
    }

    /// The marks of the item under the mouse.
    pub(crate) fn hover_marks(&self, c: &Click) -> Vec<Mark3d> {
        let ray = c.ray();
        let aid = self.aid_under(&ray).or_else(|| self.outline_under(&ray));
        if let Some(s) = self.session()
            && let Some(o) = aid.and_then(|id| s.doc.get(id))
        {
            return aid_marks(&s.doc, o, &Rigid::IDENTITY, HOVER_COLOR);
        }
        self.view3d
            .picker
            .face(&c.ray())
            .and_then(|h| self.view3d.picker.body(h.id))
            .map_or(Vec::new(), body_marks)
    }

    /// The snap point under the mouse.
    fn snap_3d(
        &self,
        doc: &Document,
        space: ObjectId,
        ray: &Ray,
        l: &Limits,
    ) -> Option<SnapPoint<ObjectId>> {
        let picker = &self.view3d.picker;
        let aids = aids(doc, space, &|id| picker.body(id).is_some());
        picker
            .snap(ray, self.view3d.reach(), &aids)
            .filter(|s| s.id.is_none_or(|id| !l.without.contains(&id)))
    }

    /// The snap point of a routing path under the mouse (RTE-013): seen through what is in
    /// front, since a duct's path lies inside it.
    fn path_snap_3d(&self, doc: &Document, space: ObjectId, ray: &Ray) -> Option<Vec3> {
        let reach = self.view3d.reach();
        r3::all_paths(doc, space, self.routing_tolerance())
            .iter()
            .flat_map(r3::Path::snap_points)
            .map(|p| (ray.beside(p), p))
            .filter(|((_, beside), _)| *beside <= reach)
            .min_by(|(a, _), (b, _)| nearer(*a, *b))
            .map(|(_, p)| p)
    }

    /// The connection point under the mouse while the view shows them (RTE-012), with its
    /// item.
    pub(crate) fn connection_point_3d(&self, ray: &Ray) -> Option<&(ObjectId, r3::Point)> {
        let reach = self.view3d.reach();
        self.view3d
            .points
            .iter()
            .map(|p| (ray.beside(p.1.position), p))
            .filter(|((_, beside), _)| *beside <= reach)
            .min_by(|(a, _), (b, _)| nearer(*a, *b))
            .map(|(_, p)| p)
    }

    /// The point of a mounting surface under the mouse. What stands in front and has no
    /// mounting surface, a door say, is looked through: the preview shows where it goes.
    fn surface_pick(
        &self,
        doc: &Document,
        ray: &Ray,
        l: &Limits,
        snap: Option<SnapPoint<ObjectId>>,
    ) -> Option<Pick> {
        let surface = match l.surface.or(self.view3d.active_surface) {
            Some(id) => doc.get(id)?,
            None => self
                .view3d
                .picker
                .faces(ray)
                .iter()
                .filter(|h| !l.without.contains(&h.id))
                .find_map(|h| ar::surface_at(doc, h.id, h.point, h.normal))?,
        };
        let w = lg::world(doc, surface);
        let normal = w.apply_direction(v3(0.0, 0.0, 1.0));
        let p = w.inverse().apply(ray.on_plane(w.translation, normal)?);
        let reach = self.view3d.reach();
        let snapped = snap.and_then(|s| {
            let q = w.inverse().apply(s.at);
            ar::on_surface(surface, (q.x, q.y), reach).then_some((q, s.kind))
        });
        let (mut x, mut y) = snapped.map_or((p.x, p.y), |(q, _)| (q.x, q.y));
        if snapped.is_none()
            && let Some(step) = self.grid_3d()
        {
            (x, y) = ((x / step).round() * step, (y / step).round() * step);
        }
        // What stands on a rail is held across it.
        if let Some(centre) = ar::centre_line(doc, surface) {
            y = centre;
        }
        Some(Pick {
            at: w.apply(v3(x, y, 0.0)),
            item: surface.parent,
            surface: Some((surface.id, (x, y))),
            normal,
            snap: snapped.map(|(_, k)| k),
            ..Pick::at(Vec3::default())
        })
    }

    /// What can take a pick at `p` (P3D-018): for devices the mounting points, base points
    /// and grids there, then the mounting surfaces, where two panels meet, say.
    pub(crate) fn coinciding_3d(&self, r: &Running, p: &Pick) -> Vec<Pick> {
        let Some(s) = self.session().filter(|_| p.aid.is_none()) else {
            return vec![*p];
        };
        // Only while the command or the user has not settled the surface.
        let settled = self.limits_3d(r).surface.or(self.view3d.active_surface);
        let surfaces = match settled {
            None => self.surfaces_there(&s.doc, p),
            Some(_) => vec![*p],
        };
        if !matches!(r.command, Command::Devices | Command::InsertMacro) {
            return surfaces;
        }
        let aids = surfaces.iter().flat_map(|q| self.aids_there(&s.doc, q));
        aids.chain(surfaces.iter().copied()).collect()
    }

    /// The mounting points, base points and grids that can take a device put down at `p`.
    fn aids_there(&self, doc: &Document, p: &Pick) -> Vec<Pick> {
        let (Some(item), Some((surface, _))) = (p.item, p.surface) else {
            return Vec::new();
        };
        let decided = self.tools3d.snap_on.is_some_and(|(s, _)| s == surface);
        lg::of_item(doc, item)
            .into_iter()
            .filter_map(|o| match lg::kind(o)? {
                Kind::MountingPoint | Kind::BasePoint => {
                    let there = (lg::world(doc, o).translation - p.at).length() < 0.01;
                    there.then_some(Pick {
                        aid: Some(o.id),
                        ..*p
                    })
                }
                Kind::MountingGrid if o.parent == Some(surface) && !decided => {
                    // Within the grid or half a step beside it.
                    let (dx, dy) = lg::grid_step(o);
                    on_grid(doc, o, p, dx.hypot(dy) / 2.0)
                }
                _ => None,
            })
            .collect()
    }

    /// `p` on each mounting surface that lies where it was picked, the one picked first.
    pub(crate) fn surfaces_there(&self, doc: &Document, p: &Pick) -> Vec<Pick> {
        let Some((picked, _)) = p.surface else {
            return vec![*p];
        };
        let others = self
            .view3d
            .picker
            .bodies
            .iter()
            .filter_map(|b| ar::surface_at(doc, b.id, p.at, p.normal))
            .filter(|o| o.id != picked)
            .map(|o| {
                let at = lg::world(doc, o).inverse().apply(p.at);
                Pick {
                    item: o.parent,
                    surface: Some((o.id, (at.x, at.y))),
                    ..*p
                }
            });
        std::iter::once(*p).chain(others).collect()
    }

    /// The list of what lies at the spot clicked (P3D-018): the arrow keys or a
    /// click choose one, whose placement the view previews; Enter or a double click takes it.
    pub(crate) fn coinciding_list_3d(&mut self, ctx: &egui::Context) {
        if self.tools3d.running.is_none() {
            self.tools3d.coinciding = None;
        }
        let Some(mut list) = self.tools3d.coinciding.take() else {
            return;
        };
        let key = |k| ctx.input_mut(|x| x.consume_key(egui::Modifiers::NONE, k));
        if key(egui::Key::ArrowDown) {
            list.chosen = (list.chosen + 1) % list.picks.len();
        }
        if key(egui::Key::ArrowUp) {
            list.chosen = (list.chosen + list.picks.len() - 1) % list.picks.len();
        }
        let mut take = key(egui::Key::Enter);
        egui::Area::new(egui::Id::unique("view3d_coinciding"))
            .fixed_pos(list.at)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.strong(self.i18n.tr("Several elements lie here"));
                    for (k, p) in list.picks.iter().enumerate() {
                        let name = self.surface_name_3d(p);
                        let entry = ui.selectable_label(k == list.chosen, name);
                        if entry.clicked() {
                            list.chosen = k;
                        }
                        take |= entry.double_clicked();
                    }
                });
            });
        if take {
            let p = list.picks[list.chosen];
            if let (Some((surface, _)), Some(s)) = (p.surface, self.session())
                && let grids = lg::grids_on(&s.doc, surface)
                && !grids.is_empty()
                && p.aid.is_none_or(|id| grids.contains(&id))
            {
                // P3D-030: kept until the command ends.
                self.tools3d.snap_on = Some((surface, p.aid));
            }
            self.tool3d_pick(p);
        } else {
            self.tools3d.coinciding = Some(list);
        }
    }

    /// The mounting aid that takes `p`, else the item and the mounting surface it lies on.
    fn surface_name_3d(&self, p: &Pick) -> String {
        let aid = p.aid.and_then(|id| self.session()?.doc.get(id));
        if let Some(o) = aid
            && let Some(kind) = lg::kind(o)
        {
            let label = match kind {
                Kind::MountingGrid => "Snap to mounting grid",
                _ => kind.label(),
            };
            let name = o.text(lg::NAME_KEY);
            let sep = if name.is_empty() { "" } else { ": " };
            return format!("{}{sep}{name}", self.i18n.tr(label));
        }
        let item = p.item.map(|id| self.item_name_3d(id)).unwrap_or_default();
        let surface = p.surface.and_then(|(id, _)| self.session()?.doc.get(id));
        let name = surface.map_or("", |o| o.text(lg::NAME_KEY));
        format!("{item} / {}", self.i18n.tr(name))
    }

    /// The snap grid's increment while it is on (GED-018).
    pub(crate) fn grid_3d(&self) -> Option<f64> {
        use seized_core::view3d_settings as vs;
        let step = self.settings.dec(vs::GRID_SIZE_SETTING);
        (self.settings.bool(vs::GRID_SNAP_SETTING) && step > 0.0).then_some(step)
    }

    /// What the mouse at `c` picks for a step that wants `want`.
    pub(crate) fn pick_3d(&self, want: Want, c: &Click, l: &Limits) -> Option<Pick> {
        let space = self.mouse_space()?;
        let doc = &self.session()?.doc;
        let ray = c.ray();
        let picker = &self.view3d.picker;
        let from_face = |h: &FaceHit<ObjectId>| Pick {
            item: Some(h.id),
            normal: h.normal,
            face: h.face,
            ..Pick::at(h.point)
        };
        let snap = || self.snap_3d(doc, space, &ray, l);
        match want {
            Want::Surface => self.surface_pick(doc, &ray, l, snap()),
            Want::Drop => {
                let snap = snap();
                if let Some(p) = self.surface_pick(doc, &ray, l, snap) {
                    return Some(p);
                }
                let (base, normal) = l.from?;
                let across = |p: Vec3| p - normal * (p - base).dot(normal);
                let at = match snap {
                    Some(s) => across(s.at),
                    None => ray
                        .on_plane(base, normal)
                        .unwrap_or_else(|| across(ray.on_plane(base, ray.dir).unwrap_or(base))),
                };
                Some(Pick {
                    normal,
                    snap: snap.map(|s| s.kind),
                    ..Pick::at(at)
                })
            }
            Want::Path => {
                let reach = self.view3d.reach();
                r3::manual_paths(doc, space)
                    .into_iter()
                    .map(|p| (ray.nearest_on(p.a, p.b), p))
                    .map(|(at, p)| (ray.beside(at), at, p))
                    .filter(|((_, beside), ..)| *beside <= reach)
                    .min_by(|(a, ..), (b, ..)| nearer(*a, *b))
                    .map(|(_, at, p)| Pick {
                        item: Some(p.source),
                        edge: Some((p.a, p.b)),
                        ..Pick::at(at)
                    })
            }
            Want::ConnectionPoint => match self.connection_point_3d(&ray) {
                Some((item, p)) => Some(Pick {
                    item: Some(*item),
                    normal: p.direction,
                    point: Some(p.id),
                    ..Pick::at(p.position)
                }),
                None => picker.face(&ray).as_ref().map(from_face),
            },
            Want::PathPoint | Want::Point => {
                if want == Want::PathPoint
                    && let Some(at) = self.path_snap_3d(doc, space, &ray)
                {
                    return Some(Pick {
                        snap: Some(SnapKind::Aid),
                        ..Pick::at(at)
                    });
                }
                let face = picker.face(&ray);
                if let Some(s) = snap() {
                    return Some(Pick {
                        item: s.id,
                        snap: Some(s.kind),
                        normal: face.as_ref().map_or(v3(0.0, 0.0, 1.0), |h| h.normal),
                        ..Pick::at(s.at)
                    });
                }
                Some(
                    face.as_ref()
                        .map_or_else(|| Pick::at(ground(&ray, 0.0)), from_face),
                )
            }
            Want::PointOrEdge => {
                let point = self.pick_3d(Want::Point, c, l);
                if point.is_some_and(|p| p.snap.is_some()) {
                    return point;
                }
                self.pick_3d(Want::Edge, c, l).or(point)
            }
            Want::Ground => {
                let snap = snap();
                // Moved things stay at the height they were picked up at: taken there, the
                // target lies under the mouse.
                let z = l.from.map_or(0.0, |(base, _)| base.z);
                let mut p =
                    Pick::at(snap.map_or_else(|| ground(&ray, z), |s| v3(s.at.x, s.at.y, z)));
                p.snap = snap.map(|s| s.kind);
                if let Some(step) = self.grid_3d().filter(|_| snap.is_none()) {
                    let on = |v: f64| (v / step).round() * step;
                    p.at = v3(on(p.at.x), on(p.at.y), z);
                }
                Some(p)
            }
            Want::Edge => {
                let reach = self.view3d.reach();
                // Lines put there to be picked come before the edges of items.
                let (item, at, (from, to)) = self
                    .axes_3d(doc, space)
                    .into_iter()
                    .map(|(a, b)| (ray.nearest_on(a, b), (a, b)))
                    .map(|(at, line)| (ray.beside(at), at, line))
                    .filter(|((_, beside), ..)| *beside <= reach)
                    .min_by(|(a, ..), (b, ..)| nearer(*a, *b))
                    .map(|(_, at, line)| (None, at, line))
                    .or_else(|| {
                        let e = picker.edge(&ray, reach)?;
                        Some((Some(e.id), e.point, (e.from, e.to)))
                    })?;
                let nearer_start = (at - from).length() < (at - to).length();
                Some(Pick {
                    item,
                    edge: Some(if nearer_start { (to, from) } else { (from, to) }),
                    ..Pick::at(at)
                })
            }
            Want::Face => picker.face(&ray).as_ref().map(from_face),
            Want::LengthItem => picker
                .faces(&ray)
                .iter()
                .find(|h| doc.get(h.id).is_some_and(m3::varies_in_length))
                .map(from_face),
            // `wiring_pick` and `copper_pick` pick these: they depend on the running command.
            Want::Wiring(_) | Want::Copper(_) => None,
        }
    }

    /// The Alt+click list of the items at a spot; picking one selects it.
    pub(crate) fn pick_list_3d(&mut self, ctx: &egui::Context) {
        let Some((list, at)) = self.tools3d.list.clone() else {
            return;
        };
        let i = self.i18n.clone();
        let mut chosen = None;
        let mut close = ctx.input(|inp| inp.key_pressed(egui::Key::Escape));
        egui::Area::new(egui::Id::unique("view3d_pick_list"))
            .fixed_pos(at)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    if list.is_empty() {
                        ui.label(i.tr("Nothing selectable here"));
                    }
                    for id in &list {
                        if ui.button(self.item_name_3d(*id)).clicked() {
                            chosen = Some(*id);
                        }
                    }
                    close |= ui.button(i.tr("Close")).clicked();
                });
            });
        if let Some(id) = chosen {
            self.select_3d(&[id], false);
        }
        if close || chosen.is_some() {
            self.tools3d.list = None;
        }
    }

    /// Item `id` as the layout space navigator names it.
    pub(crate) fn item_name_3d(&self, id: ObjectId) -> String {
        let shown = self
            .settings
            .text(seized_core::view3d_settings::REPRESENTATION_SETTING);
        let shown: Vec<&str> = shown.split(',').map(str::trim).collect();
        self.session()
            .and_then(|s| {
                let o = s.doc.get(id)?;
                if o.class == e3::AUX_CLASS {
                    return Some(self.i18n.tr("Auxiliary line").to_string());
                }
                if let Some(aid) = crate::routing_aids_ui::label(&self.i18n, &s.doc, o) {
                    return Some(aid);
                }
                Some(seized_core::devices3d::shown_label(
                    &s.doc,
                    o,
                    &shown,
                    &self.completion(),
                ))
            })
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| self.i18n.tr("(unnamed)").to_string())
    }
}
