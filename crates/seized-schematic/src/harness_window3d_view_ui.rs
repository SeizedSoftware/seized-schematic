//! Working with the mouse in a library part's 3D window (T14.25, ADR-0160, ADR-0235; spec
//! HLIB-040 to HLIB-046, HLIB-049, HLIB-051, HLIB-052): the shapes the pointer is read
//! against, highlighting and tooltips, selection frames, Zoom to area, the camera target, the
//! handles that move, rotate and scale, and what is drawn over the scene while a command
//! takes its points. Nothing here changes the scene: previews are marks over it.

use std::sync::{Arc, OnceLock};

use eframe::egui;
use seized_core::harness_pins as pn;
use seized_core::harness_visibility as vis;
use seized_core::harness_window3d as w3;
use seized_core::object::{Document, Object, ObjectId};
use seized_geom::design::{self, Aux};
use seized_geom::pick3d;
use seized_geom::primitives::{Placement, ray_mesh};
use seized_geom::view3d::{Camera, Mesh, Vec3, v3};

use crate::harness_window3d_tools_ui::{AXES, AlignMode, Picked, Tool, axis_color};
use crate::state::AppState;
use crate::viewport3d::{Click, Dragged, Mark3d};

/// A line segment.
type Segment = (Vec3, Vec3);

const PREVIEW: egui::Color32 = egui::Color32::from_rgb(20, 110, 220);
const HOVER: egui::Color32 = egui::Color32::from_rgb(230, 160, 0);
/// How far from the pointer a handle is still taken, pixels.
const GRAB: f64 = 9.0;
/// Rotation steps while Ctrl is held, degrees (HLIB-041).
const STEP: f64 = 15.0;
/// More preview lines than this are not drawn: the pointer would stop following the mouse.
const MAX_LINES: usize = 20_000;

/// One object as the pointer meets it.
#[derive(Debug)]
pub struct Shape {
    pub id: ObjectId,
    pub mesh: Mesh,
    edges: OnceLock<Vec<Segment>>,
    keys: OnceLock<Vec<Vec3>>,
}

impl Shape {
    /// What outlines the object: its sharp edges, or every edge of a round body.
    pub fn edges(&self) -> &[Segment] {
        self.edges.get_or_init(|| outline(&self.mesh))
    }

    pub fn key_points(&self) -> &[Vec3] {
        self.keys.get_or_init(|| design::key_points(&self.mesh))
    }
}

/// The open window's objects, kept until the library changes: reading the pointer against a
/// connector imported with 100 000 triangles must not tessellate it again each frame.
#[derive(Debug, Default)]
pub struct Shapes {
    of: Option<(ObjectId, u64)>,
    pub all: Vec<Shape>,
    pub keys: Vec<Vec3>,
}

impl Shapes {
    fn read(doc: &Document, part: ObjectId, held: &w3::Contents) -> Shapes {
        let all: Vec<Shape> = w3::meshes_held(doc, part, [1.0; 4], held)
            .into_iter()
            .map(|(id, mesh)| Shape {
                id,
                mesh,
                edges: OnceLock::new(),
                keys: OnceLock::new(),
            })
            .collect();
        let mut keys = w3::key_points(doc, part);
        // Imported bodies and inserted items have the vertices of what is drawn.
        for s in &all {
            if doc
                .get(s.id)
                .is_some_and(|o| w3::primitive(o).is_none() && w3::aux(o).is_none() && !is_pin(o))
            {
                keys.extend(design::key_points(&s.mesh));
            }
        }
        Shapes {
            of: Some((part, doc.revision())),
            all,
            keys,
        }
    }

    /// The selectable objects under the ray, nearest first.
    pub fn pick(&self, doc: &Document, part: ObjectId, c: &Click) -> Vec<ObjectId> {
        let mut hits: Vec<(f64, ObjectId)> = self
            .all
            .iter()
            // A special component's sphere is the part itself, never moved (HPRT-018).
            .filter(|s| s.id != part && doc.get(s.id).is_some_and(w3::selectable))
            .filter_map(|s| ray_mesh(c.origin, c.dir, &s.mesh).map(|t| (t, s.id)))
            .collect();
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        hits.into_iter().map(|h| h.1).collect()
    }

    /// The shapes of `ids`, those of a group being its members'.
    pub fn of<'a>(
        &'a self,
        doc: &'a Document,
        ids: &'a [ObjectId],
    ) -> impl Iterator<Item = &'a Shape> {
        self.all.iter().filter(move |s| {
            std::iter::successors(doc.get(s.id), |o| o.parent.and_then(|p| doc.get(p)))
                .any(|o| ids.contains(&o.id))
        })
    }

    fn bounds(&self, doc: &Document, ids: &[ObjectId]) -> Option<(Vec3, Vec3)> {
        self.of(doc, ids)
            .filter_map(|s| s.mesh.bounds())
            .reduce(|(a, b), (c, d)| {
                (
                    v3(a.x.min(c.x), a.y.min(c.y), a.z.min(c.z)),
                    v3(b.x.max(d.x), b.y.max(d.y), b.z.max(d.z)),
                )
            })
    }

    /// The object with a key point at `p`, for an annotation's connecting line (HLIB-051).
    pub fn at_key(&self, doc: &Document, p: Vec3) -> Option<ObjectId> {
        let near = |q: Vec3| (q - p).length() < 1e-6;
        self.all
            .iter()
            .find(|s| {
                let Some(o) = doc.get(s.id) else { return false };
                if is_pin(o) {
                    return near(w3::pin_position(o));
                }
                match w3::aux(o) {
                    Some(a) => {
                        let w = w3::world(doc, o);
                        a.key_points().into_iter().any(|k| near(w.apply(k)))
                    }
                    None => {
                        s.mesh.positions.iter().any(|q| near(*q))
                            || w3::item_points(doc, o).into_iter().any(near)
                    }
                }
            })
            .map(|s| s.id)
    }
}

