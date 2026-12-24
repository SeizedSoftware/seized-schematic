//! The 3D viewport's camera, viewpoints, navigation cube regions and picking rays
//! (ADR-0118; spec P3D-008, P3D-009). Pure math, so navigation is tested without a GPU.
//!
//! The world is right-handed, Z up, in mm. The camera is orthographic: a target point, a
//! view given by azimuth (degrees counter-clockwise from +X about +Z, of the direction from
//! the target to the eye), elevation (degrees the view looks down) and roll, and a scale in
//! mm per pixel. Screen coordinates are pixels from the viewport's centre, y down.

use serde::{Deserialize, Serialize};

use crate::model3d::Quat;

/// A point or direction in 3D.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

pub const fn v3(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3 { x, y, z }
}

impl Vec3 {
    pub fn dot(self, o: Vec3) -> f64 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }

    pub fn cross(self, o: Vec3) -> Vec3 {
        v3(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }

    pub fn length(self) -> f64 {
        self.dot(self).sqrt()
    }

    /// The unit vector of the same direction; zero stays zero.
    pub fn normalized(self) -> Vec3 {
        let l = self.length();
        if l > 0.0 { self * (1.0 / l) } else { self }
    }
}

impl std::ops::Add for Vec3 {
    type Output = Vec3;
    fn add(self, o: Vec3) -> Vec3 {
        v3(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}

impl std::ops::Sub for Vec3 {
    type Output = Vec3;
    fn sub(self, o: Vec3) -> Vec3 {
        v3(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

impl std::ops::Mul<f64> for Vec3 {
    type Output = Vec3;
    fn mul(self, k: f64) -> Vec3 {
        v3(self.x * k, self.y * k, self.z * k)
    }
}

impl std::ops::Neg for Vec3 {
    type Output = Vec3;
    fn neg(self) -> Vec3 {
        v3(-self.x, -self.y, -self.z)
    }
}

/// A view direction (ADR-0118): azimuth and elevation in degrees, and roll about the view
/// axis in degrees.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct View {
    pub azimuth: f64,
    pub elevation: f64,
    #[serde(default)]
    pub roll: f64,
}

/// The tilt of the named isometric viewpoints (P3D-008: 60 degrees downward).
pub const ISOMETRIC_TILT: f64 = 60.0;

/// The named viewpoints (P3D-008): six orthogonal and four isometric.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Viewpoint {
    Top,
    Bottom,
    Left,
    Right,
    Front,
    Rear,
    #[default]
    SouthWest,
    SouthEast,
    NorthEast,
    NorthWest,
}

impl Viewpoint {
    pub const ALL: [Viewpoint; 10] = [
        Viewpoint::Top,
        Viewpoint::Bottom,
        Viewpoint::Left,
        Viewpoint::Right,
        Viewpoint::Front,
        Viewpoint::Rear,
        Viewpoint::SouthWest,
        Viewpoint::SouthEast,
        Viewpoint::NorthEast,
        Viewpoint::NorthWest,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Viewpoint::Top => "Top",
            Viewpoint::Bottom => "Bottom",
            Viewpoint::Left => "Left",
            Viewpoint::Right => "Right",
            Viewpoint::Front => "Front",
            Viewpoint::Rear => "Rear",
            Viewpoint::SouthWest => "SW isometric",
            Viewpoint::SouthEast => "SE isometric",
            Viewpoint::NorthEast => "NE isometric",
            Viewpoint::NorthWest => "NW isometric",
        }
    }

    /// The setting value of the viewpoint.
    pub fn code(self) -> &'static str {
        match self {
            Viewpoint::Top => "top",
            Viewpoint::Bottom => "bottom",
            Viewpoint::Left => "left",
            Viewpoint::Right => "right",
            Viewpoint::Front => "front",
            Viewpoint::Rear => "rear",
            Viewpoint::SouthWest => "sw",
            Viewpoint::SouthEast => "se",
            Viewpoint::NorthEast => "ne",
            Viewpoint::NorthWest => "nw",
        }
    }

    pub fn from_code(code: &str) -> Option<Viewpoint> {
        Viewpoint::ALL.into_iter().find(|v| v.code() == code)
    }

    /// The view of the viewpoint: looking from the side or compass direction it names,
    /// south being −Y and west −X; top and bottom with north (+Y) up on the screen.
    pub fn view(self) -> View {
        let (azimuth, elevation) = match self {
            Viewpoint::Top => (-90.0, 90.0),
            Viewpoint::Bottom => (-90.0, -90.0),
            Viewpoint::Left => (180.0, 0.0),
            Viewpoint::Right => (0.0, 0.0),
            Viewpoint::Front => (-90.0, 0.0),
            Viewpoint::Rear => (90.0, 0.0),
            Viewpoint::SouthWest => (-135.0, ISOMETRIC_TILT),
            Viewpoint::SouthEast => (-45.0, ISOMETRIC_TILT),
            Viewpoint::NorthEast => (45.0, ISOMETRIC_TILT),
            Viewpoint::NorthWest => (135.0, ISOMETRIC_TILT),
        };
        View {
            azimuth,
            elevation,
            roll: 0.0,
        }
    }

    /// Whether it is one of the six orthogonal views.
    pub fn is_orthogonal(self) -> bool {
        !matches!(
            self,
            Viewpoint::SouthWest
                | Viewpoint::SouthEast
                | Viewpoint::NorthEast
                | Viewpoint::NorthWest
        )
    }
}

/// The view a navigation cube region gives (P3D-009): the region is the direction it lies
/// in from the cube's centre, components in {−1, 0, 1}. Faces are the orthogonal views,
/// corners the isometric ones at the 60° tilt, edges look from their direction (vertical
/// edges horizontally, the others at 45°).
pub fn cube_view(region: [i8; 3]) -> Option<View> {
    let [x, y, z] = region;
    if region == [0, 0, 0] || region.iter().any(|c| c.abs() > 1) {
        return None;
    }
    if x == 0 && y == 0 {
        return Some(if z > 0 {
            Viewpoint::Top.view()
        } else {
            Viewpoint::Bottom.view()
        });
    }
    let azimuth = f64::from(y).atan2(f64::from(x)).to_degrees();
    let corner = x != 0 && y != 0;
    let elevation = match z {
        0 => 0.0,
        _ if corner => ISOMETRIC_TILT * f64::from(z),
        _ => 45.0 * f64::from(z),
    };
    Some(View {
        azimuth,
        elevation,
        roll: 0.0,
    })
}

/// The view a click on navigation cube `region` gives in the harness module (HPRJ-024): the
/// region's direction, turned about the view axis to the orientation closest to `current`
/// (for the top and bottom faces, the azimuth a multiple of 90° from the exact one nearest the
/// current azimuth; elsewhere, the roll the nearest multiple of 90° to the current roll).
/// Shift+click takes [`cube_view`] unchanged.
pub fn nearest_cube_view(current: View, region: [i8; 3]) -> Option<View> {
    let exact = cube_view(region)?;
    let nearest = |base: f64, now: f64| {
        (0..4)
            .map(|k| wrap(base + 90.0 * f64::from(k)))
            .min_by(|a, b| {
                wrap(a - now)
                    .abs()
                    .partial_cmp(&wrap(b - now).abs())
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .unwrap_or(base)
    };
    Some(if region[0] == 0 && region[1] == 0 {
        View {
            azimuth: nearest(exact.azimuth, current.azimuth),
            ..exact
        }
    } else {
        View {
            roll: nearest(0.0, current.roll),
            ..exact
        }
    })
}

/// The region of the navigation cube under a point (P3D-009): `p` in units of the cube's
/// half size from its centre on the screen, y down, seen in `view`; `None` beside the cube.
pub fn cube_region(view: View, p: (f64, f64)) -> Option<[i8; 3]> {
    let (right, up, forward) = basis(view);
    // The ray of an orthographic view: from far in front of the point, along the view.
    let origin = right * p.0 - up * p.1 - forward * 10.0;
    let t = ray_box(origin, forward, v3(-1.0, -1.0, -1.0), v3(1.0, 1.0, 1.0))?;
    let hit = origin + forward * t;
    let third = |c: f64| {
        if c > 1.0 / 3.0 {
            1
        } else if c < -1.0 / 3.0 {
            -1
        } else {
            0
        }
    };
    Some([third(hit.x), third(hit.y), third(hit.z)])
}

/// Everything a ray from `origin` along `dir` passes through among `boxes` (id, minimum,
/// maximum corner), nearest first (HPRJ-080: Alt+click lists every selectable object at the
/// spot).
pub fn pick_all<T: Copy>(origin: Vec3, dir: Vec3, boxes: &[(T, Vec3, Vec3)]) -> Vec<T> {
    let mut hits: Vec<(f64, T)> = boxes
        .iter()
        .filter_map(|(id, lo, hi)| ray_box(origin, dir, *lo, *hi).map(|t| (t, *id)))
        .collect();
    hits.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    hits.into_iter().map(|(_, id)| id).collect()
}

/// The camera's right, up and forward (view) directions in world coordinates.
pub fn basis(view: View) -> (Vec3, Vec3, Vec3) {
    let (a, e) = (view.azimuth.to_radians(), view.elevation.to_radians());
    let eye = v3(e.cos() * a.cos(), e.cos() * a.sin(), e.sin());
    let forward = -eye;
    let right = v3(-a.sin(), a.cos(), 0.0);
    let up = right.cross(forward);
    let r = view.roll.to_radians();
    (
        right * r.cos() + up * r.sin(),
        up * r.cos() - right * r.sin(),
        forward,
    )
}

/// The first parameter `t ≥ 0` at which the ray `origin + t·dir` meets the box `min..max`.
pub fn ray_box(origin: Vec3, dir: Vec3, min: Vec3, max: Vec3) -> Option<f64> {
    let mut t0 = f64::NEG_INFINITY;
    let mut t1 = f64::INFINITY;
    for (o, d, lo, hi) in [
        (origin.x, dir.x, min.x, max.x),
        (origin.y, dir.y, min.y, max.y),
        (origin.z, dir.z, min.z, max.z),
    ] {
        if d.abs() < 1e-12 {
            if o < lo || o > hi {
                return None;
            }
            continue;
        }
        let (a, b) = ((lo - o) / d, (hi - o) / d);
        t0 = t0.max(a.min(b));
        t1 = t1.min(a.max(b));
    }
    (t1 >= t0.max(0.0)).then_some(t0.max(0.0))
}

/// Degrees an orbit turns per pixel dragged.
pub const ORBIT_DEGREES_PER_PIXEL: f64 = 0.4;
/// The scale factor of one zoom step (P3D-008: the wheel zooms in steps).
pub const ZOOM_STEP: f64 = 1.25;

/// The orthographic camera (ADR-0118).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Camera {
    pub target: Vec3,
    pub view: View,
    /// Millimetres per pixel.
    pub scale: f64,
    /// The Y axis points up instead of Z (HDOC-064); the view's angles are about it.
    #[serde(default)]
    pub y_up: bool,
}

impl Default for Camera {
    fn default() -> Self {
        Camera {
            target: Vec3::default(),
            view: Viewpoint::SouthWest.view(),
            scale: 1.0,
            y_up: false,
        }
    }
}

impl Camera {
    /// The camera's right, up and forward directions in world coordinates.
    pub fn basis(&self) -> (Vec3, Vec3, Vec3) {
        let (r, u, f) = basis(self.view);
        if !self.y_up {
            return (r, u, f);
        }
        // The axes in turn, so the scene stays right-handed: Y takes the place of Z, Z that
        // of X and X that of Y.
        let turned = |d: Vec3| v3(d.y, d.z, d.x);
        (turned(r), turned(u), turned(f))
    }

    /// Orbits by a drag of `(dx, dy)` pixels: azimuth with the horizontal drag, elevation
    /// with the vertical one, clamped to straight down or up.
    pub fn orbit(&mut self, dx: f64, dy: f64) {
        self.view.azimuth = wrap(self.view.azimuth - dx * ORBIT_DEGREES_PER_PIXEL);
        self.view.elevation =
            (self.view.elevation + dy * ORBIT_DEGREES_PER_PIXEL).clamp(-90.0, 90.0);
    }

    /// [`Camera::orbit`] about `pivot` instead of the target: it stays where it is on the
    /// screen (HLIB-041: an object under the pointer).
    pub fn orbit_about(&mut self, pivot: Vec3, dx: f64, dy: f64) {
        let (x, y) = self.to_screen(pivot);
        self.orbit(dx, dy);
        let (right, up, _) = self.basis();
        let (nx, ny) = self.to_screen(pivot);
        self.target = self.target + right * ((nx - x) * self.scale) - up * ((ny - y) * self.scale);
    }

    /// Turns the scene about `pivot` by the vector `turn`, whose length is the angle in
    /// radians, about the axes to the right, up and towards the viewer (HLIB-047). Unlike
    /// [`Camera::orbit`] it also tilts the horizon. The pivot stays where it is on the screen.
    pub fn turn_about(&mut self, pivot: Vec3, turn: [f64; 3]) {
        let angle = v3(turn[0], turn[1], turn[2]).length();
        if angle == 0.0 {
            return;
        }
        let (x, y) = self.to_screen(pivot);
        let (right, up, forward) = self.basis();
        let axis = (right * turn[0] + up * turn[1] - forward * turn[2]) * (1.0 / angle);
        // The scene turns one way, so the camera turns the other.
        let q = Quat::axis_angle(axis, -angle.to_degrees());
        let (right, up, forward) = (q.rotate(right), q.rotate(up), q.rotate(forward));
        self.look(right, forward);
        let (nx, ny) = self.to_screen(pivot);
        self.target = self.target + right * ((nx - x) * self.scale) - up * ((ny - y) * self.scale);
    }

    /// Sets the view's angles so that [`Camera::basis`] gives these directions.
    fn look(&mut self, right: Vec3, forward: Vec3) {
        // With Y up the angles are about it.
        let own = |d: Vec3| if self.y_up { v3(d.z, d.x, d.y) } else { d };
        let (right, forward) = (own(right), own(forward));
        let mut view = View {
            elevation: (-forward.z).clamp(-1.0, 1.0).asin().to_degrees(),
            roll: 0.0,
            ..self.view
        };
        // Straight from above or below any azimuth will do: the roll makes up for it.
        if forward.x.hypot(forward.y) > 1e-9 {
            view.azimuth = wrap((-forward.y).atan2(-forward.x).to_degrees());
        }
        let (level, up, _) = basis(view);
        view.roll = wrap(right.dot(up).atan2(right.dot(level)).to_degrees());
        self.view = view;
    }

    /// The screen rectangle between `a` and `b` (pixels from the centre) fills a viewport of
    /// `size` pixels (Zoom to area).
    pub fn zoom_area(&mut self, a: (f64, f64), b: (f64, f64), size: (f64, f64)) {
        let (w, h) = ((b.0 - a.0).abs(), (b.1 - a.1).abs());
        if w < 1.0 || h < 1.0 {
            return;
        }
        let (right, up, _) = self.basis();
        let c = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        self.target = self.target + right * (c.0 * self.scale) - up * (c.1 * self.scale);
        self.scale = (self.scale * (w / size.0.max(1.0)).max(h / size.1.max(1.0))).max(1e-4);
    }

    /// Pans by a drag of `(dx, dy)` pixels: the scene follows the cursor.
    pub fn pan(&mut self, dx: f64, dy: f64) {
        let (right, up, _) = self.basis();
        self.target = self.target - right * (dx * self.scale) + up * (dy * self.scale);
    }

    /// Zooms by `steps` wheel notches (positive in) keeping the point under `cursor` (pixels
    /// from the centre) where it is.
    pub fn zoom_at(&mut self, cursor: (f64, f64), steps: f64) {
        let (right, up, _) = self.basis();
        let under = self.target + right * (cursor.0 * self.scale) - up * (cursor.1 * self.scale);
        self.scale = (self.scale / ZOOM_STEP.powf(steps)).clamp(1e-4, 1e5);
        self.target = under - right * (cursor.0 * self.scale) + up * (cursor.1 * self.scale);
    }

    /// Zoom in / Zoom out (P3D-008): about the coordinate origin.
    pub fn zoom_origin(&mut self, steps: f64) {
        let p = self.to_screen(Vec3::default());
        self.zoom_at(p, steps);
    }

    /// Where world point `p` lies on the screen, in pixels from the centre, y down.
    pub fn to_screen(&self, p: Vec3) -> (f64, f64) {
        let (right, up, _) = self.basis();
        let d = p - self.target;
        (d.dot(right) / self.scale, -d.dot(up) / self.scale)
    }

    /// The picking ray through screen point `p` (pixels from the centre): its origin far in
    /// front of the scene and its direction, the view's.
    pub fn ray(&self, p: (f64, f64), depth: f64) -> (Vec3, Vec3) {
        let (right, up, forward) = self.basis();
        let origin =
            self.target + right * (p.0 * self.scale) - up * (p.1 * self.scale) - forward * depth;
        (origin, forward)
    }

    /// Fits the box `min..max` into a viewport of `size` pixels, keeping the view.
    pub fn fit(&mut self, min: Vec3, max: Vec3, size: (f64, f64)) {
        let (right, up, _) = self.basis();
        self.target = (min + max) * 0.5;
        let corners = [
            v3(min.x, min.y, min.z),
            v3(max.x, min.y, min.z),
            v3(min.x, max.y, min.z),
            v3(max.x, max.y, min.z),
            v3(min.x, min.y, max.z),
            v3(max.x, min.y, max.z),
            v3(min.x, max.y, max.z),
            v3(max.x, max.y, max.z),
        ];
        let (mut w, mut h) = (0.0f64, 0.0f64);
        for c in corners {
            let d = c - self.target;
            w = w.max(d.dot(right).abs());
            h = h.max(d.dot(up).abs());
        }
        let margin = 1.2;
        self.scale = (2.0 * w * margin / size.0.max(1.0))
            .max(2.0 * h * margin / size.1.max(1.0))
            .max(1e-4);
    }

    /// The matrix taking world points to clip space for a viewport of `size` pixels, with
    /// depth from 0 (near) to 1 (far) over ±`depth` mm about the target; column-major, as
    /// WGSL reads it.
    pub fn clip_matrix(&self, size: (f64, f64), depth: f64) -> [[f32; 4]; 4] {
        let (right, up, forward) = self.basis();
        let sx = 2.0 / (size.0.max(1.0) * self.scale);
        let sy = 2.0 / (size.1.max(1.0) * self.scale);
        let sz = 0.5 / depth.max(1e-6);
        let t = self.target;
        // Rows of the 3×4 transform, then the homogeneous row.
        let rows = [
            [right.x * sx, right.y * sx, right.z * sx, -t.dot(right) * sx],
            [up.x * sy, up.y * sy, up.z * sy, -t.dot(up) * sy],
            [
                forward.x * sz,
                forward.y * sz,
                forward.z * sz,
                0.5 - t.dot(forward) * sz,
            ],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let mut cols = [[0.0f32; 4]; 4];
        for (c, col) in cols.iter_mut().enumerate() {
            for (r, row) in rows.iter().enumerate() {
                col[r] = row[c] as f32;
            }
        }
        cols
    }
}

/// An angle in (−180, 180].
pub fn wrap(deg: f64) -> f64 {
    let d = deg.rem_euclid(360.0);
    if d > 180.0 { d - 360.0 } else { d }
}

/// How long a viewpoint change animates (P3D-008), in seconds.
pub const ANIMATION_SECONDS: f64 = 0.4;

/// A running change of view (P3D-008): azimuth the shorter way round.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Animation {
    pub from: View,
    pub to: View,
    /// Seconds elapsed.
    pub t: f64,
}

impl Animation {
    pub fn new(from: View, to: View) -> Animation {
        Animation { from, to, t: 0.0 }
    }

    /// Advances by `dt` seconds; the view now, and whether it has arrived.
    pub fn step(&mut self, dt: f64) -> (View, bool) {
        self.t = (self.t + dt).min(ANIMATION_SECONDS);
        let k = self.t / ANIMATION_SECONDS;
        // Smoothstep: starts and ends gently.
        let k = k * k * (3.0 - 2.0 * k);
        let lerp = |a: f64, b: f64| a + (b - a) * k;
        let da = wrap(self.to.azimuth - self.from.azimuth);
        let done = self.t >= ANIMATION_SECONDS;
        let view = if done {
            self.to
        } else {
            View {
                azimuth: wrap(self.from.azimuth + da * k),
                elevation: lerp(self.from.elevation, self.to.elevation),
                roll: lerp(self.from.roll, self.to.roll),
            }
        };
        (view, done)
    }
}

/// The view after one of the navigation cube's 90° buttons (P3D-009): `roll` turns about the
/// view axis (clockwise for positive quarter turns), `tilt` about the screen's horizontal
/// (up for positive), `turn` about the vertical Z (left for positive).
pub fn quarter_turn(view: View, roll: i32, tilt: i32, turn: i32) -> View {
    View {
        azimuth: wrap(view.azimuth + 90.0 * f64::from(turn)),
        elevation: (view.elevation + 90.0 * f64::from(tilt)).clamp(-90.0, 90.0),
        roll: wrap(view.roll + 90.0 * f64::from(roll)),
    }
}

/// A triangle mesh in world coordinates (ADR-0118): what a viewport draws, one colour per
/// mesh or one per vertex, or a material taking light by itself.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Mesh {
    pub positions: Vec<Vec3>,
    /// Counter-clockwise seen from outside.
    pub triangles: Vec<[u32; 3]>,
    /// RGBA, 0..1.
    pub color: [f32; 4],
    /// Per vertex, aligned with `positions`; empty: every vertex is `color`.
    pub vertex_colors: Vec<[f32; 4]>,
    /// The material (ADR-0287) its faces are drawn in; `color` then gives the alpha, and
    /// the colour where materials are not drawn.
    pub surface: Option<crate::texture::Surface>,
}

/// Two directions across `polyline` at each of its points, square to it and to each other,
/// turning no more along the way than its bends make them.
pub fn frames(polyline: &[Vec3]) -> Vec<(Vec3, Vec3)> {
    let Some(last) = polyline.len().checked_sub(1).filter(|k| *k > 0) else {
        return Vec::new();
    };
    let tangent = |k: usize| {
        let a = polyline[k.saturating_sub(1)];
        let b = polyline[(k + 1).min(last)];
        (b - a).normalized()
    };
    // A first normal: any direction not along the first tangent.
    let t0 = tangent(0);
    let seed = if t0.z.abs() < 0.9 {
        v3(0.0, 0.0, 1.0)
    } else {
        v3(1.0, 0.0, 0.0)
    };
    let mut normal = t0.cross(seed).normalized();
    (0..=last)
        .map(|k| {
            let t = tangent(k);
            // Project the previous normal off the new tangent.
            let projected = normal - t * normal.dot(t);
            if projected.length() > 1e-9 {
                normal = projected.normalized();
            }
            (normal, t.cross(normal))
        })
        .collect()
}

/// To the right and up at each point of `polyline`, seen along it, kept upright by `up`.
pub fn uprights(polyline: &[Vec3], up: Vec3) -> Vec<(Vec3, Vec3)> {
    let up = up.normalized();
    (0..polyline.len())
        .map(|k| {
            let next = polyline[(k + 1).min(polyline.len() - 1)];
            let t = (next - polyline[k.saturating_sub(1)]).normalized();
            let mut side = t.cross(up);
            if side.length() < 1e-9 {
                // Running along up (a vertical stretch): any side across it.
                side = t.cross(if t.z.abs() < 0.9 {
                    v3(0.0, 0.0, 1.0)
                } else {
                    v3(1.0, 0.0, 0.0)
                });
            }
            let side = side.normalized();
            (side, side.cross(t).normalized())
        })
        .collect()
}

/// Closed `contour` without the points that lie on the line between their neighbours: a flat
/// face made of many triangles is cut into as many pieces.
fn straightened(contour: Vec<crate::Point>) -> Vec<crate::Point> {
    let n = contour.len();
    let keep = |k: usize| {
        let (a, b, c) = (contour[(k + n - 1) % n], contour[k], contour[(k + 1) % n]);
        let (d, e) = (b - a, c - b);
        d.cross(e).abs() > 1e-9 * d.length() * e.length() || d.dot(e) < 0.0
    };
    (0..n).filter(|k| keep(*k)).map(|k| contour[k]).collect()
}

impl Mesh {
    /// The part of the mesh on the near side of a cutting plane (HPRJ-069): where
    /// `normal · p <= offset`. Triangles across the plane are cut along it; vertex colours
    /// are interpolated with the positions. The cut leaves the mesh open; [`Mesh::cap`]
    /// closes it.
    pub fn clipped(&self, normal: Vec3, offset: f64) -> Mesh {
        let side = |p: Vec3| normal.dot(p) - offset;
        let coloured = self.vertex_colors.len() == self.positions.len();
        let mut out = Mesh {
            positions: Vec::new(),
            triangles: Vec::new(),
            color: self.color,
            vertex_colors: Vec::new(),
            surface: self.surface.clone(),
        };
        for t in &self.triangles {
            let corners: Vec<(Vec3, [f32; 4])> = t
                .iter()
                .map(|i| {
                    let k = *i as usize;
                    let c = if coloured {
                        self.vertex_colors[k]
                    } else {
                        self.color
                    };
                    (self.positions[k], c)
                })
                .collect();
            // Sutherland–Hodgman against one plane: the kept polygon, then a fan.
            let mut kept: Vec<(Vec3, [f32; 4])> = Vec::new();
            for k in 0..3 {
                let (a, ca) = corners[k];
                let (b, cb) = corners[(k + 1) % 3];
                let (da, db) = (side(a), side(b));
                if da <= 0.0 {
                    kept.push((a, ca));
                }
                if (da <= 0.0) != (db <= 0.0) {
                    let f = da / (da - db);
                    let c: [f32; 4] = std::array::from_fn(|i| ca[i] + (cb[i] - ca[i]) * f as f32);
                    kept.push((a + (b - a) * f, c));
                }
            }
            if kept.len() < 3 {
                continue;
            }
            let base = out.positions.len() as u32;
            for (p, c) in &kept {
                out.positions.push(*p);
                if coloured {
                    out.vertex_colors.push(*c);
                }
            }
            for k in 1..kept.len() as u32 - 1 {
                out.triangles.push([base, base + k, base + k + 1]);
            }
        }
        out
    }

