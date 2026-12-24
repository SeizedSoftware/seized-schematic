//! Working with the mouse in 3D (ADR-0235, ADR-0280): what the library's part window and the
//! harness workspace share. Shapes the pointer is read against, the handles that move, rotate
//! and scale, and the marks drawn over the scene while something is dragged.

use std::sync::OnceLock;

use eframe::egui;
use seized_core::harness_window3d as w3;
use seized_core::object::ObjectId;
use seized_geom::design::{self, Picked};
use seized_geom::pick3d;
use seized_geom::primitives::Placement;
use seized_geom::view3d::{Camera, Mesh, Vec3, v3};

use crate::viewport3d::{Click, Dragged, Mark3d};

/// A line segment.
pub type Segment = (Vec3, Vec3);

pub const PREVIEW: egui::Color32 = egui::Color32::from_rgb(20, 110, 220);
pub const HOVER: egui::Color32 = egui::Color32::from_rgb(230, 160, 0);
/// How far from the pointer a handle is still taken, pixels.
pub const GRAB: f64 = 9.0;
/// Rotation steps while Ctrl is held, degrees (HLIB-041).
pub const STEP: f64 = 15.0;
/// More preview lines than this are not drawn: the pointer would stop following the mouse.
pub const MAX_LINES: usize = 20_000;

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

/// One object as the pointer meets it.
#[derive(Debug)]
pub struct Shape {
    pub id: ObjectId,
    pub mesh: Mesh,
    edges: OnceLock<Vec<Segment>>,
    keys: OnceLock<Vec<Vec3>>,
}

impl Shape {
    pub fn new(id: ObjectId, mesh: Mesh) -> Shape {
        Shape {
            id,
            mesh,
            edges: OnceLock::new(),
            keys: OnceLock::new(),
        }
    }

    /// What outlines the object: its sharp edges, or every edge of a round body.
    pub fn edges(&self) -> &[Segment] {
        self.edges.get_or_init(|| outline(&self.mesh))
    }

    pub fn key_points(&self) -> &[Vec3] {
        self.keys.get_or_init(|| design::key_points(&self.mesh))
    }
}

pub fn outline(m: &Mesh) -> Vec<Segment> {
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
    /// A fold's way in (0) or out (1) (HPRJ-078).
    Arm(usize),
}

/// A handle's shape: closed areas are taken inside too.
pub struct Grip {
    pub handle: Handle,
    pub points: Vec<Vec3>,
    pub area: bool,
    pub color: egui::Color32,
}

pub fn ring(at: Vec3, axis: usize, q: seized_geom::model3d::Quat, r: f64) -> Vec<Vec3> {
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
pub fn grips(mode: Handles, frame: &Placement, size: f64) -> Vec<Grip> {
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
pub fn grab(grips: &[Grip], camera: &Camera, p: (f64, f64)) -> Option<Handle> {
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
pub fn motion(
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
        Handle::Pattern | Handle::Arm(_) => None,
    }
}

pub fn lines(out: &mut Vec<Mark3d>, segments: impl Iterator<Item = Segment>, color: egui::Color32) {
    let room = MAX_LINES.saturating_sub(out.len());
    out.extend(segments.take(room).map(|(a, b)| Mark3d::Line {
        points: vec![a, b],
        color,
        width: 1.5,
    }));
}

pub fn moved(s: &Segment, m: &Placement) -> Segment {
    (m.apply(s.0), m.apply(s.1))
}

pub fn text(at: Vec3, text: String) -> Mark3d {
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

/// The degrees motion `m` turns about `axis`.
pub fn turned(m: &Placement, axis: Vec3) -> f64 {
    let side = v3(m.q.x, m.q.y, m.q.z).dot(axis);
    seized_geom::view3d::wrap(2.0 * side.atan2(m.q.w).to_degrees())
}

/// `grips` drawn, the one under the mouse or being dragged, `active`, marked.
pub fn grip_marks(out: &mut Vec<Mark3d>, grips: Vec<Grip>, active: Option<Handle>) {
    for g in grips {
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
}

/// The frame drag `d` draws: green to the left, where a selection takes what it touches too.
pub fn frame_marks(out: &mut Vec<Mark3d>, camera: &Camera, d: &Dragged, zoom: bool) {
    let (a, b) = (d.from, d.to);
    // The frame's other corners, on the screen's plane through the drag.
    let (right, up, _) = camera.basis();
    let v = b.origin - a.origin;
    let (x, y) = (right * v.dot(right), up * v.dot(up));
    let color = if v.dot(right) < 0.0 && !zoom {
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

/// Whether a selection frame from screen point `a` to `b` takes mesh `m`: drawn to the right
/// what lies inside, to the left what it touches too, as in layout spaces.
pub fn framed(m: &Mesh, camera: &Camera, a: (f64, f64), b: (f64, f64)) -> bool {
    pick3d::in_frame(&m.positions, camera, a, b)
        || (b.0 < a.0 && {
            let triangles = m
                .triangles
                .iter()
                .map(|t| t.map(|k| m.positions[k as usize]));
            pick3d::frame_touches(triangles, camera, a, b)
        })
}

/// How long the axes of a picked coordinate system are drawn, mm.
const FRAME: f64 = 15.0;

/// The axes of coordinate system `f`, `length` mm long.
pub fn axes(f: &Placement, length: f64, width: f32) -> impl Iterator<Item = Mark3d> + use<> {
    let (t, q) = (f.t, f.q);
    (0..3).map(move |k| Mark3d::Line {
        points: vec![t, t + q.rotate(AXES[k]) * length],
        color: axis_color(k),
        width,
    })
}

/// The face, point or edge an alignment picks, highlighted (HLIB-044, HPRJ-070).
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
        Picked::Frame(f) => {
            out.extend(axes(f, FRAME, 3.0));
            out.push(Mark3d::Point {
                at: f.t,
                color,
                filled: true,
            });
        }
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

/// The handle turning a pattern's rows and columns about Z (HLIB-046, HPRJ-061).
pub fn pattern_grip(at: Vec3, size: f64) -> Grip {
    Grip {
        handle: Handle::Pattern,
        points: ring(at, 2, seized_geom::model3d::Quat::IDENTITY, size),
        area: false,
        color: axis_color(2),
    }
}

/// The degrees drag `d` of [`pattern_grip`] turns a pattern to that was turned by `before`:
/// in steps with Ctrl.
pub fn pattern_turn(at: Vec3, before: f64, d: &Dragged) -> Option<f64> {
    let on = |c: &Click| design::ray_plane(c.origin, c.dir, at, AXES[2]);
    let turned = design::angle_about((at, at + AXES[2]), on(&d.from)?, on(&d.to)?)?;
    let deg = before + turned;
    let deg = if d.to.ctrl {
        (deg / STEP).round() * STEP
    } else {
        (deg * 10.0).round() / 10.0
    };
    Some(seized_geom::view3d::wrap(deg))
}