fn is_pin(o: &Object) -> bool {
    o.class == pn::PIN_CLASS
}

fn outline(m: &Mesh) -> Vec<Segment> {
    let sharp = design::edges(m);
    if !sharp.is_empty() {
        return sharp;
    }
    m.triangles
        .iter()
        .flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])])
        .filter(|(a, b)| a < b)
        .map(|(a, b)| (m.positions[a as usize], m.positions[b as usize]))
        .collect()
}

/// What the handles do (HLIB-041).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handles {
    Move,
    Rotate,
    Scale,
}

/// A handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handle {
    /// Along an axis.
    Axis(usize),
    /// Freely in the plane square to an axis.
    Plane(usize),
    /// About an axis.
    Ring(usize),
    Scale,
    /// The pattern's rows and columns about Z (HLIB-046).
    Pattern,
}

/// What a drag of a handle does so far.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Drag {
    Motion(Placement),
    Pattern(f64),
}

/// The mouse's state in the window.
#[derive(Debug, Clone, Default)]
pub struct View {
    shapes: Arc<Shapes>,
    pub handles: Option<Handles>,
    /// The handle being dragged; `Some(None)`: the drag draws a selection frame.
    grabbed: Option<Option<Handle>>,
    /// The next drag is Zoom to area's frame (HLIB-042).
    pub zoom_area: bool,
    /// The selected control point of the one selected leading path (HLIB-052).
    pub point: Option<usize>,
    /// The object under the mouse in the tree.
    pub tree_hover: Option<ObjectId>,
    /// The object under the mouse in the view.
    pub hovered: Option<ObjectId>,
    /// The object last under the mouse and when, for its key points (HDOC-061).
    left: Option<(ObjectId, std::time::Instant)>,
}

/// A handle's shape: closed areas are taken inside too.
struct Grip {
    handle: Handle,
    points: Vec<Vec3>,
    area: bool,
    color: egui::Color32,
}

fn ring(at: Vec3, axis: usize, q: seized_geom::model3d::Quat, r: f64) -> Vec<Vec3> {
    let (u, v) = (
        q.rotate(AXES[(axis + 1) % 3]),
        q.rotate(AXES[(axis + 2) % 3]),
    );
    (0..=48)
        .map(|k| {
            let a = f64::from(k) * std::f64::consts::TAU / 48.0;
            at + u * (a.cos() * r) + v * (a.sin() * r)
        })
        .collect()
}

/// The handles of `mode` in `frame`, `size` mm large.
fn grips(mode: Handles, frame: &Placement, size: f64) -> Vec<Grip> {
    let axis = |k: usize| frame.q.rotate(AXES[k]);
    match mode {
        Handles::Move => (0..3)
            .flat_map(|k| {
                let (u, v) = (axis((k + 1) % 3) * size, axis((k + 2) % 3) * size);
                [
                    Grip {
                        handle: Handle::Axis(k),
                        points: vec![frame.t, frame.t + axis(k) * size],
                        area: false,
                        color: axis_color(k),
                    },
                    Grip {
                        handle: Handle::Plane(k),
                        points: [
                            (0.3, 0.3),
                            (0.55, 0.3),
                            (0.55, 0.55),
                            (0.3, 0.55),
                            (0.3, 0.3),
                        ]
                        .into_iter()
                        .map(|(a, b)| frame.t + u * a + v * b)
                        .collect(),
                        area: true,
                        color: axis_color(k),
                    },
                ]
            })
            .collect(),
        Handles::Rotate => (0..3)
            .map(|k| Grip {
                handle: Handle::Ring(k),
                points: ring(frame.t, k, frame.q, size),
                area: false,
                color: axis_color(k),
            })
            .collect(),
        Handles::Scale => vec![Grip {
            handle: Handle::Scale,
            points: vec![
                frame.t,
                frame.t + (axis(0) + axis(1) + axis(2)).normalized() * size,
            ],
            area: false,
            color: PREVIEW,
        }],
    }
}

/// How far screen point `p` lies from segment `a`-`b`.
fn beside(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx * dx + dy * dy;
    let t = if len < 1e-12 {
        0.0
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len).clamp(0.0, 1.0)
    };
    (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
}

fn inside(p: (f64, f64), ring: &[(f64, f64)]) -> bool {
    ring.windows(2).fold(false, |on, w| {
        let ((ax, ay), (bx, by)) = (w[0], w[1]);
        if (ay > p.1) != (by > p.1) && p.0 < (bx - ax) * (p.1 - ay) / (by - ay) + ax {
            !on
        } else {
            on
        }
    })
}

