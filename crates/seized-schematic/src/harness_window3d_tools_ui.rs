//! Building in a library part's 3D window (T10.20, ADR-0160; spec HLIB-042, HLIB-043,
//! HLIB-044, HLIB-046, HLIB-048, HLIB-049, HLIB-051): the commands that take points (solids,
//! extrusions, revolved extrusions, auxiliary objects, pins, measuring) by click or typed in
//! the command bar, under the design aids; surface, point and edge alignment; patterns.
//! Space repeats the last finished command.

use eframe::egui;
use seized_core::harness_part_logic as lg;
use seized_core::harness_pins as pn;
use seized_core::harness_prefs::{self as prefs, PinLook};
use seized_core::harness_window3d as w3;
use seized_core::object::ObjectId;
use seized_geom::design::{self, Aux, Constraint, Face, Kind, Pattern};
use seized_geom::primitives::{Placement, chain};
use seized_geom::view3d::{Vec3, v3};

use crate::harness_library_ui::Ask;
use crate::harness_window3d_ui::{RenderMode, Window3d};
use crate::harness_window3d_view_ui as view;
use crate::state::AppState;
use crate::viewport3d::{Click, Mark3d};
use crate::widgets::text_field;

/// The design aids (HLIB-043).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Aid {
    /// Anywhere on the ground plane.
    #[default]
    Free,
    /// Snap to key points (on the picked plane, if one is picked: the aids chain).
    KeyPoint,
    /// The first click picks a flat surface; later points lie in its plane.
    Surface,
    /// Points lie in the chosen auxiliary plane.
    Plane,
    /// Along the locked axis through the last point.
    LockAxis,
    /// In the locked plane (normal along the chosen axis) through the last point.
    LockPlane,
}

impl Aid {
    const ALL: [(Aid, &'static str); 6] = [
        (Aid::Free, "Free"),
        (Aid::KeyPoint, "Key points"),
        (Aid::Surface, "Surface"),
        (Aid::Plane, "Plane"),
        (Aid::LockAxis, "Lock axis"),
        (Aid::LockPlane, "Lock plane"),
    ];
}

/// The alignments (HLIB-044).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlignMode {
    Surfaces,
    Points,
    Edges,
}

/// What an alignment click picked on an object.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Picked {
    Face(Face),
    Point(Vec3),
    Edge(Vec3, Vec3),
}

/// The command taking points.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Tool {
    #[default]
    Select,
    Solid {
        kind: Kind,
        pts: Vec<Vec3>,
    },
    /// The base until it is closed, then the height point.
    Extrude {
        base: Vec<Vec3>,
        closed: bool,
    },
    /// The base until it is closed, then the axis's two points, then the typed angle.
    Revolve {
        base: Vec<Vec3>,
        closed: bool,
        axis: Vec<Vec3>,
    },
    Aux {
        template: Aux,
        pts: Vec<Vec3>,
    },
    Pin,
    Align {
        mode: AlignMode,
        src: Option<(ObjectId, Picked)>,
    },
    /// A chain of links; `ended` by the right button or, measuring one distance, by its
    /// second point: the next point starts anew (HLIB-045).
    Measure {
        pts: Vec<Vec3>,
        ended: bool,
    },
    /// A leading path's points until Finish (HLIB-052).
    Path {
        pts: Vec<Vec3>,
    },
    /// A click on a leading path adds a control point there.
    ControlPoint,
    /// A click places the library item named in the command bar (HLIB-053).
    Insert {
        kind: seized_core::harness_part_logic::InsertKind,
    },
}

impl Tool {
    pub fn measure() -> Tool {
        Tool::Measure {
            pts: Vec::new(),
            ended: false,
        }
    }

    /// The points taken so far, the last one first used by the locks.
    fn points(&self) -> &[Vec3] {
        match self {
            Tool::Solid { pts, .. }
            | Tool::Aux { pts, .. }
            | Tool::Measure { pts, .. }
            | Tool::Path { pts } => pts,
            Tool::Extrude { base, .. } => base,
            Tool::Revolve { base, axis, .. } => {
                if axis.is_empty() {
                    base
                } else {
                    axis
                }
            }
            Tool::Select
            | Tool::Pin
            | Tool::Align { .. }
            | Tool::ControlPoint
            | Tool::Insert { .. } => &[],
        }
    }

    /// The command started afresh, for Space (HLIB-048: repeat).
    fn fresh(&self) -> Tool {
        match self {
            Tool::Solid { kind, .. } => Tool::Solid {
                kind: *kind,
                pts: Vec::new(),
            },
            Tool::Extrude { .. } => Tool::Extrude {
                base: Vec::new(),
                closed: false,
            },
            Tool::Revolve { .. } => Tool::Revolve {
                base: Vec::new(),
                closed: false,
                axis: Vec::new(),
            },
            Tool::Aux { template, .. } => Tool::Aux {
                template: template.clone(),
                pts: Vec::new(),
            },
            Tool::Align { mode, .. } => Tool::Align {
                mode: *mode,
                src: None,
            },
            Tool::Measure { .. } => Tool::measure(),
            Tool::Path { .. } => Tool::Path { pts: Vec::new() },
            t => t.clone(),
        }
    }
}

/// The window's command state.
#[derive(Debug, Clone, PartialEq)]
pub struct Tools {
    pub tool: Tool,
    pub last: Option<Tool>,
    pub aid: Aid,
    pub lock_axis: usize,
    /// The picked surface or plane the aids hold points to.
    pub constraint: Option<Constraint>,
    /// Typed: a point (command bar), the revolution's angle, the alignment's offset.
    pub typed: [String; 3],
    /// The Distance input mode (HLIB-043, HLIB-051): points lie `distance` from the last one,
    /// the mouse gives the direction.
    pub by_distance: bool,
    pub distance: f64,
    /// The revolution's axis is an existing edge (HLIB-049).
    pub axis_edge: bool,
    /// One distance is measured, not a chain (HLIB-045).
    pub linear: bool,
    /// Annotations point at a key point (HLIB-051), and their font.
    pub anchored: bool,
    pub font: design::Font,
    /// The pattern's settings are open: its copies are previewed (HLIB-046).
    pub pattern_open: bool,
    pub angle: String,
    pub offset: String,
    pub pin_radius: f64,
    /// A new ribbon grouped pin's width, height and length, and its inline flag (HLIB-050).
    pub ribbon: [f64; 3],
    pub inline: bool,
    pub grid: [f64; 2],
    pub rays: usize,
    pub circle: f64,
    pub note: String,
    pub pattern: Pattern,
    /// A new leading path's diameter, minimum bending radius and bundle diameter limits
    /// (HLIB-052: kept as the defaults for the next path).
    pub path: [f64; 4],
    /// The library item to insert: number and variant (HLIB-053).
    pub insert: (String, String),
}