    /// What closes [`Mesh::clipped`] by the same plane: the mesh's section with it, facing
    /// away from the part that is kept. A section that does not close, of a mesh that is
    /// open itself, stays open.
    pub fn cap(&self, normal: Vec3, offset: f64) -> Mesh {
        /// Cut points closer than this, mm, are one.
        const WELD: f64 = 1e-4;
        type Key = [i64; 3];
        let side = |p: Vec3| normal.dot(p) - offset;
        let key = |p: Vec3| [p.x, p.y, p.z].map(|c| (c / WELD).round() as i64);
        let mut points: std::collections::BTreeMap<Key, Vec3> = Default::default();
        // The section's edges. One met twice lies between two triangles in the plane.
        let mut edges: std::collections::BTreeSet<(Key, Key)> = Default::default();
        for t in &self.triangles {
            let p = t.map(|k| self.positions[k as usize]);
            let mut ends = Vec::with_capacity(2);
            for k in 0..3 {
                let (a, b) = (p[k], p[(k + 1) % 3]);
                let (da, db) = (side(a), side(b));
                if (da <= 0.0) != (db <= 0.0) {
                    let at = a + (b - a) * (da / (da - db));
                    points.entry(key(at)).or_insert(at);
                    ends.push(key(at));
                }
            }
            if let [a, b] = ends[..]
                && a != b
            {
                let edge = (a.min(b), a.max(b));
                if !edges.remove(&edge) {
                    edges.insert(edge);
                }
            }
        }
        let mut next: std::collections::BTreeMap<Key, Vec<Key>> = Default::default();
        for (a, b) in edges {
            next.entry(a).or_default().push(b);
            next.entry(b).or_default().push(a);
        }
        let n = normal.normalized();
        let u = n
            .cross(if n.z.abs() < 0.9 {
                v3(0.0, 0.0, 1.0)
            } else {
                v3(1.0, 0.0, 0.0)
            })
            .normalized();
        let v = n.cross(u);
        let mut contours = Vec::new();
        while let Some(start) = next.iter().find(|(_, to)| !to.is_empty()).map(|(k, _)| *k) {
            let (mut at, mut round) = (start, Vec::new());
            while let Some(to) = next.get_mut(&at).and_then(Vec::pop) {
                if let Some(back) = next.get_mut(&to)
                    && let Some(k) = back.iter().position(|x| *x == at)
                {
                    back.swap_remove(k);
                }
                let p = points[&at];
                round.push(crate::pt(p.dot(u), p.dot(v)));
                at = to;
            }
            if at == start {
                contours.push(straightened(round));
            }
        }
        contours.retain(|c| c.len() > 2);
        let mut out = Mesh {
            positions: Vec::new(),
            triangles: Vec::new(),
            color: self.color,
            vertex_colors: Vec::new(),
            surface: None,
        };
        for (outer, holes) in crate::fill::regions(&contours) {
            let walk = crate::fill::with_holes(outer, &holes);
            let base = out.positions.len() as u32;
            let lift = |p: &crate::Point| u * p.x + v * p.y + n * (offset / normal.length());
            out.positions.extend(walk.iter().map(lift));
            let flat = crate::fill::triangulate(&walk);
            out.triangles
                .extend(flat.iter().map(|t| t.map(|k| base + k as u32)));
        }
        out
    }