/// The handle under screen point `p`: an area it is in, else the nearest line.
fn grab(grips: &[Grip], camera: &Camera, p: (f64, f64)) -> Option<Handle> {
    let screen =
        |g: &Grip| -> Vec<(f64, f64)> { g.points.iter().map(|q| camera.to_screen(*q)).collect() };
    if let Some(g) = grips.iter().find(|g| g.area && inside(p, &screen(g))) {
        return Some(g.handle);
    }
    grips
        .iter()
        .filter(|g| !g.area)
        .filter_map(|g| {
            screen(g)
                .windows(2)
                .map(|w| beside(p, w[0], w[1]))
                .min_by(f64::total_cmp)
                .map(|d| (d, g.handle))
        })
        .filter(|(d, _)| *d <= GRAB)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|g| g.1)
}

/// The motion of dragging `handle` in `frame` from one ray to another; none where the ray
/// runs along the handle's plane.
fn motion(
    handle: Handle,
    frame: &Placement,
    camera: &Camera,
    from: &Click,
    to: &Click,
) -> Option<Placement> {
    let axis = |k: usize| frame.q.rotate(AXES[k]);
    let on_plane = |c: &Click, n: Vec3| design::ray_plane(c.origin, c.dir, frame.t, n);
    let shift = |d: Vec3| {
        Some(Placement {
            t: d,
            ..Placement::default()
        })
    };
    match handle {
        Handle::Axis(k) => {
            let on = |c: &Click| design::ray_line(c.origin, c.dir, frame.t, axis(k));
            shift(on(to) - on(from))
        }
        Handle::Plane(k) => shift(on_plane(to, axis(k))? - on_plane(from, axis(k))?),
        Handle::Ring(k) => {
            let n = axis(k);
            let (a, b) = (on_plane(from, n)?, on_plane(to, n)?);
            let mut deg = design::angle_about((frame.t, frame.t + n), a, b)?;
            if deg > 180.0 {
                deg -= 360.0;
            }
            if to.ctrl {
                deg = (deg / STEP).round() * STEP;
            }
            Some(w3::turn(frame.t, n, deg))
        }
        Handle::Scale => {
            let c = camera.to_screen(frame.t);
            let r = |k: &Click| {
                let (x, y) = camera.to_screen(k.origin);
                (x - c.0).hypot(y - c.1)
            };
            let f = (r(to) / r(from).max(1.0)).max(0.01);
            Some(Placement {
                t: frame.t - frame.t * f,
                scale: f,
                ..Placement::default()
            })
        }
        Handle::Pattern => None,
    }
}

fn lines(out: &mut Vec<Mark3d>, segments: impl Iterator<Item = Segment>, color: egui::Color32) {
    let room = MAX_LINES.saturating_sub(out.len());
    out.extend(segments.take(room).map(|(a, b)| Mark3d::Line {
        points: vec![a, b],
        color,
        width: 1.5,
    }));
}

fn moved(s: &Segment, m: &Placement) -> Segment {
    (m.apply(s.0), m.apply(s.1))
}

fn text(at: Vec3, text: String) -> Mark3d {
    Mark3d::Text { at, text }
}

/// `points` as a chain with the length of each link.
pub fn measured(out: &mut Vec<Mark3d>, points: &[Vec3]) {
    out.push(Mark3d::Line {
        points: points.to_vec(),
        color: PREVIEW,
        width: 2.0,
    });
    for w in points.windows(2) {
        let l = (w[1] - w[0]).length();
        out.push(text((w[0] + w[1]) * 0.5, format!("{l:.2}")));
    }
}

/// The outline of mesh `m` in the preview's colour.
pub fn preview(out: &mut Vec<Mark3d>, m: &Mesh) {
    lines(out, outline(m).into_iter(), PREVIEW);
}

/// The face, point or edge an alignment picks, highlighted (HLIB-044).
pub fn picked_marks(out: &mut Vec<Mark3d>, shape: Option<&Shape>, p: &Picked) {
    let color = HOVER;
    match p {
        Picked::Point(at) => out.push(Mark3d::Point {
            at: *at,
            color,
            filled: true,
        }),
        Picked::Edge(a, b) => out.push(Mark3d::Line {
            points: vec![*a, *b],
            color,
            width: 4.0,
        }),
        Picked::Face(f) => {
            let n = f.normal.normalized();
            let Some(m) = shape.map(|s| &s.mesh) else {
                return;
            };
            let fill = egui::Color32::from_rgba_unmultiplied(230, 160, 0, 110);
            out.extend(
                m.triangles
                    .iter()
                    .filter(|t| m.normal(**t).dot(n) > 1.0 - 1e-6)
                    .map(|t| t.map(|k| m.positions[k as usize]))
                    .filter(|t| (t[0] - f.point).dot(n).abs() < 1e-6)
                    .take(MAX_LINES)
                    .map(|t| Mark3d::Fill {
                        points: t.to_vec(),
                        color: fill,
                    }),
            );
        }
    }
}