impl Tools {
    /// The tools as the settings start them (HLIB-067).
    pub fn new(s: &seized_core::settings::Settings) -> Tools {
        let positive = |path: &str, default: f64| {
            let v = s.dec(path);
            if v > 0.0 { v } else { default }
        };
        let ribbon = positive(prefs::RIBBON_PIN_SIZE_SETTING, 1.0);
        Tools {
            pin_radius: positive(prefs::PIN_SIZE_SETTING, 1.0) / 2.0,
            ribbon: [ribbon; 3],
            grid: [
                positive(prefs::GRID_WIDTH_SETTING, 5.0),
                positive(prefs::GRID_HEIGHT_SETTING, 5.0),
            ],
            rays: s.int(seized_core::harness_workdesk::RAYS_SETTING).max(4) as usize,
            circle: positive(prefs::CIRCLES_SETTING, 10.0),
            font: design::Font {
                size: s.int(prefs::ANNOTATION_SIZE_SETTING) as f64,
                color: s.text(prefs::ANNOTATION_COLOR_SETTING),
                ..design::Font::default()
            },
            ..Tools::default()
        }
    }
}

impl Default for Tools {
    fn default() -> Self {
        Tools {
            tool: Tool::Select,
            last: None,
            aid: Aid::Free,
            lock_axis: 0,
            constraint: None,
            typed: ["0".into(), "0".into(), "0".into()],
            by_distance: false,
            distance: 10.0,
            axis_edge: false,
            linear: false,
            anchored: false,
            font: design::Font::default(),
            pattern_open: false,
            angle: "360".into(),
            offset: "0".into(),
            pin_radius: 0.5,
            ribbon: [10.0, 1.0, 2.0],
            inline: false,
            grid: [5.0, 5.0],
            rays: 8,
            circle: 10.0,
            note: String::new(),
            pattern: Pattern::default(),
            path: [2.0, 10.0, 10.0, 0.0],
            insert: (String::new(), String::new()),
        }
    }
}

pub const AXES: [Vec3; 3] = [
    Vec3 {
        x: 1.0,
        y: 0.0,
        z: 0.0,
    },
    Vec3 {
        x: 0.0,
        y: 1.0,
        z: 0.0,
    },
    Vec3 {
        x: 0.0,
        y: 0.0,
        z: 1.0,
    },
];

/// The colour of axis `k`: X red, Y green, Z blue.
pub fn axis_color(k: usize) -> egui::Color32 {
    [
        egui::Color32::from_rgb(215, 60, 50),
        egui::Color32::from_rgb(50, 160, 70),
        egui::Color32::from_rgb(50, 100, 220),
    ][k.min(2)]
}

/// Where a click would put a point.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Aim {
    at: Vec3,
    /// It is an existing key point.
    snapped: bool,
}

/// The end angle's half plane starts at the base point farthest from the axis.
fn revolution_start(base: &[Vec3], (a, b): (Vec3, Vec3)) -> Vec3 {
    let z = (b - a).normalized();
    let off = |p: &Vec3| {
        let v = *p - a;
        (v - z * v.dot(z)).length()
    };
    base.iter()
        .copied()
        .max_by(|p, q| off(p).total_cmp(&off(q)))
        .unwrap_or(a)
}

fn num(t: &str) -> Option<f64> {
    t.trim().replace(',', ".").parse().ok()
}

/// Half the side the reference planes are drawn with: a little more than the part.
fn reference_side(shapes: &view::Shapes) -> f64 {
    shapes
        .all
        .iter()
        .filter_map(|s| s.mesh.bounds())
        .fold(5.0f64, |a, (lo, hi)| a.max(lo.length()).max(hi.length()))
        * 1.1
}

/// The corners of reference plane `k` (XY, XZ, YZ), `side` from the origin.
fn reference_square(k: usize, side: f64) -> Vec<Vec3> {
    let (u, v) = [(0, 1), (0, 2), (1, 2)][k.min(2)];
    let (u, v) = (AXES[u] * side, AXES[v] * side);
    vec![-u - v, u - v, u + v, v - u]
}