    /// The box `min..max`, each face its own two triangles.
    pub fn cuboid(min: Vec3, max: Vec3, color: [f32; 4]) -> Mesh {
        let c = |x: bool, y: bool, z: bool| {
            v3(
                if x { max.x } else { min.x },
                if y { max.y } else { min.y },
                if z { max.z } else { min.z },
            )
        };
        // Each face's corners counter-clockwise seen from outside.
        let faces = [
            [
                c(false, false, false),
                c(false, true, false),
                c(true, true, false),
                c(true, false, false),
            ],
            [
                c(false, false, true),
                c(true, false, true),
                c(true, true, true),
                c(false, true, true),
            ],
            [
                c(false, false, false),
                c(true, false, false),
                c(true, false, true),
                c(false, false, true),
            ],
            [
                c(false, true, false),
                c(false, true, true),
                c(true, true, true),
                c(true, true, false),
            ],
            [
                c(false, false, false),
                c(false, false, true),
                c(false, true, true),
                c(false, true, false),
            ],
            [
                c(true, false, false),
                c(true, true, false),
                c(true, true, true),
                c(true, false, true),
            ],
        ];
        let mut m = Mesh {
            color,
            ..Default::default()
        };
        for f in faces {
            let base = m.positions.len() as u32;
            m.positions.extend(f);
            m.triangles.push([base, base + 1, base + 2]);
            m.triangles.push([base, base + 2, base + 3]);
        }
        m
    }