impl AppState {
    /// The open window's shapes, read again only after a change of the library.
    pub fn window3d_shapes(&mut self) -> Option<Arc<Shapes>> {
        let w = self.harness_w3d.as_ref()?;
        let doc = self.library_doc().ok()?;
        if w.view.shapes.of != Some((w.part, doc.revision())) {
            let shapes = Arc::new(Shapes::read(doc, w.part, &w.contents));
            self.harness_w3d.as_mut()?.view.shapes = shapes;
        }
        Some(self.harness_w3d.as_ref()?.view.shapes.clone())
    }

    /// How near the ray a point or an edge is taken: some pixels, but never more than a small
    /// share of the part.
    pub fn window3d_reach(&self, shapes: &Shapes) -> f64 {
        let size = shapes
            .all
            .iter()
            .filter_map(|s| s.mesh.bounds())
            .fold(0.0f64, |a, (lo, hi)| a.max((hi - lo).length()));
        (size * 0.05).max(0.5).min(self.view3d.reach())
    }

    /// Fit, Zoom to (HLIB-042): the whole part, or the selection.
    pub fn zoom_window3d(&mut self, selection: bool) -> Result<(), String> {
        if !selection {
            self.view3d.fit_all();
            return Ok(());
        }
        let shapes = self.window3d_shapes().ok_or("Open a 3D window")?;
        let sel = self.window3d_selection();
        let (lo, hi) = shapes
            .bounds(self.library_doc()?, &sel)
            .ok_or("Select the objects to zoom to")?;
        self.view3d.zoom_to(lo, hi);
        Ok(())
    }

    pub fn window3d_selection(&self) -> Vec<ObjectId> {
        self.harness_w3d
            .as_ref()
            .map(|w| w.selection.clone())
            .unwrap_or_default()
    }

    /// The selected control point: its path, its place in it, and where it is.
    fn window3d_control_point(&self) -> Option<(ObjectId, usize, Vec3)> {
        let w = self.harness_w3d.as_ref()?;
        let [id] = w.selection[..] else { return None };
        let k = w.view.point?;
        self.control_points(id).get(k).map(|p| (id, k, *p))
    }

    /// The control points of leading path `id` in window coordinates.
    fn control_points(&self, id: ObjectId) -> Vec<Vec3> {
        let Some((doc, o)) = self
            .library_doc()
            .ok()
            .and_then(|d| d.get(id).map(|o| (d, o)))
        else {
            return Vec::new();
        };
        match w3::aux(o) {
            Some(Aux::LeadingPath { points, .. }) => {
                let w = w3::world(doc, o);
                points.into_iter().map(|p| w.apply(p)).collect()
            }
            _ => Vec::new(),
        }
    }

    /// Where the handles are: at the selected control point, else at the selection.
    fn handle_frame(&self) -> Option<Placement> {
        let w = self.harness_w3d.as_ref()?;
        if let Some((_, _, at)) = self.window3d_control_point() {
            return Some(Placement {
                t: at,
                ..Placement::default()
            });
        }
        w3::frame(self.library_doc().ok()?, &w.selection, w.local)
    }

    /// The handles shown now.
    fn window3d_grips(&self) -> Vec<Grip> {
        let Some(w) = self
            .harness_w3d
            .as_ref()
            .filter(|w| w.tools.tool == Tool::Select)
        else {
            return Vec::new();
        };
        let reach = self
            .settings
            .int(seized_core::harness_prefs::HANDLE_REACH_SETTING) as f64;
        let size = self.view3d.points(reach);
        let Some(frame) = self.handle_frame() else {
            return Vec::new();
        };
        if w.tools.pattern_open {
            return vec![Grip {
                handle: Handle::Pattern,
                points: ring(frame.t, 2, seized_geom::model3d::Quat::IDENTITY, size),
                area: false,
                color: axis_color(2),
            }];
        }
        // A control point has a place only.
        let mode = w
            .view
            .handles
            .filter(|m| w.view.point.is_none() || *m == Handles::Move);
        mode.map_or(Vec::new(), |m| grips(m, &frame, size))
    }

    /// What the running drag of a handle does.
    fn window3d_drag(&self, handle: Handle, d: &Dragged) -> Option<Drag> {
        let frame = self.handle_frame()?;
        if handle == Handle::Pattern {
            let n = v3(0.0, 0.0, 1.0);
            let on = |c: &Click| design::ray_plane(c.origin, c.dir, frame.t, n);
            let turned = design::angle_about((frame.t, frame.t + n), on(&d.from)?, on(&d.to)?)?;
            let deg = self.harness_w3d.as_ref()?.tools.pattern.rotation + turned;
            let deg = if d.to.ctrl {
                (deg / STEP).round() * STEP
            } else {
                (deg * 10.0).round() / 10.0
            };
            return Some(Drag::Pattern(seized_geom::view3d::wrap(deg)));
        }
        motion(handle, &frame, &self.view3d.camera, &d.from, &d.to).map(Drag::Motion)
    }

    /// Moves the selection, or the selected control point, by world motion `m`.
    pub fn move_window3d_by(&mut self, m: &Placement) -> Result<(), String> {
        let doc = self.library_doc()?;
        let cs = match self.window3d_control_point() {
            Some((id, k, _)) => {
                let o = doc.get(id).ok_or("No such object")?;
                vec![w3::move_control_point(doc, o, k, m.t)?]
            }
            None => w3::move_all(doc, &self.window3d_selection(), m),
        };
        if cs.is_empty() {
            return Err("Select window objects first".into());
        }
        self.window3d_commit("Move", cs)
    }