/// The reference plane under the pointer, the nearest first.
fn reference_under(shapes: &view::Shapes, c: &Click) -> Option<usize> {
    let side = reference_side(shapes) + 1e-9;
    design::REFERENCE_PLANES
        .iter()
        .enumerate()
        .filter_map(|(k, (_, plane))| {
            let p = plane.hit(c.origin, c.dir)?;
            let within = p.x.abs() <= side && p.y.abs() <= side && p.z.abs() <= side;
            within.then(|| ((p - c.origin).dot(c.dir), k))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|p| p.1)
}

/// Reference plane `k` as the target of an alignment, facing the viewer.
fn reference_face(k: usize, c: &Click) -> Face {
    let n = design::REFERENCE_PLANES[k.min(2)].1.normal();
    Face {
        point: v3(0.0, 0.0, 0.0),
        normal: if n.dot(c.dir) > 0.0 { -n } else { n },
    }
}

impl AppState {
    fn tools(&mut self) -> Option<&mut Tools> {
        self.harness_w3d.as_mut().map(|w| &mut w.tools)
    }

    /// Takes a 3D view click for the running command; false when none runs.
    pub fn take_window3d_tool_click(&mut self, c: &Click) -> bool {
        let Some(w) = &self.harness_w3d else {
            return false;
        };
        let part = w.part;
        let r = match &w.tools.tool {
            Tool::Select => return false,
            Tool::Align { mode, src } => {
                let (mode, src) = (*mode, *src);
                self.align_click(part, mode, src, c)
            }
            Tool::ControlPoint => self.control_point_click(part, c),
            _ if self.picks_plane() => {
                self.pick_plane(c);
                Ok(())
            }
            _ if self.picks_axis_edge() => self.axis_edge_click(c),
            _ => match self.window3d_aim(c) {
                Some(aim) => self.window3d_point(aim.at),
                None if self.picks_anchor() => Err("Click a key point".into()),
                None => Ok(()),
            },
        };
        self.window3d_report(r);
        true
    }

    /// Whether the next click picks the plane the Surface or Plane aid holds points to.
    fn picks_plane(&self) -> bool {
        self.harness_w3d.as_ref().is_some_and(|w| {
            matches!(w.tools.aid, Aid::Surface | Aid::Plane) && w.tools.constraint.is_none()
        })
    }

    /// Whether the next click picks an edge as the revolution's axis (HLIB-049).
    fn picks_axis_edge(&self) -> bool {
        self.harness_w3d.as_ref().is_some_and(|w| {
            w.tools.axis_edge
                && matches!(&w.tools.tool, Tool::Revolve { closed: true, axis, .. } if axis.is_empty())
        })
    }

    /// Whether the next click picks what a new annotation points at (HLIB-051).
    fn picks_anchor(&self) -> bool {
        self.harness_w3d.as_ref().is_some_and(|w| {
            w.tools.anchored
                && matches!(&w.tools.tool, Tool::Aux { template: Aux::Annotation { .. }, pts } if pts.is_empty())
        })
    }

    /// The plane under the pointer for the Surface or the Plane aid.
    fn plane_under(&mut self, c: &Click) -> Option<Constraint> {
        let shapes = self.window3d_shapes()?;
        let w = self.harness_w3d.as_ref()?;
        if w.tools.aid == Aid::Surface {
            let meshes: Vec<_> = shapes.all.iter().map(|s| s.mesh.clone()).collect();
            return design::surface(c.origin, c.dir, &meshes).map(|(_, f)| Constraint::Plane {
                origin: f.point,
                normal: f.normal,
            });
        }
        let doc = self.library_doc().ok()?;
        let planes = w3::planes(doc, w.part);
        shapes
            .all
            .iter()
            .filter_map(|s| {
                let plane = planes.iter().find(|p| p.0 == s.id)?.1;
                let t = seized_geom::primitives::ray_mesh(c.origin, c.dir, &s.mesh)?;
                Some((t, plane))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|p| p.1)
    }

    fn pick_plane(&mut self, c: &Click) {
        let picked = self.plane_under(c);
        if let Some(t) = self.tools() {
            t.constraint = picked;
        }
    }

    fn edge_under(&mut self, c: &Click) -> Option<(Vec3, Vec3)> {
        let shapes = self.window3d_shapes()?;
        let edges: Vec<_> = shapes.all.iter().flat_map(|s| s.edges()).copied().collect();
        design::nearest_edge(c.origin, c.dir, &edges, self.window3d_reach(&shapes))
    }

    fn axis_edge_click(&mut self, c: &Click) -> Result<(), String> {
        let (a, b) = self.edge_under(c).ok_or("Click an edge")?;
        if let Some(Tool::Revolve { axis, .. }) = self.tools().map(|t| &mut t.tool) {
            *axis = vec![a, b];
        }
        Ok(())
    }

    /// Where the pointer puts the next point: under the design aid, at the typed distance in
    /// the Distance mode. A click and the preview before it both ask here, so a point lands
    /// where it was shown.
    fn window3d_aim(&mut self, c: &Click) -> Option<Aim> {
        let shapes = self.window3d_shapes()?;
        let tol = self.window3d_reach(&shapes);
        if self.picks_anchor() {
            return shapes
                .keys
                .iter()
                .map(|k| (design::ray_point_distance(c.origin, c.dir, *k), *k))
                .filter(|(d, _)| *d <= tol)
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, at)| Aim { at, snapped: true });
        }
        let normal = self.working_normal();
        let tools = &self.harness_w3d.as_ref()?.tools;
        let last = tools.tool.points().last().copied();
        let locked = AXES[tools.lock_axis.min(2)];
        let constraint = match (&tools.tool, tools.aid, last) {
            // The end angle: in the plane the base's start turns in.
            (Tool::Revolve { base, axis, .. }, _, _) if axis.len() == 2 => Constraint::Plane {
                origin: revolution_start(base, (axis[0], axis[1])),
                normal: (axis[1] - axis[0]).normalized(),
            },
            (_, Aid::LockAxis, Some(origin)) => Constraint::Axis {
                origin,
                dir: locked,
            },
            (_, Aid::LockPlane, Some(origin)) => Constraint::Plane {
                origin,
                normal: locked,
            },
            (_, Aid::Free, _) => Constraint::Ground,
            _ => tools.constraint.unwrap_or(Constraint::Ground),
        };
        // A height is drawn along the base's normal while the pointer keeps near it; away
        // from it, it gives the direction too (HLIB-048: the mouse sets the orientation).
        let up = match &tools.tool {
            Tool::Extrude { base, closed: true } => {
                design::polygon_normal(base).map(|n| (base[0], n, true))
            }
            Tool::Solid { kind, pts } if pts.len() + 1 == kind.clicks() => match kind {
                Kind::Cuboid => pts.last().map(|p| (*p, normal, true)),
                Kind::Cylinder | Kind::Cone | Kind::Tube => Some((pts[0], normal, false)),
                Kind::Torus | Kind::Sphere => None,
            },
            _ => None,
        };
        let along = up
            .filter(|(_, n, _)| tools.aid != Aid::KeyPoint && c.dir.dot(*n).abs() < 0.999)
            .map(|(from, n, only)| (design::ray_line(c.origin, c.dir, from, n), only))
            .filter(|(p, only)| {
                *only || design::ray_point_distance(c.origin, c.dir, *p) <= 2.0 * tol
            })
            .map(|(p, _)| p);
        let at = match along {
            Some(p) => p,
            None => {
                let keys: &[Vec3] = if tools.aid == Aid::KeyPoint {
                    &shapes.keys
                } else {
                    &[]
                };
                design::place(c.origin, c.dir, &constraint, keys, tol)?
            }
        };
        if tools.aid == Aid::KeyPoint && shapes.keys.contains(&at) {
            return Some(Aim { at, snapped: true });
        }
        let at = match last {
            Some(from) if tools.by_distance && tools.distance > 0.0 => {
                design::at_distance(from, at, tools.distance)?
            }
            _ => at,
        };
        Some(Aim { at, snapped: false })
    }

    pub fn window3d_report(&mut self, r: Result<(), String>) {
        if let (Some(w), Err(e)) = (&mut self.harness_w3d, r) {
            w.message = Some(e);
        }
    }

    /// The right button ends what takes any number of points: a base, a leading path, a
    /// measured chain (HLIB-045, HLIB-049, HLIB-052).
    pub fn end_window3d_points(&mut self) -> Result<(), String> {
        let Some(t) = self.tools() else { return Ok(()) };
        match &mut t.tool {
            Tool::Extrude { closed: false, .. } | Tool::Revolve { closed: false, .. } => {
                self.close_window3d_base()
            }
            Tool::Path { .. } => self.finish_window3d_path(),
            Tool::Measure { pts, ended } => {
                *ended = pts.len() > 1;
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// The points taken so far, drawn also while the mouse is elsewhere.
    pub fn window3d_points_marks(&self, out: &mut Vec<Mark3d>) {
        let Some(w) = self.harness_w3d.as_ref() else {
            return;
        };
        match &w.tools.tool {
            Tool::Measure { pts, ended } => {
                view::measured(out, pts);
                if let (true, Some(at)) = (*ended && pts.len() > 2, pts.last()) {
                    out.push(Mark3d::Text {
                        at: *at,
                        text: format!("{} {:.2} mm", self.i18n.tr("Total"), chain(pts).1),
                    });
                }
            }
            Tool::Align {
                src: Some((_, p)), ..
            } => view::picked_marks(out, None, p),
            t => {
                let mut pts = t.points().to_vec();
                if let Tool::Extrude { closed: true, .. } = t {
                    pts.extend(pts.first().copied());
                }
                if let Tool::Revolve {
                    base, closed: true, ..
                } = t
                {
                    let mut ring = base.clone();
                    ring.extend(base.first().copied());
                    view::measured(out, &ring);
                }
                if pts.len() > 1 {
                    view::measured(out, &pts);
                }
            }
        }
    }

    /// What the next click would do, drawn under the pointer (HLIB-043, HLIB-044).
    pub fn tool_marks(&mut self, out: &mut Vec<Mark3d>, shapes: &view::Shapes, c: &Click) {
        let Some(w) = self.harness_w3d.as_ref() else {
            return;
        };
        let (part, tool) = (w.part, w.tools.tool.clone());
        if tool == Tool::Select {
            return;
        }
        if let Tool::Align { mode, src } = tool {
            let reach = self.window3d_reach(shapes);
            let Ok(doc) = self.library_doc() else { return };
            match view::align_pick(shapes, doc, part, mode, c, reach) {
                Ok((id, p)) => {
                    let shape = shapes.all.iter().find(|s| s.id == id);
                    view::picked_marks(out, shape, &p);
                }
                Err(_) if src.is_some() && mode == AlignMode::Surfaces => {
                    self.reference_marks(out, shapes, c);
                }
                Err(_) => {}
            }
            return;
        }
        if tool == Tool::ControlPoint {
            return;
        }
        if self.picks_plane() {
            if let Some(Constraint::Plane { origin, normal }) = self.plane_under(c) {
                let face = Picked::Face(Face {
                    point: origin,
                    normal,
                });
                for s in &shapes.all {
                    view::picked_marks(out, Some(s), &face);
                }
            }
            return;
        }
        if self.picks_axis_edge() {
            if let Some((a, b)) = self.edge_under(c) {
                view::picked_marks(out, None, &Picked::Edge(a, b));
            }
            return;
        }
        let Some(aim) = self.window3d_aim(c) else {
            return;
        };
        out.push(Mark3d::Point {
            at: aim.at,
            color: axis_color(2),
            filled: aim.snapped,
        });
        if matches!(tool, Tool::Measure { ended: true, .. }) {
            return;
        }
        let ending = matches!(&tool, Tool::Revolve { axis, .. } if axis.len() == 2);
        if let (false, Some(last)) = (ending, tool.points().last()) {
            view::measured(out, &[*last, aim.at]);
        }
        if let Some(m) = self.tool_preview(&tool, aim.at) {
            view::preview(out, &m);
        }
    }

    /// The mesh the command would make were `p` its next point; none while too little is
    /// known.
    fn tool_preview(&self, tool: &Tool, p: Vec3) -> Option<seized_geom::view3d::Mesh> {
        let normal = self.working_normal();
        let made = |r: Result<(seized_geom::primitives::Primitive, Placement), String>| {
            r.ok().map(|(prim, at)| at.mesh(&prim.mesh([1.0; 4])))
        };
        match tool {
            Tool::Solid { kind, pts } => {
                let mut all = pts.clone();
                all.push(p);
                let c = all[0];
                // Before its last points a solid is drawn flat: its base.
                let flat = c + normal * 1e-3;
                match (kind, all.len()) {
                    (_, n) if n == kind.clicks() => {}
                    (Kind::Cuboid, 3) => all.push(p + normal * 1e-3),
                    (Kind::Cylinder | Kind::Cone, 2) | (Kind::Tube, 3) => all.push(flat),
                    (Kind::Tube, 2) => {
                        all.push(c + (p - c) * 1.001);
                        all.push(flat);
                    }
                    _ => return None,
                }
                made(kind.build(&all, normal))
            }
            Tool::Extrude { base, closed: true } => made(design::extrusion(base, p)),
            Tool::Revolve { base, axis, .. } if axis.len() == 2 => {
                let a = (axis[0], axis[1]);
                let deg = design::angle_about(a, revolution_start(base, a), p)?;
                made(design::revolution(base, a, deg))
            }
            Tool::Aux { template, pts } => {
                let mut all = pts.clone();
                all.push(p);
                let ready = design::aux_clicks(template) == Some(all.len());
                let (a, at) = ready
                    .then(|| design::aux_from_clicks(template, &all, normal).ok())
                    .flatten()?;
                (!matches!(a, Aux::Annotation { .. })).then(|| at.mesh(&a.mesh([1.0; 4])))
            }
            Tool::Insert { .. } => {
                let w = self.harness_w3d.as_ref()?;
                let doc = self.library_doc().ok()?;
                let (n, v) = &w.tools.insert;
                let item = seized_core::parts::find(doc, n, v)?.id;
                let (origin, _) = seized_core::harness_part_logic::main_handle(doc, item);
                let at = Placement {
                    t: p - origin,
                    ..Placement::default()
                };
                let mut all = seized_geom::view3d::Mesh::default();
                for (_, m) in w3::meshes(doc, item, [1.0; 4]) {
                    let base = all.positions.len() as u32;
                    all.positions
                        .extend(m.positions.iter().map(|q| at.apply(*q)));
                    all.triangles
                        .extend(m.triangles.iter().map(|t| t.map(|k| k + base)));
                }
                Some(all)
            }
            Tool::Pin => {
                let r = self.harness_w3d.as_ref()?.tools.pin_radius;
                let d = v3(r, r, r);
                Some(seized_geom::view3d::Mesh::cuboid(p - d, p + d, [1.0; 4]))
            }
            _ => None,
        }
    }

    /// The reference planes, drawn as squares through the origin while an alignment asks for
    /// its target (HLIB-044: they are targets only).
    fn reference_marks(&self, out: &mut Vec<Mark3d>, shapes: &view::Shapes, c: &Click) {
        let side = reference_side(shapes);
        let hot = reference_under(shapes, c);
        for (k, (name, _)) in design::REFERENCE_PLANES.iter().enumerate() {
            let mut points = reference_square(k, side);
            points.push(points[0]);
            let on = hot == Some(k);
            out.push(Mark3d::Line {
                points,
                color: axis_color([2, 1, 0][k]),
                width: if on { 4.0 } else { 1.5 },
            });
            if on {
                out.push(Mark3d::Text {
                    at: c.origin,
                    text: self.i18n.tr(name).to_string(),
                });
            }
        }
    }

    /// The plane solids and auxiliary objects are built on: the picked one, else the ground.
    fn working_normal(&self) -> Vec3 {
        self.harness_w3d
            .as_ref()
            .and_then(|w| w.tools.constraint)
            .unwrap_or(Constraint::Ground)
            .normal()
    }

    /// Feeds point `p` (clicked or typed) to the running command, finishing it when it has
    /// all its points.
    pub fn window3d_point(&mut self, p: Vec3) -> Result<(), String> {
        let normal = self.working_normal();
        let w = self.harness_w3d.as_mut().ok_or("Open a 3D window")?;
        let part = w.part;
        let tools = &mut w.tools;
        match &mut tools.tool {
            Tool::Solid { kind, pts } => {
                pts.push(p);
                if pts.len() < kind.clicks() {
                    return Ok(());
                }
                let r = kind.build(pts, normal);
                let label = kind.label();
                self.finish_tool();
                let (prim, at) = r?;
                self.add_window3d_primitive(&prim, &at, label).map(drop)
            }
            Tool::Extrude { base, closed } => {
                if !*closed {
                    base.push(p);
                    return Ok(());
                }
                let r = design::extrusion(base, p);
                self.finish_tool();
                let (prim, at) = r?;
                self.add_window3d_primitive(&prim, &at, "Extrusion")
                    .map(drop)
            }
            Tool::Revolve { base, closed, axis } => {
                if !*closed {
                    base.push(p);
                } else if axis.len() < 2 {
                    axis.push(p);
                } else {
                    let a = (axis[0], axis[1]);
                    let angle = design::angle_about(a, revolution_start(base, a), p)
                        .filter(|d| *d > 1e-6)
                        .ok_or("The end angle needs a point beside the axis")?;
                    return self.finish_window3d_revolution(angle);
                }
                Ok(())
            }
            Tool::Aux {
                template: template @ Aux::Annotation { .. },
                pts,
            } if tools.anchored => {
                pts.push(p);
                if pts.len() < 2 {
                    return Ok(());
                }
                let (to, a) = (pts[0], template.clone());
                self.finish_tool();
                let at = Placement {
                    t: p,
                    ..Placement::default()
                };
                let shapes = self.window3d_shapes().ok_or("Open a 3D window")?;
                let doc = self.library_doc()?;
                let anchor = shapes
                    .at_key(doc, to)
                    .and_then(|id| w3::anchor_on(doc, id, to))
                    .ok_or("Click a key point")?;
                self.add_window3d_aux(part, &a, &at, Some(anchor)).map(drop)
            }
            Tool::Aux { template, pts } => {
                pts.push(p);
                if design::aux_clicks(template).is_some_and(|n| pts.len() < n) {
                    return Ok(());
                }
                let r = design::aux_from_clicks(template, pts, normal);
                self.finish_tool();
                let (a, at) = r?;
                self.add_window3d_aux(part, &a, &at, None).map(drop)
            }
            Tool::Path { pts } => {
                pts.push(p);
                Ok(())
            }
            Tool::Insert { kind } => {
                let (kind, (number, variant)) = (*kind, tools.insert.clone());
                self.finish_tool();
                let at = Placement {
                    t: p,
                    ..Placement::default()
                };
                self.insert_window3d_item(kind, &number, &variant, &at)
                    .map(drop)
            }
            Tool::Pin => {
                let radius = tools.pin_radius;
                let doc = self.library_doc()?;
                let n = pn::pins(doc, part).len() + 1;
                let (id, c) = pn::add_pin(doc, part, &n.to_string(), [p.x, p.y, p.z], radius)?;
                let cs = PinLook::of(&self.settings).dress(vec![c]);
                self.library_commit("Add pin", cs)?;
                if let Some(w) = &mut self.harness_w3d {
                    w.selection = vec![id];
                }
                Ok(())
            }
            Tool::Measure { pts, ended } => {
                if *ended {
                    pts.clear();
                }
                pts.push(p);
                *ended = tools.linear && pts.len() == 2;
                Ok(())
            }
            Tool::Select | Tool::Align { .. } | Tool::ControlPoint => Ok(()),
        }
    }

    /// Ends the running command, remembering it for Space.
    fn finish_tool(&mut self) {
        if let Some(t) = self.tools() {
            t.last = Some(t.tool.fresh());
            t.tool = Tool::Select;
        }
    }

    /// Adds auxiliary or logic object `a` at `at`, named by the naming convention (HLIB-054)
    /// or after its kind.
    fn add_window3d_aux(
        &mut self,
        part: ObjectId,
        a: &Aux,
        at: &Placement,
        anchor: Option<w3::Anchor>,
    ) -> Result<ObjectId, String> {
        let style = lg::HandleStyle::of(&self.settings);
        let doc = self.library_doc()?;
        let name = lg::default_name(doc, part, a, &style).unwrap_or_else(|| {
            match a {
                Aux::Plane { .. } => "Plane",
                Aux::Grid { .. } => "Grid",
                Aux::RadialGrid { .. } => "Radial grid",
                Aux::Annotation { text, .. } => text.as_str(),
                _ => "Coordinate system",
            }
            .to_string()
        });
        let (id, mut cs) = w3::add_aux(doc, part, a, at, &name)?;
        cs.extend(style.changes(id, a));
        cs.extend(anchor.map(|a| w3::set_anchor(id, Some(a))));
        self.window3d_commit("Add auxiliary object", cs)?;
        if let Some(w) = &mut self.harness_w3d {
            w.selection = vec![id];
        }
        Ok(id)
    }

    /// Finishes a leading path (HLIB-052) with the command bar's diameter, minimum bending
    /// radius and bundle limits.
    pub fn finish_window3d_path(&mut self) -> Result<(), String> {
        let w = self.harness_w3d.as_ref().ok_or("Open a 3D window")?;
        let Tool::Path { pts } = &w.tools.tool else {
            return Err("No leading path is being drawn".into());
        };
        let [diameter, min_radius, max_bundle, min_bundle] = w.tools.path;
        let template = Aux::LeadingPath {
            points: Vec::new(),
            diameter,
            min_radius,
            max_bundle,
            min_bundle,
        };
        let (part, r) = (w.part, design::leading_path(&template, pts));
        self.finish_tool();
        let (a, at) = r?;
        self.add_window3d_aux(part, &a, &at, None).map(drop)
    }

    /// A control point click (HLIB-052): on a leading path, where the ray meets it.
    fn control_point_click(&mut self, part: ObjectId, c: &Click) -> Result<(), String> {
        let doc = self.library_doc()?;
        let (id, t) = w3::meshes(doc, part, [1.0; 4])
            .into_iter()
            .filter(|(id, _)| {
                doc.get(*id)
                    .and_then(w3::aux)
                    .is_some_and(|a| matches!(a, Aux::LeadingPath { .. }))
            })
            .filter_map(|(id, m)| {
                seized_geom::primitives::ray_mesh(c.origin, c.dir, &m).map(|t| (id, t))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .ok_or("Click on a leading path")?;
        self.add_window3d_control_point(id, c.origin + c.dir * t)
    }

    /// Closes the base of an extrusion or revolution (the command bar's Finish).
    pub fn close_window3d_base(&mut self) -> Result<(), String> {
        let t = self.tools().ok_or("Open a 3D window")?;
        match &mut t.tool {
            Tool::Extrude { base, closed } | Tool::Revolve { base, closed, .. } => {
                design::polygon_normal(base).ok_or("The base points do not span a plane")?;
                *closed = true;
                Ok(())
            }
            _ => Err("No base is being drawn".into()),
        }
    }

    /// Finishes a revolution with its typed end angle (HLIB-049).
    pub fn finish_window3d_revolution(&mut self, angle: f64) -> Result<(), String> {
        let t = self.tools().ok_or("Open a 3D window")?;
        let Tool::Revolve { base, closed, axis } = &t.tool else {
            return Err("No revolution is being drawn".into());
        };
        if !*closed || axis.len() < 2 {
            return Err("Close the base and pick the axis first".into());
        }
        let r = design::revolution(base, (axis[0], axis[1]), angle);
        self.finish_tool();
        let (prim, at) = r?;
        self.add_window3d_primitive(&prim, &at, "Revolution")
            .map(drop)
    }

    /// An alignment click (HLIB-044): the first picks on the source, the second on the
    /// target, which the source then moves to.
    fn align_click(
        &mut self,
        part: ObjectId,
        mode: AlignMode,
        src: Option<(ObjectId, Picked)>,
        c: &Click,
    ) -> Result<(), String> {
        if mode == AlignMode::Surfaces
            && self
                .harness_w3d
                .as_ref()
                .is_some_and(|w| w.mode == RenderMode::Wire)
        {
            return Err("Surfaces are not aligned in the wire render mode".into());
        }
        let shapes = self.window3d_shapes().ok_or("Open a 3D window")?;
        let reach = self.window3d_reach(&shapes);
        let picked = view::align_pick(&shapes, self.library_doc()?, part, mode, c, reach);
        // The reference planes are targets only (HLIB-044).
        let (id, picked) = match (picked, src) {
            (Ok((id, p)), _) => (Some(id), p),
            (Err(_), Some(_)) if mode == AlignMode::Surfaces => {
                let k = reference_under(&shapes, c).ok_or("Click a surface")?;
                (None, Picked::Face(reference_face(k, c)))
            }
            (Err(e), _) => return Err(e),
        };
        let Some((sid, s)) = src else {
            if let (Some(t), Some(id)) = (self.tools(), id) {
                t.tool = Tool::Align {
                    mode,
                    src: Some((id, picked)),
                };
            }
            return Ok(());
        };
        if id == Some(sid) {
            return Err("Pick the target on another object".into());
        }
        let offset = self
            .harness_w3d
            .as_ref()
            .and_then(|w| num(&w.tools.offset))
            .unwrap_or(0.0);
        let motion = match (s, picked) {
            (Picked::Face(a), Picked::Face(b)) => design::align_surfaces(a, b, offset),
            (Picked::Point(a), Picked::Point(b)) => design::align_points(a, b),
            (Picked::Edge(a, b), Picked::Edge(c, d)) => design::align_edges((a, b), (c, d)),
            _ => return Err("Pick the same kind of element".into()),
        };
        self.finish_tool();
        let cs = w3::align(self.library_doc()?, sid, &motion)?;
        self.window3d_commit("Align", cs)
    }

    /// Pattern (HLIB-046) of the selection.
    pub fn pattern_window3d(&mut self) -> Result<(), String> {
        let w = self.harness_w3d.as_ref().ok_or("Open a 3D window")?;
        let (sel, pat) = (w.selection.clone(), w.tools.pattern.clone());
        let cs = w3::pattern(self.library_doc()?, &sel, &pat)?;
        self.window3d_commit("Pattern", cs)
    }

    /// Adds solid `p` at `at` to the open window (HLIB-048, HLIB-049).
    pub fn add_window3d_primitive(
        &mut self,
        p: &seized_geom::primitives::Primitive,
        at: &Placement,
        label: &str,
    ) -> Result<ObjectId, String> {
        let part = self
            .harness_w3d
            .as_ref()
            .map(|w| w.part)
            .ok_or("Open a 3D window")?;
        let n = w3::objects(self.library_doc()?, part).len() + 1;
        let (id, cs) = w3::add_primitive(part, p, at, &format!("{label} {n}"))?;
        self.library_commit("Add solid", cs)?;
        if let Some(w) = &mut self.harness_w3d {
            w.selection = vec![id];
        }
        Ok(id)
    }
}

/// The commands, the command bar and the aids.
pub fn panel(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    w: &mut Window3d,
    ask: &mut Option<Ask>,
) {
    let Ok(doc) = state.library_doc() else { return };
    egui::CollapsingHeader::new(i.tr("Pins, handles and items")).show(ui, |ui| {
        crate::harness_window3d_logic_ui::commands(state, ui, i, w, ask);
    });
    let t = &mut w.tools;
    // Space repeats the last command (HLIB-048).
    if t.tool == Tool::Select
        && !ui.ctx().egui_wants_keyboard_input()
        && ui.input(|inp| inp.key_pressed(egui::Key::Space))
        && let Some(last) = &t.last
    {
        t.tool = last.clone();
    }
    egui::CollapsingHeader::new(i.tr("Place"))
        .default_open(true)
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for k in Kind::ALL {
                    if ui.small_button(i.tr(k.label())).clicked() {
                        t.tool = Tool::Solid {
                            kind: k,
                            pts: Vec::new(),
                        };
                    }
                }
                if ui.small_button(i.tr("Extrusion")).clicked() {
                    t.tool = Tool::Extrude {
                        base: Vec::new(),
                        closed: false,
                    };
                }
                if ui.small_button(i.tr("Revolution")).clicked() {
                    t.tool = Tool::Revolve {
                        base: Vec::new(),
                        closed: false,
                        axis: Vec::new(),
                    };
                }
            });
            ui.horizontal_wrapped(|ui| {
                let [cw, ch] = t.grid;
                let auxes = [
                    (
                        "Plane",
                        Aux::Plane {
                            width: 0.0,
                            height: 0.0,
                        },
                    ),
                    (
                        "Grid",
                        Aux::Grid {
                            width: 0.0,
                            height: 0.0,
                            cell_w: cw,
                            cell_h: ch,
                        },
                    ),
                    (
                        "Radial grid",
                        Aux::RadialGrid {
                            radius: 0.0,
                            rays: t.rays,
                            circle: t.circle,
                        },
                    ),
                    (
                        "Annotation",
                        Aux::Annotation {
                            text: t.note.clone(),
                            font: t.font.clone(),
                        },
                    ),
                    ("Coordinate system", Aux::CoordinateSystem { size: 10.0 }),
                ];
                for (label, template) in auxes {
                    if ui.small_button(i.tr(label)).clicked() {
                        t.tool = Tool::Aux {
                            template,
                            pts: Vec::new(),
                        };
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                let l = ui.label(i.tr("Cells")).id;
                ui.add(egui::DragValue::new(&mut t.grid[0]).range(0.01..=1000.0))
                    .labelled_by(l);
                ui.add(egui::DragValue::new(&mut t.grid[1]).range(0.01..=1000.0))
                    .labelled_by(l);
            });
            ui.horizontal_wrapped(|ui| {
                let l = ui.label(i.tr("Rays")).id;
                ui.add(egui::DragValue::new(&mut t.rays).range(1..=360))
                    .labelled_by(l);
                let l = ui.label(i.tr("Circle distance")).id;
                ui.add(egui::DragValue::new(&mut t.circle).range(0.0..=1000.0))
                    .labelled_by(l);
            });
            // HLIB-051: an annotation's text and font come before its position.
            ui.horizontal_wrapped(|ui| {
                let l = ui.label(i.tr("Text")).id;
                ui.add(text_field(&mut t.note, 80.0)).labelled_by(l);
                crate::harness_window3d_ui::font_fields(ui, i, &mut t.font);
                ui.checkbox(&mut t.anchored, i.tr("Anchored"))
                    .on_hover_text(i.tr("Click the key point first, then where the text goes"));
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(i.tr("Align"));
                for (m, label) in [
                    (AlignMode::Surfaces, "Surfaces"),
                    (AlignMode::Points, "Key points"),
                    (AlignMode::Edges, "Edges"),
                ] {
                    if ui.small_button(i.tr(label)).clicked() {
                        t.tool = Tool::Align { mode: m, src: None };
                    }
                }
                let l = ui.label(i.tr("Offset")).id;
                ui.add(text_field(&mut t.offset, 40.0)).labelled_by(l);
            });
            ui.horizontal_wrapped(|ui| {
                let on = matches!(t.tool, Tool::Measure { .. });
                if ui.selectable_label(on, i.tr("Measure")).clicked() {
                    t.tool = if on { Tool::Select } else { Tool::measure() };
                }
                ui.checkbox(&mut t.linear, i.tr("One distance"));
            });
        });
    // The design aids (HLIB-043).
    ui.horizontal_wrapped(|ui| {
        for (a, label) in Aid::ALL {
            ui.selectable_value(&mut t.aid, a, i.tr(label));
        }
    });
    if matches!(t.aid, Aid::LockAxis | Aid::LockPlane) {
        ui.horizontal_wrapped(|ui| {
            for (k, a) in ["X", "Y", "Z"].iter().enumerate() {
                ui.radio_value(&mut t.lock_axis, k, *a);
            }
        });
    }
    if t.aid == Aid::Plane {
        ui.horizontal_wrapped(|ui| {
            for (name, c) in design::REFERENCE_PLANES {
                let on = t.constraint == Some(c);
                if ui.selectable_label(on, i.tr(name)).clicked() {
                    t.constraint = Some(c);
                }
            }
            for (id, c) in w3::planes(doc, w.part) {
                let name = doc.get(id).map(|o| o.text(w3::NAME_KEY)).unwrap_or("");
                if ui.selectable_label(t.constraint == Some(c), name).clicked() {
                    t.constraint = Some(c);
                }
            }
        });
    }
    if t.constraint.is_some() && ui.small_button(i.tr("Release plane")).clicked() {
        t.constraint = None;
    }
    // The command bar: the running command, typed points, Finish.
    if t.tool != Tool::Select {
        ui.separator();
        let pts = t.tool.points().len();
        let hint = match &t.tool {
            Tool::Solid { kind, .. } => format!("{} {pts}/{}", i.tr(kind.label()), kind.clicks()),
            Tool::Extrude { closed: false, .. } | Tool::Revolve { closed: false, .. } => {
                format!("{} ({pts})", i.tr("Base points"))
            }
            Tool::Extrude { .. } => i.tr("Height point").to_string(),
            Tool::Revolve { axis, .. } if axis.len() < 2 => i.tr("Axis points").to_string(),
            Tool::Revolve { .. } => i.tr("End angle").to_string(),
            Tool::Aux {
                template: Aux::Annotation { .. },
                pts,
            } if t.anchored && pts.is_empty() => i.tr("Click a key point").to_string(),
            Tool::Aux { .. } => format!("{} ({pts})", i.tr("Points")),
            Tool::Pin => i.tr("Pin position").to_string(),
            Tool::Align { src: None, .. } => i.tr("Pick on the source").to_string(),
            Tool::Align { .. } => i.tr("Pick on the target").to_string(),
            Tool::Measure { .. } => i.tr("Measure").to_string(),
            Tool::Path { .. } => format!("{} ({pts})", i.tr("Path points")),
            Tool::ControlPoint => i.tr("Click on a leading path").to_string(),
            Tool::Insert { kind } => i.tr(kind.label()).to_string(),
            Tool::Select => String::new(),
        };
        ui.label(hint);
        ui.horizontal_wrapped(|ui| {
            for (k, a) in ["X", "Y", "Z"].iter().enumerate() {
                let l = ui.label(*a).id;
                ui.add(text_field(&mut t.typed[k], 40.0)).labelled_by(l);
            }
            if ui.button(i.tr("OK")).clicked() {
                let p = [0, 1, 2].map(|k| num(&t.typed[k]).unwrap_or(0.0));
                *ask = Some(Box::new(move |s: &mut AppState| {
                    s.window3d_point(v3(p[0], p[1], p[2]))
                }));
            }
        });
        // HLIB-043: a length, the mouse gives the direction.
        if !matches!(t.tool, Tool::Align { .. } | Tool::ControlPoint) {
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut t.by_distance, i.tr("Distance"));
                let field = egui::DragValue::new(&mut t.distance)
                    .range(0.001..=100_000.0)
                    .max_decimals(3);
                ui.add_enabled(t.by_distance, field)
                    .accessible_name(i.tr("Distance from the last point"))
                    .on_hover_text(i.tr("Distance from the last point"));
            });
        }
        if matches!(&t.tool, Tool::Revolve { closed: true, axis, .. } if axis.is_empty()) {
            ui.checkbox(&mut t.axis_edge, i.tr("Existing edge"));
        }
        ui.horizontal_wrapped(|ui| {
            if matches!(
                t.tool,
                Tool::Extrude { closed: false, .. } | Tool::Revolve { closed: false, .. }
            ) && ui.button(i.tr("Finish")).clicked()
            {
                *ask = Some(Box::new(|s: &mut AppState| s.close_window3d_base()));
            }
            if matches!(t.tool, Tool::Path { .. }) && ui.button(i.tr("Finish")).clicked() {
                *ask = Some(Box::new(|s: &mut AppState| s.finish_window3d_path()));
            }
            if let Tool::Revolve {
                closed: true, axis, ..
            } = &t.tool
                && axis.len() == 2
            {
                ui.add(text_field(&mut t.angle, 40.0))
                    .accessible_name(i.tr("End angle"));
                if ui.button(i.tr("Finish")).clicked() {
                    let a = num(&t.angle).unwrap_or(0.0);
                    *ask = Some(Box::new(move |s: &mut AppState| {
                        s.finish_window3d_revolution(a)
                    }));
                }
            }
            if ui.button(i.tr("Cancel")).clicked() {
                t.tool = Tool::Select;
            }
        });
        if let Tool::Measure { pts, .. } = &t.tool {
            let (links, total) = chain(pts);
            ui.horizontal_wrapped(|ui| {
                for l in &links {
                    ui.label(format!("{l:.2}"));
                }
                ui.strong(format!("{} {total:.2} mm", i.tr("Total")));
            });
        }
    }
    // Pattern (HLIB-046).
    w.tools.pattern_open = false;
    if !w.selection.is_empty() {
        egui::CollapsingHeader::new(i.tr("Pattern")).show(ui, |ui| {
            w.tools.pattern_open = true;
            let p = &mut w.tools.pattern;
            egui::Grid::new("w3d_pattern").show(ui, |ui| {
                ui.label("");
                for a in ["X", "Y", "Z"] {
                    ui.label(a);
                }
                ui.end_row();
                let l = ui.label(i.tr("Copies")).id;
                for c in &mut p.counts {
                    ui.add(egui::DragValue::new(c).range(1..=100))
                        .labelled_by(l);
                }
                ui.end_row();
                let l = ui.label(i.tr("Distance")).id;
                for o in &mut p.offsets {
                    ui.add(egui::DragValue::new(o)).labelled_by(l);
                }
                ui.end_row();
                let l = ui.label(i.tr("Odd row offset")).id;
                ui.add(egui::DragValue::new(&mut p.odd_offset))
                    .labelled_by(l);
                ui.end_row();
                let l = ui.label(i.tr("Rotation")).id;
                ui.add(egui::DragValue::new(&mut p.rotation).suffix("°"))
                    .labelled_by(l)
                    .on_hover_text(
                        i.tr("Turns the rows and columns; also by the ring in the view"),
                    );
                ui.end_row();
                let l = ui.label(i.tr("Name prefix")).id;
                ui.add(text_field(&mut p.prefix, 60.0)).labelled_by(l);
                ui.end_row();
                let l = ui.label(i.tr("Separator")).id;
                ui.add(text_field(&mut p.separator, 30.0)).labelled_by(l);
                ui.end_row();
                let l = ui.label(i.tr("Starting index")).id;
                ui.add(egui::DragValue::new(&mut p.start)).labelled_by(l);
                ui.end_row();
            });
            if ui.button(i.tr("OK")).clicked() {
                *ask = Some(Box::new(|s: &mut AppState| s.pattern_window3d()));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_library::ItemType;
    use seized_core::harness_part as hp;

    fn click(s: &mut AppState, x: f64, y: f64) {
        let c = crate::viewport3d::Click {
            origin: v3(x, y, 100.0),
            dir: v3(0.0, 0.0, -1.0),
            ctrl: false,
            alt: false,
            shift: false,
            screen: egui::Pos2::ZERO,
        };
        assert!(s.take_window3d_tool_click(&c));
    }

    fn tools(s: &mut AppState) -> &mut Tools {
        &mut s.harness_w3d.as_mut().unwrap().tools
    }

    #[test]
    fn solids_aux_planes_pins_patterns_and_alignment_from_the_window() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        let data = hp::NewItem {
            number: "C-1".into(),
            category: "Connectors".into(),
            ..hp::NewItem::default()
        };
        let part = s.create_harness_item(ItemType::Connector, &data).unwrap();
        s.open_part_window3d(part).unwrap();
        // A tube typed in the command bar: inner radius 2, outer 3.
        tools(&mut s).tool = Tool::Solid {
            kind: Kind::Tube,
            pts: Vec::new(),
        };
        for p in [
            v3(0.0, 0.0, 0.0),
            v3(2.0, 0.0, 0.0),
            v3(3.0, 0.0, 0.0),
            v3(0.0, 0.0, 5.0),
        ] {
            s.window3d_point(p).unwrap();
        }
        let tube = s.harness_w3d.as_ref().unwrap().selection[0];
        let doc = s.library_doc().unwrap();
        let p = w3::primitive(doc.get(tube).unwrap()).unwrap();
        assert_eq!(
            p.params()[..2],
            [("Inner radius", 2.0), ("Outer radius", 3.0)]
        );
        // Space would repeat it; the finished command is remembered.
        assert!(matches!(
            tools(&mut s).last,
            Some(Tool::Solid {
                kind: Kind::Tube,
                ..
            })
        ));
        // A triangle revolved by 180 degrees.
        tools(&mut s).tool = Tool::Revolve {
            base: Vec::new(),
            closed: false,
            axis: Vec::new(),
        };
        for p in [v3(10.0, 0.0, 0.0), v3(12.0, 0.0, 0.0), v3(10.0, 2.0, 0.0)] {
            s.window3d_point(p).unwrap();
        }
        s.close_window3d_base().unwrap();
        s.window3d_point(v3(8.0, 0.0, 0.0)).unwrap();
        s.window3d_point(v3(8.0, 1.0, 0.0)).unwrap();
        s.finish_window3d_revolution(180.0).unwrap();
        let rev = s.harness_w3d.as_ref().unwrap().selection[0];
        let doc = s.library_doc().unwrap();
        assert!(matches!(
            w3::primitive(doc.get(rev).unwrap()),
            Some(seized_geom::primitives::Primitive::Revolution { angle: 180.0, .. })
        ));
        // An auxiliary plane at z = 20, by typed points; a pin clicked with the Plane aid
        // lies in it.
        tools(&mut s).tool = Tool::Aux {
            template: Aux::Plane {
                width: 0.0,
                height: 0.0,
            },
            pts: Vec::new(),
        };
        for p in [
            v3(-50.0, -50.0, 20.0),
            v3(50.0, -50.0, 20.0),
            v3(-50.0, 50.0, 20.0),
        ] {
            s.window3d_point(p).unwrap();
        }
        let plane = w3::planes(s.library_doc().unwrap(), part)[0].1;
        tools(&mut s).aid = Aid::Plane;
        tools(&mut s).constraint = Some(plane);
        tools(&mut s).tool = Tool::Pin;
        click(&mut s, 30.0, 30.0);
        let doc = s.library_doc().unwrap();
        let pins = pn::pins(doc, part);
        assert_eq!(pins.len(), 1);
        assert!((w3::pin_position(pins[0]).z - 20.0).abs() < 1e-9);
        // Patterned 3 × 2 with names from the starting index.
        let pin = pins[0].id;
        s.harness_w3d.as_mut().unwrap().selection = vec![pin];
        tools(&mut s).pattern = Pattern {
            counts: [3, 2, 1],
            prefix: "A".into(),
            separator: "-".into(),
            start: 1,
            ..Pattern::default()
        };
        s.pattern_window3d().unwrap();
        let doc = s.library_doc().unwrap();
        let mut names: Vec<String> = pn::pins(doc, part)
            .iter()
            .map(|p| p.text(pn::DESIGNATION_KEY).to_string())
            .collect();
        names.sort();
        assert_eq!(names, ["A-1", "A-2", "A-3", "A-4", "A-5", "A-6"]);
        // The tube's top face aligned to the plane's underside, 5 off: surface on surface.
        tools(&mut s).aid = Aid::Free;
        tools(&mut s).constraint = None;
        tools(&mut s).offset = "5".into();
        tools(&mut s).tool = Tool::Align {
            mode: AlignMode::Surfaces,
            src: None,
        };
        // Clicks from above land on the plane first; pick the tube from below instead.
        let up = |s: &mut AppState, x: f64, y: f64, z: f64, d: f64| {
            let c = crate::viewport3d::Click {
                origin: v3(x, y, z),
                dir: v3(0.0, 0.0, d),
                ctrl: false,
                alt: false,
                shift: false,
                screen: egui::Pos2::ZERO,
            };
            assert!(s.take_window3d_tool_click(&c));
            s.harness_w3d.as_ref().unwrap().message.clone()
        };
        // The tube's annulus top (z = 5), picked between z = 5 and the plane.
        assert_eq!(up(&mut s, 2.5, 0.0, 10.0, -1.0), None);
        // The plane, picked from below.
        assert_eq!(up(&mut s, -40.0, -40.0, 10.0, 1.0), None);
        let doc = s.library_doc().unwrap();
        let m = w3::meshes(doc, part, [1.0; 4]);
        let (lo, hi) = m
            .iter()
            .find(|(id, _)| *id == tube)
            .unwrap()
            .1
            .bounds()
            .unwrap();
        // The top face now faces the plane's lower side 5 below it: the tube spans 10 … 15.
        assert!(
            (hi.z - 15.0).abs() < 1e-6 && (lo.z - 10.0).abs() < 1e-6,
            "{lo:?} {hi:?}"
        );
    }
}