    /// Its bounding box, if it has points.
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        let first = *self.positions.first()?;
        Some(self.positions.iter().fold((first, first), |(lo, hi), p| {
            (
                v3(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z)),
                v3(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z)),
            )
        }))
    }

    /// The outward normal of triangle `t`.
    pub fn normal(&self, t: [u32; 3]) -> Vec3 {
        let [a, b, c] = t.map(|i| self.positions[i as usize]);
        (b - a).cross(c - a).normalized()
    }

    /// A tube of `radius` along `polyline` with `sides` faces round (HWS-023: paths are drawn
    /// with their diameter). Each ring's frame is carried from the previous one, so the tube
    /// does not twist along a smooth curve.
    pub fn tube(polyline: &[Vec3], radius: f64, sides: usize, color: [f32; 4]) -> Mesh {
        let mut m = Mesh {
            color,
            ..Mesh::default()
        };
        let n = polyline.len();
        if n < 2 || sides < 3 {
            return m;
        }
        for (p, (normal, binormal)) in polyline.iter().zip(frames(polyline)) {
            for s in 0..sides {
                let a = std::f64::consts::TAU * s as f64 / sides as f64;
                m.positions
                    .push(*p + (normal * a.cos() + binormal * a.sin()) * radius);
            }
        }
        let ring = |k: usize, s: usize| (k * sides + s % sides) as u32;
        for k in 0..n - 1 {
            for s in 0..sides {
                m.triangles
                    .push([ring(k, s), ring(k, s + 1), ring(k + 1, s + 1)]);
                m.triangles
                    .push([ring(k, s), ring(k + 1, s + 1), ring(k + 1, s)]);
            }
        }
        m
    }

    /// A box section `width` by `height` swept along `polyline`, which runs along the
    /// middle of its bottom face, the top facing `up` (HWS-026: cable trays). Each section
    /// lies across its point's tangent, kept upright by `up`.
    pub fn channel(polyline: &[Vec3], width: f64, height: f64, up: Vec3, color: [f32; 4]) -> Mesh {
        let mut m = Mesh {
            color,
            ..Mesh::default()
        };
        let n = polyline.len();
        let up = up.normalized();
        if n < 2 || up.length() < 1e-9 {
            return m;
        }
        for (p, (side, lift)) in polyline.iter().zip(uprights(polyline, up)) {
            let (p, side, lift) = (*p, side * (width / 2.0), lift * height);
            // Bottom left, bottom right, top right, top left, seen along the tangent.
            m.positions
                .extend([p - side, p + side, p + side + lift, p - side + lift]);
        }
        let c = |k: usize, s: usize| (k * 4 + s % 4) as u32;
        for k in 0..n - 1 {
            for s in 0..4 {
                m.triangles.push([c(k, s), c(k + 1, s), c(k + 1, s + 1)]);
                m.triangles.push([c(k, s), c(k + 1, s + 1), c(k, s + 1)]);
            }
        }
        m
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_channel_has_its_width_and_height_above_its_line() {
        let line = [v3(0.0, 0.0, 0.0), v3(100.0, 0.0, 0.0)];
        let m = Mesh::channel(&line, 40.0, 20.0, v3(0.0, 0.0, 1.0), [1.0; 4]);
        assert_eq!(m.positions.len(), 8);
        assert_eq!(m.triangles.len(), 8);
        let (lo, hi) = m.bounds().unwrap();
        assert_eq!((lo.y, hi.y, lo.z, hi.z), (-20.0, 20.0, 0.0, 20.0));
        // Outward: the bottom face's normal points down.
        let bottom = m
            .triangles
            .iter()
            .find(|t| t.iter().all(|i| m.positions[*i as usize].z == 0.0))
            .unwrap();
        assert!(m.normal(*bottom).z < 0.0);
    }

    #[test]
    fn a_tube_keeps_its_radius_round_the_polyline() {
        let line = [v3(0.0, 0.0, 0.0), v3(10.0, 0.0, 0.0), v3(10.0, 10.0, 0.0)];
        let m = Mesh::tube(&line, 2.0, 8, [1.0; 4]);
        assert_eq!(m.positions.len(), 24);
        assert_eq!(m.triangles.len(), 2 * 2 * 8);
        // The first ring lies 2 from the start, in the plane across the first leg.
        for p in &m.positions[..8] {
            assert!((p.length() - 2.0).abs() < 1e-9);
            assert!(p.x.abs() < 1e-9);
        }
        assert!(
            Mesh::tube(&line[..1], 2.0, 8, [1.0; 4])
                .positions
                .is_empty()
        );
    }

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-9
    }

    #[test]
    fn the_viewpoints_look_from_where_they_say() {
        // P3D-008: top looks down with north up; front looks north from the south; the
        // isometric views look from their compass direction tilted 60° down.
        let (r, u, f) = basis(Viewpoint::Top.view());
        assert!(close(f, v3(0.0, 0.0, -1.0)) && close(u, v3(0.0, 1.0, 0.0)));
        assert!(close(r, v3(1.0, 0.0, 0.0)));
        let (r, u, f) = basis(Viewpoint::Front.view());
        assert!(close(f, v3(0.0, 1.0, 0.0)) && close(u, v3(0.0, 0.0, 1.0)));
        assert!(close(r, v3(1.0, 0.0, 0.0)));
        let (_, u, f) = basis(Viewpoint::NorthWest.view());
        assert!(
            f.x > 0.0 && f.y < 0.0 && f.z < 0.0,
            "looking south-east and down"
        );
        assert!((f.z + ISOMETRIC_TILT.to_radians().sin()).abs() < 1e-9);
        assert!(u.z > 0.0, "Z stays up");
        for v in Viewpoint::ALL {
            assert_eq!(Viewpoint::from_code(v.code()), Some(v));
        }
    }

    #[test]
    fn a_box_is_orbited_panned_and_zoomed() {
        // T8.1 AC: orbiting turns the view, panning moves the scene with the cursor,
        // zooming keeps the point under the cursor.
        let mut c = Camera::default();
        c.fit(v3(0.0, 0.0, 0.0), v3(100.0, 50.0, 80.0), (800.0, 600.0));
        let corner = v3(100.0, 50.0, 80.0);
        let before = c.to_screen(corner);
        c.pan(30.0, -20.0);
        let after = c.to_screen(corner);
        assert!((after.0 - before.0 - 30.0).abs() < 1e-6);
        assert!((after.1 - before.1 + 20.0).abs() < 1e-6);
        let cursor = (120.0, -40.0);
        let (o, d) = c.ray(cursor, 1000.0);
        let under = o + d * 1000.0;
        c.zoom_at(cursor, 2.0);
        let p = c.to_screen(under);
        assert!((p.0 - cursor.0).abs() < 1e-6 && (p.1 - cursor.1).abs() < 1e-6);
        let az = c.view.azimuth;
        c.orbit(100.0, 0.0);
        assert!((wrap(c.view.azimuth - az) + 40.0).abs() < 1e-9);
        c.orbit(0.0, 1000.0);
        assert_eq!(c.view.elevation, 90.0, "clamped straight down");
        // Zoom out about the origin keeps the origin where it is.
        let o = c.to_screen(Vec3::default());
        c.zoom_origin(-1.0);
        let o2 = c.to_screen(Vec3::default());
        assert!((o.0 - o2.0).abs() < 1e-6 && (o.1 - o2.1).abs() < 1e-6);
    }

    #[test]
    fn animating_reaches_the_same_camera_as_jumping() {
        // P3D-008 AC: NW isometric with and without animation.
        let from = Viewpoint::SouthEast.view();
        let to = Viewpoint::NorthWest.view();
        let mut a = Animation::new(from, to);
        let mut last = from;
        let mut n = 0;
        loop {
            let (v, done) = a.step(1.0 / 60.0);
            // The shorter way round: never more than 180° in total.
            assert!(wrap(v.azimuth - last.azimuth).abs() < 20.0);
            last = v;
            n += 1;
            if done {
                break;
            }
        }
        assert_eq!(last, to);
        assert!(n > 1, "it took several frames");
    }

    #[test]
    fn the_cube_has_26_regions_and_a_corner_is_isometric() {
        // P3D-009: 6 orthogonal and 20 isometric views; a corner gives an isometric view.
        let mut views = 0;
        for x in -1..=1 {
            for y in -1..=1 {
                for z in -1..=1 {
                    if let Some(v) = cube_view([x, y, z]) {
                        views += 1;
                        let (_, _, f) = basis(v);
                        let d = v3(f64::from(x), f64::from(y), f64::from(z)).normalized();
                        // Looking toward the centre from the region's side.
                        assert!(f.dot(d) < 0.0, "{x} {y} {z}");
                    }
                }
            }
        }
        assert_eq!(views, 26);
        assert_eq!(cube_view([-1, 1, 1]), Some(Viewpoint::NorthWest.view()));
        assert_eq!(cube_view([0, 0, 1]), Some(Viewpoint::Top.view()));
        // Hitting the cube seen from SW: its centre is the corner nearest the eye.
        let v = Viewpoint::SouthWest.view();
        assert_eq!(cube_region(v, (0.0, 0.0)), Some([-1, -1, 1]));
        // Beside the cube nothing is hit.
        assert_eq!(cube_region(v, (5.0, 5.0)), None);
        // From the front, the face's middle is the front view, its top edge an edge view.
        let f = Viewpoint::Front.view();
        assert_eq!(cube_region(f, (0.0, 0.0)), Some([0, -1, 0]));
        assert_eq!(cube_region(f, (0.0, -0.9)), Some([0, -1, 1]));
    }

    #[test]
    fn quarter_turns_and_the_clip_matrix() {
        // P3D-009: the triangles turn the orthogonal view by 90°.
        let front = Viewpoint::Front.view();
        let up = quarter_turn(front, 0, 1, 0);
        assert_eq!(up.elevation, 90.0);
        let side = quarter_turn(front, 0, 0, 1);
        assert_eq!(side.azimuth, 0.0, "front turned left is the right view");
        let rolled = quarter_turn(front, 1, 0, 0);
        let (r, _, _) = basis(rolled);
        assert!(close(r, v3(0.0, 0.0, 1.0)), "{r:?}");
        // The target lands at the viewport's centre at mid depth.
        let c = Camera {
            target: v3(10.0, 20.0, 30.0),
            ..Default::default()
        };
        let m = c.clip_matrix((800.0, 600.0), 500.0);
        let apply = |p: Vec3| -> [f64; 3] {
            let mut out = [0.0; 3];
            for (r, o) in out.iter_mut().enumerate() {
                *o = f64::from(m[0][r]) * p.x
                    + f64::from(m[1][r]) * p.y
                    + f64::from(m[2][r]) * p.z
                    + f64::from(m[3][r]);
            }
            out
        };
        let t = apply(c.target);
        assert!(t[0].abs() < 1e-5 && t[1].abs() < 1e-5 && (t[2] - 0.5).abs() < 1e-5);
        // A point 100 px to the right is at x = 100 / 400 in clip space.
        let (r, _, _) = basis(c.view);
        let p = apply(c.target + r * (100.0 * c.scale));
        assert!((p[0] - 0.25).abs() < 1e-5);
    }

    #[test]
    fn a_cuboid_faces_outward() {
        let m = Mesh::cuboid(v3(0.0, 0.0, 0.0), v3(2.0, 3.0, 4.0), [1.0; 4]);
        assert_eq!(m.triangles.len(), 12);
        let centre = v3(1.0, 1.5, 2.0);
        for t in &m.triangles {
            let p = m.positions[t[0] as usize];
            assert!(m.normal(*t).dot(p - centre) > 0.0, "{t:?}");
        }
        assert_eq!(m.bounds(), Some((v3(0.0, 0.0, 0.0), v3(2.0, 3.0, 4.0))));
    }

    #[test]
    fn a_ray_meets_a_box() {
        let hit = ray_box(
            v3(-10.0, 0.5, 0.5),
            v3(1.0, 0.0, 0.0),
            v3(0.0, 0.0, 0.0),
            v3(1.0, 1.0, 1.0),
        );
        assert_eq!(hit, Some(10.0));
        assert_eq!(
            ray_box(
                v3(-10.0, 5.0, 0.5),
                v3(1.0, 0.0, 0.0),
                v3(0.0, 0.0, 0.0),
                v3(1.0, 1.0, 1.0)
            ),
            None
        );
    }

    #[test]
    fn the_cube_gives_the_nearest_view_and_shift_the_exact_one() {
        // HPRJ-024 AC: the top face gives a top-aligned camera turned to the nearest quarter;
        // Shift gives the exact top view.
        let exact = cube_view([0, 0, 1]).unwrap();
        let current = View {
            azimuth: wrap(exact.azimuth + 100.0),
            elevation: 20.0,
            roll: 0.0,
        };
        let near = nearest_cube_view(current, [0, 0, 1]).unwrap();
        assert_eq!(near.elevation, exact.elevation);
        assert!((wrap(near.azimuth - exact.azimuth) - 90.0).abs() < 1e-9);
        // A side face keeps the nearest roll.
        let rolled = View {
            roll: 80.0,
            ..current
        };
        let side = nearest_cube_view(rolled, [1, 0, 0]).unwrap();
        assert!((side.roll - 90.0).abs() < 1e-9);
        assert_eq!(side.azimuth, cube_view([1, 0, 0]).unwrap().azimuth);
        assert!(nearest_cube_view(current, [0, 0, 0]).is_none());
    }

    #[test]
    fn a_ray_lists_every_box_it_passes_nearest_first() {
        // HPRJ-080 AC: overlapping objects are all listed, the hidden one behind too.
        let boxes = [
            (1, v3(0.0, 0.0, 10.0), v3(1.0, 1.0, 11.0)),
            (2, v3(0.0, 0.0, 20.0), v3(1.0, 1.0, 21.0)),
            (3, v3(5.0, 5.0, 0.0), v3(6.0, 6.0, 1.0)),
        ];
        let hits = pick_all(v3(0.5, 0.5, 100.0), v3(0.0, 0.0, -1.0), &boxes);
        assert_eq!(hits, vec![2, 1]);
    }

    #[test]
    fn a_cut_keeps_the_near_side_and_cuts_triangles_across_the_plane() {
        // HPRJ-069: a cube cut by x <= 0.25 of 0..1 keeps a quarter of its volume's box.
        let m = Mesh::cuboid(v3(0.0, 0.0, 0.0), v3(1.0, 1.0, 1.0), [1.0; 4]);
        let cut = m.clipped(v3(1.0, 0.0, 0.0), 0.25);
        assert!(!cut.triangles.is_empty());
        assert!(cut.positions.iter().all(|p| p.x <= 0.25 + 1e-9));
        assert!(cut.positions.iter().any(|p| (p.x - 0.25).abs() < 1e-9));
        assert_eq!(
            m.clipped(v3(1.0, 0.0, 0.0), 5.0).triangles.len(),
            m.triangles.len()
        );
        assert!(m.clipped(v3(1.0, 0.0, 0.0), -1.0).triangles.is_empty());
    }

    #[test]
    fn a_cut_is_closed_by_the_section_with_its_holes() {
        // HPRJ-069: a square tube 10 x 10 with a 6 x 6 bore, cut across.
        use crate::pt;
        let square = |r: f64| vec![pt(-r, -r), pt(r, -r), pt(r, r), pt(-r, r)];
        let tube = crate::model3d::Model::extrusion(&[square(5.0), square(3.0)], 40.0);
        let tube = Mesh {
            positions: tube.positions,
            triangles: tube.triangles,
            color: [1.0; 4],
            vertex_colors: Vec::new(),
            surface: None,
        };
        let area = |m: &Mesh, n: Vec3| -> f64 {
            let corner = |k: u32| m.positions[k as usize];
            m.triangles
                .iter()
                .map(|t| {
                    let [a, b, c] = t.map(corner);
                    (b - a).cross(c - a).dot(n) / 2.0
                })
                .sum()
        };
        let x = v3(1.0, 0.0, 0.0);
        let cap = tube.cap(x, 12.5);
        assert!((area(&cap, x) - 64.0).abs() < 1e-6, "{}", area(&cap, x));
        assert!(cap.positions.iter().all(|p| (p.x - 12.5).abs() < 1e-9));
        // Along the tube two walls are left, and beside it nothing.
        let y = v3(0.0, 2.0, 0.0);
        assert!((area(&tube.cap(y, 0.0), v3(0.0, 1.0, 0.0)) - 160.0).abs() < 1e-6);
        assert!(tube.cap(x, 50.0).triangles.is_empty());
    }

    #[test]
    fn orbiting_about_a_point_keeps_it_in_place_and_an_area_fills_the_view() {
        let mut c = Camera::default();
        let p = v3(40.0, -20.0, 10.0);
        let was = c.to_screen(p);
        c.orbit_about(p, 35.0, -12.0);
        let now = c.to_screen(p);
        assert!((was.0 - now.0).abs() < 1e-9 && (was.1 - now.1).abs() < 1e-9);
        assert!(c.target != Vec3::default());
        let mut c = Camera::default();
        let (a, _) = c.ray((100.0, 50.0), 0.0);
        c.zoom_area((100.0, 50.0), (200.0, 100.0), (800.0, 400.0));
        // The area's corner is the view's corner now.
        let at = c.to_screen(a);
        assert!(
            (at.0 + 400.0).abs() < 1e-6 && (at.1 + 200.0).abs() < 1e-6,
            "{at:?}"
        );
        let before = c;
        c.zoom_area((0.0, 0.0), (0.0, 0.0), (800.0, 400.0));
        assert_eq!(c, before);
    }

    #[test]
    fn a_3d_mouse_turns_the_scene_about_the_screen_axes_in_place() {
        // HLIB-047.
        for y_up in [false, true] {
            for start in Viewpoint::ALL {
                let mut c = Camera {
                    view: start.view(),
                    y_up,
                    ..Default::default()
                };
                let pivot = v3(40.0, -20.0, 10.0);
                let (right, up, forward) = c.basis();
                let was = c.to_screen(pivot);
                let ends = [right, up, -forward].map(|d| pivot + d * 10.0);
                // A quarter about the axis up: what was near the viewer goes to the right.
                for _ in 0..90 {
                    c.turn_about(pivot, [0.0, 1f64.to_radians(), 0.0]);
                }
                let at = ends.map(|p| {
                    let (x, y) = c.to_screen(p);
                    ((x - was.0).round(), (y - was.1).round())
                });
                assert_eq!(
                    at,
                    [(0.0, 0.0), (0.0, -10.0), (10.0, 0.0)],
                    "{start:?} {y_up}"
                );
                // About the axis to the viewer, against the clock.
                let mut c = Camera {
                    view: start.view(),
                    y_up,
                    ..Default::default()
                };
                c.turn_about(pivot, [0.0, 0.0, 90f64.to_radians()]);
                let (x, y) = c.to_screen(ends[0]);
                let at = ((x - was.0).round(), (y - was.1).round());
                assert_eq!(at, (0.0, -10.0), "{start:?} {y_up}");
            }
        }
    }

    #[test]
    fn with_y_up_the_y_axis_points_up_and_turning_keeps_it_there() {
        // HDOC-064: the up axis.
        let mut c = Camera {
            y_up: true,
            ..Camera::default()
        };
        for _ in 0..3 {
            let (right, up, forward) = c.basis();
            assert!(up.y > 0.3 && right.y.abs() < 1e-12, "{up:?}");
            assert!((right.cross(forward) - up).length() < 1e-9, "right-handed");
            c.orbit(70.0, 10.0);
        }
        c.view = Viewpoint::Front.view();
        let (x, y) = c.to_screen(v3(0.0, 10.0, 0.0));
        assert!(x.abs() < 1e-9 && (y + 10.0).abs() < 1e-9, "{x} {y}");
    }
}