    /// Takes the drag over the view: Zoom to area, a handle, or a selection frame.
    fn window3d_dragged(&mut self, d: &Dragged) -> Result<(), String> {
        let grabbed = match self.harness_w3d.as_ref().and_then(|w| w.view.grabbed) {
            Some(g) => g,
            None => {
                let zoom = self.harness_w3d.as_ref().is_some_and(|w| w.view.zoom_area);
                let at = self.view3d.pixels(&d.from);
                let g = (!zoom)
                    .then(|| grab(&self.window3d_grips(), &self.view3d.camera, at))
                    .flatten();
                if let Some(w) = &mut self.harness_w3d {
                    w.view.grabbed = Some(g);
                }
                g
            }
        };
        if !d.done {
            return Ok(());
        }
        let done = grabbed.map(|h| self.window3d_drag(h, d));
        let Some(w) = &mut self.harness_w3d else {
            return Ok(());
        };
        w.view.grabbed = None;
        match done {
            Some(Some(Drag::Motion(m))) => self.move_window3d_by(&m),
            Some(Some(Drag::Pattern(deg))) => {
                w.tools.pattern.rotation = deg;
                Ok(())
            }
            Some(None) => Ok(()),
            None if w.view.zoom_area => {
                w.view.zoom_area = false;
                let (a, b) = (self.view3d.pixels(&d.from), self.view3d.pixels(&d.to));
                let (x, y) = self.view3d.size_px;
                self.view3d
                    .camera
                    .zoom_area(a, b, (f64::from(x), f64::from(y)));
                Ok(())
            }
            None => {
                self.select_window3d_frame(d);
                Ok(())
            }
        }
    }

    /// The selection frame (HLIB-041): drawn to the right it takes what lies inside, to the
    /// left what it touches too, as in layout spaces.
    pub fn select_window3d_frame(&mut self, d: &Dragged) {
        let Some(shapes) = self.window3d_shapes() else {
            return;
        };
        let (a, b) = (self.view3d.pixels(&d.from), self.view3d.pixels(&d.to));
        let camera = self.view3d.camera;
        let Ok(doc) = self.library_doc() else { return };
        let touching = b.0 < a.0;
        let found: Vec<ObjectId> = shapes
            .all
            .iter()
            .filter(|s| doc.get(s.id).is_some_and(w3::selectable))
            .filter(|s| {
                let m = &s.mesh;
                pick3d::in_frame(&m.positions, &camera, a, b)
                    || (touching && {
                        let triangles = m
                            .triangles
                            .iter()
                            .map(|t| t.map(|k| m.positions[k as usize]));
                        pick3d::frame_touches(triangles, &camera, a, b)
                    })
            })
            .map(|s| s.id)
            .collect();
        let Some(w) = &mut self.harness_w3d else {
            return;
        };
        w.view.point = None;
        if !d.to.ctrl {
            w.selection.clear();
        }
        let new: Vec<ObjectId> = found
            .into_iter()
            .filter(|id| !w.selection.contains(id))
            .collect();
        w.selection.extend(new);
    }

    /// A click with no command running (HLIB-041): a control point of the selected leading
    /// path, the camera's target with Shift, the list with Alt, else the selection.
    pub fn select_window3d_click(&mut self, c: &Click) {
        let (Some(shapes), Some(part)) = (self.window3d_shapes(), self.open_window3d_part()) else {
            return;
        };
        let reach = self.window3d_reach(&shapes);
        if let [id] = self.window3d_selection()[..] {
            let near = self
                .control_points(id)
                .into_iter()
                .map(|p| design::ray_point_distance(c.origin, c.dir, p))
                .enumerate()
                .filter(|(_, d)| *d <= reach)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((k, _)) = near {
                if let Some(w) = &mut self.harness_w3d {
                    w.view.point = Some(k);
                }
                return;
            }
        }
        let Ok(doc) = self.library_doc() else { return };
        let hits = shapes.pick(doc, part, c);
        let listed = c.alt.then(|| w3::with_members(doc, part, &hits));
        let sphere = hits
            .first()
            .and_then(|id| shapes.bounds(doc, &[*id]))
            .map(|(lo, hi)| (lo + hi) * 0.5);
        if c.shift {
            if let Some(centre) = sphere {
                self.view3d.camera.target = centre;
            }
            return;
        }
        let Some(w) = &mut self.harness_w3d else {
            return;
        };
        w.view.point = None;
        if c.alt {
            w.pick_list = listed;
            return;
        }
        match (hits.first(), c.ctrl) {
            (Some(id), true) => {
                if let Some(k) = w.selection.iter().position(|x| x == id) {
                    w.selection.remove(k);
                } else {
                    w.selection.push(*id);
                }
            }
            (Some(id), false) => w.selection = vec![*id],
            (None, false) => w.selection.clear(),
            (None, true) => {}
        }
    }

    /// Follows the mouse over the 3D view of the open window and draws what it does; called
    /// each frame after the view.
    pub fn window3d_mouse(&mut self, ctx: &egui::Context) {
        self.window3d_keys(ctx);
        if let Some(d) = self.view3d.dragged {
            let r = self.window3d_dragged(&d);
            self.window3d_report(r);
        }
        if self.view3d.secondary.take().is_some() {
            let r = self.end_window3d_points();
            self.window3d_report(r);
        }
        let hover = self.view3d.hover;
        let under = hover.and_then(|c| {
            let shapes = self.window3d_shapes()?;
            let (doc, part) = (self.library_doc().ok()?, self.open_window3d_part()?);
            let id = *shapes.pick(doc, part, &c).first()?;
            Some((id, shapes.bounds(doc, &[id])))
        });
        // While the wheel button turns the view there is no hover: it keeps turning about
        // the object the turn began over.
        if hover.is_some() {
            self.view3d.pivot = under.and_then(|u| u.1).map(|(lo, hi)| (lo + hi) * 0.5);
        }
        if let Some(w) = &mut self.harness_w3d {
            w.view.hovered = under.map(|u| u.0);
            if let Some(id) = w.view.hovered {
                w.view.left = Some((id, std::time::Instant::now()));
            }
        }
        let marks = self.window3d_marks(hover.as_ref());
        if self
            .harness_w3d
            .as_ref()
            .is_some_and(|w| w.view.left.is_some())
        {
            // The key points go again without a move of the mouse.
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
        if marks != self.view3d.overlay {
            self.view3d.overlay = marks;
            ctx.request_repaint();
        }
    }

    /// Esc ends the running command, then the handles; Delete takes the measurement or the
    /// selected objects away.
    fn window3d_keys(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() || !self.view3d.hovered {
            return;
        }
        let (esc, del) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::Escape),
                i.key_pressed(egui::Key::Delete),
            )
        });
        let Some(w) = &mut self.harness_w3d else {
            return;
        };
        if esc {
            if w.tools.tool != Tool::Select {
                w.tools.tool = Tool::Select;
            } else if w.view.point.is_some() {
                w.view.point = None;
            } else {
                w.view.handles = None;
            }
            w.view.zoom_area = false;
        }
        if del {
            if matches!(w.tools.tool, Tool::Measure { .. }) {
                w.tools.tool = Tool::Select;
            } else {
                let r = self.delete_window3d_selection();
                self.window3d_report(r);
            }
        }
    }

    /// Deletes the selected objects, a group with what it holds.
    pub fn delete_window3d_selection(&mut self) -> Result<(), String> {
        let sel = self.window3d_selection();
        let doc = self.library_doc()?;
        let mut gone = std::collections::BTreeSet::new();
        let cs: Vec<_> = sel
            .iter()
            .flat_map(|id| seized_core::command::remove_subtree(doc, *id))
            // A member selected with its group goes once.
            .filter(|c| match c {
                seized_core::command::Change::Remove(id) => gone.insert(*id),
                _ => true,
            })
            .collect();
        if cs.is_empty() {
            return Err("Select window objects first".into());
        }
        self.window3d_commit("Delete", cs)?;
        if let Some(w) = &mut self.harness_w3d {
            w.selection.clear();
            w.view.point = None;
        }
        Ok(())
    }

    /// What the object under the mouse is (HLIB-041), while highlighting is on.
    fn window3d_tooltip(&self) -> Option<String> {
        let w = self.harness_w3d.as_ref()?;
        if w.tools.tool != Tool::Select || w.view.grabbed.is_some() {
            return None;
        }
        if !self.settings.bool(vis::HOVER_SETTING) {
            return None;
        }
        let doc = self.library_doc().ok()?;
        let o = doc.get(w.view.hovered?).filter(|o| w3::highlightable(o))?;
        let i = &self.i18n;
        Some(describe(i, doc, w.part, o))
    }

    /// The objects outlined: under the mouse in the view, and in the tree.
    fn highlighted(&self) -> Vec<ObjectId> {
        let Some(w) = self.harness_w3d.as_ref() else {
            return Vec::new();
        };
        let view = w
            .view
            .hovered
            .filter(|_| w.tools.tool == Tool::Select && self.settings.bool(vis::HOVER_SETTING));
        let tree = w
            .view
            .tree_hover
            .filter(|_| self.settings.bool(vis::TREE_SETTING));
        let Ok(doc) = self.library_doc() else {
            return Vec::new();
        };
        [view, tree]
            .into_iter()
            .flatten()
            .filter(|id| doc.get(*id).is_some_and(w3::highlightable))
            .collect()
    }

    /// Everything drawn over the scene now.
    fn window3d_marks(&mut self, hover: Option<&Click>) -> Vec<Mark3d> {
        let mut out = Vec::new();
        let Some(shapes) = self.window3d_shapes() else {
            return out;
        };
        self.annotation_marks(&mut out);
        let hot = self.highlighted();
        if let Ok(doc) = self.library_doc() {
            let edges = shapes.of(doc, &hot).flat_map(|s| s.edges().iter().copied());
            lines(&mut out, edges, HOVER);
        }
        // HDOC-061: the key points of the object the mouse is or was on, for a while.
        let stays = self
            .settings
            .dec(seized_core::harness_prefs::KEY_POINT_TIME_SETTING);
        if stays > 0.0
            && let Some((id, at)) = self.harness_w3d.as_ref().and_then(|w| w.view.left)
            && at.elapsed().as_secs_f64() < stays
            && let Ok(doc) = self.library_doc()
        {
            let ids = [id];
            let keys = shapes.of(doc, &ids).flat_map(|s| s.key_points().iter());
            out.extend(keys.take(MAX_LINES).map(|at| Mark3d::Point {
                at: *at,
                color: HOVER,
                filled: true,
            }));
        }
        self.pattern_marks(&mut out, &shapes);
        if let Some(c) = hover {
            self.tool_marks(&mut out, &shapes, c);
        }
        self.window3d_points_marks(&mut out);
        if let [id] = self.window3d_selection()[..] {
            let chosen = self.harness_w3d.as_ref().and_then(|w| w.view.point);
            out.extend(
                self.control_points(id)
                    .into_iter()
                    .enumerate()
                    .map(|(k, at)| Mark3d::Point {
                        at,
                        color: PREVIEW,
                        filled: chosen == Some(k),
                    }),
            );
        }
        self.drag_marks(&mut out, &shapes);
        if let (Some(c), Some(t)) = (hover, self.window3d_tooltip()) {
            out.push(text(c.origin, t));
        }
        out
    }

    /// The annotations' texts, each with the line to what it is anchored to (HLIB-051).
    fn annotation_marks(&self, out: &mut Vec<Mark3d>) {
        let (Some(w), Ok(doc)) = (self.harness_w3d.as_ref(), self.library_doc()) else {
            return;
        };
        for o in w3::objects(doc, w.part)
            .into_iter()
            .filter(|o| w3::visible(o))
        {
            let Some(Aux::Annotation { text, font }) = w3::aux(o) else {
                continue;
            };
            let [r, g, b, _] = crate::viewport3d::parse_color(&font.color);
            let color = egui::Rgba::from_rgb(r, g, b);
            let color = egui::Color32::from_rgb(
                (color.r() * 255.0) as u8,
                (color.g() * 255.0) as u8,
                (color.b() * 255.0) as u8,
            );
            let at = w3::world(doc, o).t;
            if let Some(to) = w3::anchor(doc, o) {
                out.push(Mark3d::Line {
                    points: vec![at, to],
                    color,
                    width: 1.0,
                });
            }
            out.push(Mark3d::Note {
                at,
                text,
                font,
                color,
            });
        }
    }

    /// The pattern's copies before OK is pressed (HLIB-046).
    fn pattern_marks(&self, out: &mut Vec<Mark3d>, shapes: &Shapes) {
        let (Some(w), Ok(doc)) = (self.harness_w3d.as_ref(), self.library_doc()) else {
            return;
        };
        if !w.tools.pattern_open || w.tools.tool != Tool::Select {
            return;
        }
        let mut pattern = w.tools.pattern.clone();
        if let (Some(Some(Handle::Pattern)), Some(d)) = (w.view.grabbed, &self.view3d.dragged)
            && let Some(Drag::Pattern(deg)) = self.window3d_drag(Handle::Pattern, d)
        {
            pattern.rotation = deg;
        }
        let Ok(cells) = pattern.cells() else { return };
        for cell in cells.into_iter().skip(1) {
            let m = Placement {
                t: cell,
                ..Placement::default()
            };
            for s in shapes.of(doc, &w.selection) {
                if out.len() >= MAX_LINES {
                    return;
                }
                lines(out, s.edges().iter().map(|e| moved(e, &m)), PREVIEW);
            }
        }
    }

    /// The handles, what a drag of one does so far, and the frame being drawn.
    fn drag_marks(&self, out: &mut Vec<Mark3d>, shapes: &Shapes) {
        let (Some(w), Ok(doc)) = (self.harness_w3d.as_ref(), self.library_doc()) else {
            return;
        };
        let hot = self
            .view3d
            .hover
            .map(|c| self.view3d.pixels(&c))
            .and_then(|p| grab(&self.window3d_grips(), &self.view3d.camera, p));
        let active = w.view.grabbed.flatten().or(hot);
        for g in self.window3d_grips() {
            let on = active == Some(g.handle);
            let color = if on { HOVER } else { g.color };
            if g.area {
                out.push(Mark3d::Fill {
                    points: g.points[..4].to_vec(),
                    color: color.gamma_multiply(0.4),
                });
            }
            if let (false, Some(at)) = (g.area, g.points.last())
                && !matches!(g.handle, Handle::Ring(_) | Handle::Pattern)
            {
                out.push(Mark3d::Point {
                    at: *at,
                    color,
                    filled: true,
                });
            }
            out.push(Mark3d::Line {
                points: g.points,
                color,
                width: if on { 4.0 } else { 2.5 },
            });
        }
        let Some(d) = self.view3d.dragged.filter(|d| !d.done) else {
            return;
        };
        match w.view.grabbed {
            Some(Some(h)) => {
                let Some(Drag::Motion(m)) = self.window3d_drag(h, &d) else {
                    return;
                };
                let Some(frame) = self.handle_frame() else {
                    return;
                };
                if self.window3d_control_point().is_some() {
                    measured(out, &[frame.t, frame.t + m.t]);
                    return;
                }
                let edges = shapes
                    .of(doc, &w.selection)
                    .flat_map(|s| s.edges().iter().map(|e| moved(e, &m)));
                lines(out, edges, PREVIEW);
                let label = match h {
                    Handle::Axis(_) | Handle::Plane(_) => format!("{:.2} mm", m.t.length()),
                    Handle::Ring(k) => format!("{:.1}°", turned(&m, frame.q.rotate(AXES[k]))),
                    Handle::Scale => format!("× {:.3}", m.scale),
                    Handle::Pattern => return,
                };
                out.push(text(m.apply(frame.t), label));
            }
            Some(None) => {
                let (a, b) = (d.from, d.to);
                // The frame's other corners, on the screen's plane through the drag.
                let (right, up, _) = self.view3d.camera.basis();
                let v = b.origin - a.origin;
                let (x, y) = (right * v.dot(right), up * v.dot(up));
                let color = if v.dot(right) < 0.0 && !w.view.zoom_area {
                    egui::Color32::from_rgb(40, 150, 60)
                } else {
                    PREVIEW
                };
                let o = a.origin;
                out.push(Mark3d::Line {
                    points: vec![o, o + x, o + x + y, o + y, o],
                    color,
                    width: 1.5,
                });
            }
            None => {}
        }
    }
}

/// The degrees motion `m` turns about `axis`.
fn turned(m: &Placement, axis: Vec3) -> f64 {
    let side = v3(m.q.x, m.q.y, m.q.z).dot(axis);
    seized_geom::view3d::wrap(2.0 * side.atan2(m.q.w).to_degrees())
}

/// An object in words: its name, what it is, and what is worth knowing of it.
fn describe(i: &crate::i18n::I18n, doc: &Document, part: ObjectId, o: &Object) -> String {
    if is_pin(o) {
        let t = doc
            .get(part)
            .and_then(seized_core::harness_library::item_type)
            .unwrap_or(seized_core::harness_library::ItemType::Connector);
        let name = format!("{} {}", i.tr("Pin"), pn::full_name(t, o));
        let held = doc.children(o.id).filter(|c| is_pin(c)).count();
        return if pn::kind(o).is_container() {
            format!("{name}\n{}: {held}", i.tr("Number of pins"))
        } else {
            name
        };
    }
    let mut out = o.text(w3::NAME_KEY).to_string();
    match (w3::primitive(o), w3::aux(o)) {
        (Some(p), _) => {
            for (k, v) in p.params() {
                out += &format!("\n{}: {v:.2}", i.tr(k));
            }
        }
        (_, Some(Aux::LeadingPath { points, .. })) => {
            let l = seized_geom::leading::length(&points);
            out += &format!("\n{}: {l:.1}", i.tr("Length"));
        }
        _ => {}
    }
    out
}

/// What an alignment picks under the mouse: the object and its face, point or edge.
pub fn align_pick(
    shapes: &Shapes,
    doc: &Document,
    part: ObjectId,
    mode: AlignMode,
    c: &Click,
    reach: f64,
) -> Result<(ObjectId, Picked), String> {
    // An edge or a corner is still taken a little beside the object.
    let near = |s: &&Shape| doc.get(s.id).is_some_and(w3::selectable) && s.id != part;
    match mode {
        AlignMode::Surfaces => {
            let id = *shapes.pick(doc, part, c).first().ok_or("Click an object")?;
            let s = shapes.all.iter().find(|s| s.id == id);
            s.and_then(|s| design::surface(c.origin, c.dir, std::slice::from_ref(&s.mesh)))
                .map(|(_, f)| (id, Picked::Face(f)))
                .ok_or_else(|| "Click a surface".into())
        }
        AlignMode::Points => {
            let first = shapes.pick(doc, part, c).first().copied();
            shapes
                .all
                .iter()
                .filter(near)
                .filter(|s| first.is_none_or(|f| f == s.id))
                .filter_map(|s| {
                    let keys = match doc.get(s.id) {
                        Some(o) if is_pin(o) => vec![w3::pin_position(o)],
                        Some(o) => match w3::aux(o) {
                            Some(a) => {
                                let w = w3::world(doc, o);
                                a.key_points().into_iter().map(|k| w.apply(k)).collect()
                            }
                            None => {
                                let mut keys = design::key_points(&s.mesh);
                                keys.extend(w3::item_points(doc, o));
                                keys
                            }
                        },
                        None => Vec::new(),
                    };
                    keys.into_iter()
                        .map(|k| (design::ray_point_distance(c.origin, c.dir, k), k))
                        .filter(|(d, _)| *d <= reach)
                        .min_by(|a, b| a.0.total_cmp(&b.0))
                        .map(|(d, k)| (d, s.id, k))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, id, k)| (id, Picked::Point(k)))
                .ok_or_else(|| "Click a key point".into())
        }
        AlignMode::Edges => {
            let first = shapes.pick(doc, part, c).first().copied();
            shapes
                .all
                .iter()
                .filter(near)
                .filter(|s| first.is_none_or(|f| f == s.id))
                .find_map(|s| {
                    design::nearest_edge(c.origin, c.dir, s.edges(), reach)
                        .map(|(a, b)| (s.id, Picked::Edge(a, b)))
                })
                .ok_or_else(|| "Click an edge".into())
        }
    }
}
