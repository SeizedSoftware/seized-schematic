//! The 3D viewport widget (T8.1, ADR-0118; spec P3D-008, P3D-009, GED-050, UI-051, UI-013):
//! navigation by mouse, the navigation cube, viewpoints with and without animation, and the
//! viewport's status bar. The GPU side is [`crate::render3d`].

use std::sync::Arc;

use eframe::egui;
use seized_core::object::ObjectId;
use seized_core::settings::Settings;
use seized_core::value::Value;
use seized_core::view3d_settings as vs;
use seized_geom::drawn::Placed;
use seized_geom::pick3d::{Picker, Ray};
use seized_geom::view3d::{
    Animation, Camera, Mesh, Vec3, View, Viewpoint, basis, cube_region, cube_view, quarter_turn, v3,
};

use crate::i18n::I18n;
use crate::render3d::{Frame3d, Scene};
use crate::state::AppState;

/// The mouse buttons the viewport navigates with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Left,
    Middle,
}

/// A navigation input, as the widget reads it from egui (so it is tested without one).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Gesture {
    Drag {
        button: Button,
        shift: bool,
        dx: f64,
        dy: f64,
    },
    /// Wheel notches (positive in) at a cursor, pixels from the viewport's centre.
    Scroll { cursor: (f64, f64), steps: f64 },
}

/// A viewport's state.
#[derive(Debug)]
pub struct Viewport3d {
    pub camera: Camera,
    pub animation: Option<Animation>,
    /// The status bar's "rotate viewing angle" mode: a left drag orbits (P3D-008).
    pub rotate_mode: bool,
    pub scene: Arc<Scene>,
    /// The layout space shown (ADR-0119); none: the view is empty.
    pub layout_space: Option<ObjectId>,
    /// The view shows something else than a layout space of the open project, so it does not
    /// ask for one (BLD-042: a production order's layout).
    pub own_scene: bool,
    /// The background instead of the setting's, top and bottom.
    pub background: Option<[[f32; 4]; 2]>,
    /// The camera was fitted to the scene once it had a size.
    fitted: bool,
    /// The view's size in pixels in the last frame (HPRJ-050: an image shows what it showed).
    pub size_px: (u32, u32),
    /// Whether the mouse was over the view in the last frame (HPRJ-066: F2 to F9 apply a
    /// harness document's views only then, so the page editor keeps F2).
    pub hovered: bool,
    /// Digits are typed for the running command, they do not turn the view.
    pub digits_taken: bool,
    /// A box to zoom to at the next frame (HPRJ-067: Zoom to).
    zoom_request: Option<(Vec3, Vec3)>,
    /// What the scene's items were built from: each item's model hash and world transform
    /// (ADR-0120), so the scene is rebuilt only when they change.
    pub(crate) items_key: Vec<ItemKey>,
    /// The mounting aids are shown (P3D-033).
    pub show_aids: bool,
    /// Connection points shown with their designations, their items see-through (RTE-012).
    pub show_points: bool,
    /// The connection points' directions shown (RTE-012).
    pub show_directions: bool,
    /// The connection points of the items shown while either is on, kept with the scene.
    pub points: Vec<(ObjectId, seized_core::routing3d::Point)>,
    /// What stands written on the simplified blocks (P3D-011).
    pub labels: Vec<(Vec3, String)>,
    /// The routing path network shown (RTE-013).
    pub show_network: bool,
    /// Routing path network tracking from this duct or path (RTE-020).
    pub tracking: Option<ObjectId>,
    /// The items the last refused command would have made collide (P3D-037).
    pub collisions: Vec<ObjectId>,
    /// How full the ducts and paths of a layout space were when last asked, while shown
    /// (RTE-026).
    pub fill: Option<(ObjectId, Vec<seized_core::route_control3d::Fill>)>,
    /// The routing path view (RTE-020): what wires may run through, all else see-through.
    pub show_paths: bool,
    /// The connection filter values the routing path view is limited to; empty: all.
    pub path_filter: Vec<String>,
    /// Mounting clearances count as part of their items in the collision check (P3D-038).
    pub clearances: bool,
    /// The drilling view (P3D-011): placements at 50 % transparency, holes shown.
    pub drilling_view: bool,
    /// The power dissipation density view (MFG-041).
    pub power_density: bool,
    /// The airflow, what climate control units cool, and the areas to keep free (MFG-041).
    pub air: crate::thermal_ui::AirViews,
    /// The navigation cube turns to the nearest orientation, Shift to the exact one
    /// (HPRJ-024: harness documents).
    pub nearest_cube: bool,
    /// Shift+click on the home button: the view as it is is to be the home view (HPRJ-024).
    keep_home: bool,
    /// The last click on the scene, until a document's selection takes it (HPRJ-080).
    pub clicked: Option<Click>,
    /// The last click with the right button, until a command that is ended with it takes it
    /// (HLIB-045, HLIB-049).
    pub secondary: Option<Click>,
    /// What orbiting turns about instead of the view's centre: the object the mouse was over
    /// when the turn began (HLIB-041).
    pub pivot: Option<Vec3>,
    /// What a 3D mouse turns the scene about instead of its middle: that of the selected
    /// objects (HLIB-047).
    pub turn_centre: Option<Vec3>,
    /// When a 3D mouse last turned the view.
    turned: Option<f64>,
    /// The mouse over the scene in the last frame; none while it navigates (ADR-0235).
    pub hover: Option<Click>,
    /// A left drag over the scene, until the frame after its end.
    pub dragged: Option<Dragged>,
    /// The scene's items as commands pick them, kept with the scene (ADR-0235).
    pub picker: Arc<Picker<ObjectId>>,
    /// The scene point under the mouse, for the status bar (GED-003).
    pub at: Option<Vec3>,
    /// What the running command draws over the scene.
    pub overlay: Vec<Mark3d>,
    /// The one mounting surface shown and placed on (P3D-012: Activate directly).
    pub active_surface: Option<ObjectId>,
    /// Only the items of this kind shown (P3D-004), without hiding the others in the project.
    pub only: Option<Only>,
    /// The saved view waiting for an answer: its tile, and whether it is to be deleted rather
    /// than replaced (P3D-010).
    pub confirm_view: Option<(i64, bool)>,
    /// How long the drawn axes are (mm): a part's window is far smaller than a cabinet.
    pub axis_length: f64,
    /// The coordinate axes are part of the scene (HDOC-064).
    axes_shown: bool,
    /// The edge of the reference planes drawn through the origin (mm), while they are.
    pub planes: Option<f64>,
    /// The mouse turns the view.
    orbits: bool,
    /// The squares points are marked with (screen points).
    pub point_size: f32,
    /// The font of the lengths and names drawn over the scene.
    pub label_font: egui::FontId,
    /// The tile the saved views' commands are for, and the tiles' pictures (P3D-010).
    pub view_tile: i64,
    pub previews: crate::saved_views_ui::Previews,
    /// The pixels below which objects are left out while the view moves (HDOC-064).
    moving_culling: f32,
    /// The camera's pixels per point of the screen.
    pixels_per_point: f64,
    /// The middle of the view on the screen.
    centre: egui::Pos2,
}

/// Show > Only … (P3D-004).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Only {
    MountingPanels,
    Doors,
    Copper,
}

impl Only {
    pub fn definition(self) -> &'static str {
        match self {
            Only::MountingPanels => seized_core::mechanics3d::MOUNTING_PANEL_DEFINITION,
            Only::Doors => seized_core::mechanics3d::DOOR_DEFINITION,
            Only::Copper => seized_core::copper::DEFINITION,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Only::MountingPanels => "Only mounting panels",
            Only::Doors => "Only doors",
            Only::Copper => "Only copper",
        }
    }
}

/// Drawn over the scene, in its coordinates (ADR-0235): previews, highlights and snap points.
/// They cost no new scene, so they follow the mouse in a cabinet of any size.
#[derive(Debug, Clone, PartialEq)]
pub enum Mark3d {
    Line {
        points: Vec<Vec3>,
        color: egui::Color32,
        width: f32,
    },
    /// A flat convex area.
    Fill {
        points: Vec<Vec3>,
        color: egui::Color32,
    },
    /// A square around a point.
    Point {
        at: Vec3,
        color: egui::Color32,
        filled: bool,
    },
    Text {
        at: Vec3,
        text: String,
    },
    /// A text in a chosen font over the middle of `at`.
    Label {
        at: Vec3,
        text: String,
        font: egui::FontId,
        color: egui::Color32,
    },
    /// An annotation's text in its own font (HLIB-051).
    Note {
        at: Vec3,
        text: String,
        font: seized_geom::design::Font,
        color: egui::Color32,
    },
}

/// A left drag over the scene.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dragged {
    pub from: Click,
    pub to: Click,
    /// The button is up.
    pub done: bool,
}

/// A click on the 3D scene: the ray under the pointer and the modifiers held.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Click {
    pub origin: Vec3,
    pub dir: Vec3,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// Where on the screen, for a list popup.
    pub screen: egui::Pos2,
}

impl Click {
    /// A click along a line of sight, for tests without a window.
    #[cfg(test)]
    pub fn along(origin: Vec3, dir: Vec3) -> Click {
        Click {
            origin,
            dir,
            ctrl: false,
            alt: false,
            shift: false,
            screen: egui::Pos2::ZERO,
        }
    }

    pub fn ray(&self) -> Ray {
        Ray {
            origin: self.origin,
            dir: self.dir,
        }
    }
}

/// How an item is drawn: plain, selected, or colliding (P3D-037).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Highlight {
    None,
    Selected,
    Colliding,
    /// Wires may run through it, in the routing path view (RTE-020).
    Path,
    /// A placement of the net being connected that no wire leads to yet, that one leads to,
    /// and that needs no more (RTE-030).
    Open,
    HalfJoined,
    Joined,
}

/// An item as the scene draws it: model hash, world transform and highlight.
pub type ItemKey = (String, [u64; 7], Highlight);

/// The key of mesh `m` drawn as-is (no stored model behind it): its positions' hash, its
/// triangle count, its colour and its material, so the scene is rebuilt when any of them changes.
pub fn mesh_key(tag: &str, m: &Mesh) -> ItemKey {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for p in &m.positions {
        [p.x, p.y, p.z].map(f64::to_bits).hash(&mut h);
    }
    m.color.map(f32::to_bits).hash(&mut h);
    for c in &m.vertex_colors {
        c.map(f32::to_bits).hash(&mut h);
    }
    if let Some(s) = &m.surface {
        s.hash_into(&mut h);
    }
    (
        tag.to_string(),
        [h.finish(), m.triangles.len() as u64, 0, 0, 0, 0, 0],
        Highlight::None,
    )
}

/// The key of an item drawn with model `hash` at `t`.
pub fn item_key(hash: &str, t: &seized_geom::model3d::Rigid, selected: Highlight) -> ItemKey {
    let q = t.rotation;
    let v = t.translation;
    (
        hash.to_string(),
        [v.x, v.y, v.z, q.w, q.x, q.y, q.z].map(f64::to_bits),
        selected,
    )
}

impl Default for Viewport3d {
    fn default() -> Self {
        Viewport3d {
            camera: Camera::default(),
            animation: None,
            rotate_mode: false,
            scene: Arc::new(Scene::default()),
            layout_space: None,
            own_scene: false,
            background: None,
            fitted: false,
            size_px: (1280, 800),
            zoom_request: None,
            hovered: false,
            digits_taken: false,
            items_key: Vec::new(),
            show_aids: false,
            show_points: false,
            show_directions: false,
            points: Vec::new(),
            labels: Vec::new(),
            show_network: false,
            tracking: None,
            collisions: Vec::new(),
            fill: None,
            show_paths: false,
            path_filter: Vec::new(),
            clearances: false,
            drilling_view: false,
            power_density: false,
            air: Default::default(),
            nearest_cube: false,
            keep_home: false,
            clicked: None,
            secondary: None,
            pivot: None,
            turn_centre: None,
            turned: None,
            hover: None,
            dragged: None,
            picker: Default::default(),
            at: None,
            overlay: Vec::new(),
            active_surface: None,
            only: None,
            confirm_view: None,
            axis_length: AXIS_LENGTH,
            axes_shown: true,
            planes: None,
            orbits: false,
            point_size: 9.0,
            label_font: egui::FontId::proportional(13.0),
            view_tile: 1,
            previews: Default::default(),
            moving_culling: 0.0,
            pixels_per_point: 1.0,
            centre: egui::Pos2::ZERO,
        }
    }
}

/// How long the axes of a layout space are drawn (mm), and how thick for their length.
const AXIS_LENGTH: f64 = 500.0;
const AXIS_THICKNESS: f64 = 4.0 / 500.0;

/// The coordinate axes from the origin (P3D-001, GED-003), `length` mm long: X red, Y green,
/// Z blue.
pub fn axes(length: f64) -> Vec<Mesh> {
    let t = length * AXIS_THICKNESS / 2.0;
    vec![
        Mesh::cuboid(v3(0.0, -t, -t), v3(length, t, t), [0.86, 0.2, 0.18, 1.0]),
        Mesh::cuboid(v3(-t, 0.0, -t), v3(t, length, t), [0.2, 0.68, 0.25, 1.0]),
        Mesh::cuboid(v3(-t, -t, 0.0), v3(t, t, length), [0.2, 0.4, 0.88, 1.0]),
    ]
}

/// How near the mouse must come to a point or an edge to take it, in points of the screen.
const SNAP_POINTS: f64 = 8.0;

/// Wheel scroll points per zoom step.
const SCROLL_PER_STEP: f64 = 50.0;

/// The views of layout spaces on the number keys.
const VIEW_KEYS: [(egui::Key, Viewpoint); 5] = [
    (egui::Key::Num7, Viewpoint::Top),
    (egui::Key::Num1, Viewpoint::Front),
    (egui::Key::Num3, Viewpoint::Right),
    (egui::Key::Num5, Viewpoint::SouthWest),
    (egui::Key::Num0, Viewpoint::SouthWest),
];

/// The views of harness documents on the number keys (HPRJ-003). The spec has them on the
/// keypad, which egui does not tell from the number row.
const HARNESS_VIEW_KEYS: [(egui::Key, Viewpoint); 7] = [
    (egui::Key::Num1, Viewpoint::Front),
    (egui::Key::Num3, Viewpoint::Rear),
    (egui::Key::Num4, Viewpoint::Left),
    (egui::Key::Num5, Viewpoint::SouthWest),
    (egui::Key::Num6, Viewpoint::Right),
    (egui::Key::Num7, Viewpoint::Top),
    (egui::Key::Num9, Viewpoint::Bottom),
];

/// How long the centre of a 3D mouse's turn is shown after it, in seconds.
const CENTRE_SHOWN: f64 = 0.5;

impl Viewport3d {
    /// Applies a navigation input (P3D-008, GED-050): the middle button pans and Shift
    /// rotates, or the other way round when `middle_rotates`; a left drag orbits in the
    /// rotate viewing angle mode; the wheel zooms about the cursor.
    pub fn gesture(&mut self, g: Gesture, middle_rotates: bool) {
        match g {
            Gesture::Drag {
                button,
                shift,
                dx,
                dy,
            } => {
                let orbit = match button {
                    Button::Middle => middle_rotates != shift,
                    Button::Left if self.rotate_mode => true,
                    Button::Left => return,
                };
                // Navigating by hand ends a running viewpoint change.
                self.animation = None;
                self.orbits = orbit;
                if orbit && let Some(p) = self.pivot {
                    self.camera.orbit_about(p, dx, dy);
                } else if orbit {
                    self.camera.orbit(dx, dy);
                } else {
                    self.camera.pan(dx, dy);
                }
            }
            Gesture::Scroll { cursor, steps } => self.camera.zoom_at(cursor, steps),
        }
    }

    /// Follows a 3D mouse (HLIB-047) in a view `height` pixels high.
    fn follow(&mut self, m: crate::mouse3d::Motion, height: f64) {
        self.animation = None;
        self.camera.turn_about(self.turn_centre(), m.turn);
        self.camera.pan(m.pan[0] * height, -m.pan[1] * height);
        self.camera
            .zoom_at((0.0, 0.0), m.zoom / seized_geom::view3d::ZOOM_STEP.ln());
    }

    /// The point a 3D mouse turns the scene about: the middle of the selected objects, else
    /// of all.
    fn turn_centre(&self) -> Vec3 {
        let all = || self.scene.bounds.map(|(lo, hi)| (lo + hi) * 0.5);
        self.turn_centre.or_else(all).unwrap_or(self.camera.target)
    }

    /// Changes the view (P3D-008): animated when the user wants it, else at once.
    pub fn go_to(&mut self, view: View, animate: bool) {
        if animate && view != self.camera.view {
            self.animation = Some(Animation::new(self.camera.view, view));
        } else {
            self.animation = None;
            self.camera.view = view;
        }
    }

    /// Looks straight at a face with normal `n`, the whole scene in view.
    pub fn face(&mut self, n: Vec3, animate: bool) {
        // Rounded, so that a face square to an axis gives that named viewpoint.
        let degrees = |radians: f64| (radians.to_degrees() * 1e6).round() / 1e6;
        let elevation = degrees(n.z.clamp(-1.0, 1.0).asin());
        // Straight from above or below the X axis stays to the right.
        let azimuth = if elevation.abs() > 89.9 {
            Viewpoint::Top.view().azimuth
        } else {
            degrees(n.y.atan2(n.x))
        };
        self.go_to(
            View {
                azimuth,
                elevation,
                roll: 0.0,
            },
            animate,
        );
        self.fit_all();
    }

    /// Shows layout space `id` (P3D-001): its axes, from the isometric default view; the
    /// camera is fitted anew.
    pub fn open(&mut self, id: ObjectId) {
        self.open_scaled(id, AXIS_LENGTH);
    }

    /// [`Self::open`] with axes of `length` mm: the view of an empty space takes in its axes,
    /// so they say how large what is drawn first becomes.
    pub fn open_scaled(&mut self, id: ObjectId, length: f64) {
        let revision = self.scene.revision + 1;
        self.axis_length = length;
        self.scene = Arc::new(Scene::new(self.axes(), Vec::new(), revision));
        self.layout_space = Some(id);
        self.forget_items();
        self.camera.view = Viewpoint::SouthWest.view();
        self.animation = None;
        self.fitted = false;
    }

    /// Fit (HPRJ-067): the camera takes in the whole scene at the next frame.
    pub fn fit_all(&mut self) {
        self.fitted = false;
    }

    /// Zoom to (HPRJ-067): the camera takes in box `lo..hi` at the next frame.
    pub fn zoom_to(&mut self, lo: Vec3, hi: Vec3) {
        self.zoom_request = Some((lo, hi));
    }

    pub(crate) fn axes(&self) -> Vec<Mesh> {
        if self.axes_shown {
            axes(self.axis_length)
        } else {
            Vec::new()
        }
    }

    /// Shows or hides the coordinate axes (HDOC-064).
    fn show_axes(&mut self, on: bool) {
        if on == self.axes_shown {
            return;
        }
        let old = self.axes().len();
        self.axes_shown = on;
        let mut meshes = self.axes();
        meshes.extend(self.scene.meshes.iter().skip(old).cloned());
        self.scene = Arc::new(Scene::new(
            meshes,
            self.scene.models.clone(),
            self.scene.revision + 1,
        ));
    }

    /// Whether the scene was built from items `key`.
    pub fn shows(&self, key: &[ItemKey]) -> bool {
        self.items_key == key
    }

    /// The open layout space's part models and other meshes, built from `key` (ADR-0120),
    /// drawn with the axes. The camera keeps its view.
    pub fn set_items(&mut self, key: Vec<ItemKey>, meshes: Vec<Mesh>, models: Vec<Placed>) {
        let revision = self.scene.revision + 1;
        let mut all = self.axes();
        all.extend(meshes);
        self.scene = Arc::new(Scene::new(all, models, revision));
        self.items_key = key;
    }

    /// Shows nothing (the layout space is gone or the project closed).
    pub fn close(&mut self) {
        let revision = self.scene.revision + 1;
        self.scene = Arc::new(Scene::new(Vec::new(), Vec::new(), revision));
        self.layout_space = None;
        self.forget_items();
    }

    /// Nothing of the scene shown before is left to pick.
    fn forget_items(&mut self) {
        self.items_key.clear();
        self.picker = Default::default();
        self.overlay.clear();
        self.active_surface = None;
        self.only = None;
        self.confirm_view = None;
        self.clicked = None;
        self.secondary = None;
        self.pivot = None;
        self.dragged = None;
    }

    /// Advances a running animation by `dt` seconds; whether it still runs.
    pub fn tick(&mut self, dt: f64) -> bool {
        let Some(a) = self.animation.as_mut() else {
            return false;
        };
        let (view, done) = a.step(dt);
        self.camera.view = view;
        if done {
            self.animation = None;
        }
        !done
    }

    /// What the renderer draws of the view as it stands.
    pub fn frame(
        &self,
        key: egui::Id,
        size_px: [u32; 2],
        quality: vs::Quality,
        background: [[f32; 4]; 2],
    ) -> Frame3d {
        Frame3d {
            key,
            size_px,
            quality,
            camera: self.camera,
            depth: self.scene.depth(&self.camera),
            background,
            scene: self.scene.clone(),
        }
    }
}

/// `#rrggbb` as RGBA 0..1; grey when it does not read.
pub fn parse_color(text: &str) -> [f32; 4] {
    let [r, g, b] = seized_core::config_prefs::parse_colour(text)
        .map_or([0.5; 3], |c| c.map(|b| f32::from(b) / 255.0));
    [r, g, b, 1.0]
}

/// A colour of the scene as the screen's, without its opacity.
pub fn screen(c: [f32; 4]) -> egui::Color32 {
    let [r, g, b, _] = c.map(|x| (x * 255.0).round() as u8);
    egui::Color32::from_rgb(r, g, b)
}

/// `#rrggbb` as the screen's colour; grey when it does not read.
pub fn color32(text: &str) -> egui::Color32 {
    let [r, g, b] = seized_core::config_prefs::parse_colour(text).unwrap_or([128; 3]);
    egui::Color32::from_rgb(r, g, b)
}

/// The background's top and bottom colour (P3D-008): a gradient when they differ.
pub fn background(s: &Settings) -> [[f32; 4]; 2] {
    [
        parse_color(&s.text(vs::BACKGROUND_1_SETTING)),
        parse_color(&s.text(vs::BACKGROUND_2_SETTING)),
    ]
}

/// The home view (P3D-009).
pub fn home_view(s: &Settings) -> View {
    let code = s.text(vs::HOME_VIEW_SETTING);
    if code == vs::OWN_HOME
        && let Some(own) = vs::own_home_view(s)
    {
        return own;
    }
    Viewpoint::from_code(&code).unwrap_or_default().view()
}

impl AppState {
    /// The middle of the box around the objects selected in the 3D view.
    fn selection3d_centre(&mut self) -> Option<Vec3> {
        let bounds = if self.open_window3d_part().is_some() {
            let selected = self.window3d_selection();
            let shapes = self.window3d_shapes()?;
            shapes.bounds(self.library_doc().ok()?, &selected)
        } else if self.open_harness_document_id().is_some() {
            let shapes = self.harness_shapes()?;
            shapes.bounds(&self.selection3d)
        } else {
            // A window that is not worked in shows another layout space.
            let doc = &self.session()?.doc;
            let space = self.view3d.layout_space;
            let here = |id: &ObjectId| {
                doc.get(*id)
                    .and_then(|o| seized_core::placement3d::layout_space_of(doc, o))
                    == space
            };
            let mut shown = self.selection3d.clone();
            shown.retain(here);
            self.bounds_3d(&shown)
        };
        bounds.map(|(lo, hi)| (lo + hi) * 0.5)
    }

    /// Draws the 3D view, and does what its home button asked for.
    pub(crate) fn view3d_ui(&mut self, ui: &mut egui::Ui, i: &I18n) -> egui::Response {
        if crate::mouse3d::waiting(ui.ctx()) {
            self.view3d.turn_centre = self.selection3d_centre();
        }
        let resp = self.view3d.ui(ui, &self.settings, i);
        if std::mem::take(&mut self.view3d.keep_home)
            && let Err(e) = self.keep_home_view()
        {
            self.status = e;
        }
        resp
    }

    /// Makes the 3D view as it is turned the home view: the viewpoint it stands at, or a view
    /// of the user's own (HPRJ-024).
    pub fn keep_home_view(&mut self) -> Result<(), String> {
        let v = self.view3d.camera.view;
        let code = match Viewpoint::ALL.into_iter().find(|p| p.view() == v) {
            Some(p) => p.code(),
            None => {
                self.set_setting(vs::OWN_HOME_SETTING, Value::Text(vs::view_text(v)))?;
                vs::OWN_HOME
            }
        };
        self.set_setting(vs::HOME_VIEW_SETTING, Value::Text(code.into()))
    }
}

/// The axis colour of a cube face (P3D-009: red X, green Y, blue Z), shaded.
fn face_color(axis: usize, light: f32) -> egui::Color32 {
    let base = [
        [200.0, 70.0, 60.0],
        [70.0, 170.0, 80.0],
        [70.0, 110.0, 210.0],
    ][axis];
    let k = 0.55 + 0.45 * light;
    egui::Color32::from_rgb(
        (base[0] * k) as u8,
        (base[1] * k) as u8,
        (base[2] * k) as u8,
    )
}

/// Draws the navigation cube into `rect` and returns the region clicked, if any (P3D-009).
fn cube(ui: &mut egui::Ui, rect: egui::Rect, view: View) -> Option<[i8; 3]> {
    let resp = ui.interact(
        rect,
        ui.scope_id().with("view3d_cube"),
        egui::Sense::click(),
    );
    let (right, up, forward) = basis(view);
    let half = f64::from(rect.width()) * 0.3;
    let centre = rect.center();
    let to_screen = |p: Vec3| {
        egui::pos2(
            centre.x + (p.dot(right) * half) as f32,
            centre.y - (p.dot(up) * half) as f32,
        )
    };
    let painter = ui.painter_at(rect);
    for axis in 0..3 {
        for sign in [-1.0, 1.0] {
            let mut n = [0.0; 3];
            n[axis] = sign;
            let normal = v3(n[0], n[1], n[2]);
            let facing = -normal.dot(forward);
            if facing <= 1e-6 {
                continue;
            }
            // The face's corners, in order around it.
            let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
            let corners: Vec<egui::Pos2> = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
                .into_iter()
                .map(|(u, w)| {
                    let mut p = n;
                    p[a] = u;
                    p[b] = w;
                    to_screen(v3(p[0], p[1], p[2]))
                })
                .collect();
            painter.add(egui::Shape::convex_polygon(
                corners,
                face_color(axis, facing as f32),
                egui::Stroke::new(1.0, egui::Color32::from_gray(40)),
            ));
        }
    }
    let p = resp.interact_pointer_pos().filter(|_| resp.clicked())?;
    cube_region(
        view,
        (
            f64::from(p.x - centre.x) / half,
            f64::from(p.y - centre.y) / half,
        ),
    )
}

impl Viewport3d {
    /// The pointer at `p` over the view drawn in `rect`: its line of sight and what is held.
    fn click_at(&self, ui: &egui::Ui, rect: egui::Rect, p: egui::Pos2) -> Click {
        let ppp = f64::from(ui.ctx().pixels_per_point());
        let c = rect.center();
        let at = (f64::from(p.x - c.x) * ppp, f64::from(p.y - c.y) * ppp);
        let held = ui.input(|i| i.modifiers);
        let (origin, dir) = self.camera.ray(at, self.scene.depth(&self.camera));
        Click {
            origin,
            dir,
            ctrl: held.command,
            alt: held.alt,
            shift: held.shift,
            screen: p,
        }
    }

    /// The mouse over the scene, for the command or the selection that takes it (ADR-0235).
    fn read_pointer(&mut self, ui: &egui::Ui, rect: egui::Rect, resp: &egui::Response) {
        // A click on the scene (HPRJ-080): its ray and modifiers, for the open document's
        // selection to take.
        if resp.clicked()
            && let Some(p) = resp.interact_pointer_pos()
        {
            self.clicked = Some(self.click_at(ui, rect, p));
        }
        self.secondary = resp
            .secondary_clicked()
            .then(|| resp.interact_pointer_pos())
            .flatten()
            .map(|p| self.click_at(ui, rect, p));
        let navigates = resp.dragged_by(egui::PointerButton::Middle) || self.animation.is_some();
        // Something dragged here from a navigator keeps the hover to itself.
        let dropping = resp.contains_pointer() && egui::DragAndDrop::has_any_payload(ui.ctx());
        self.hover = resp
            .hover_pos()
            .or_else(|| ui.input(|i| i.pointer.latest_pos()).filter(|_| dropping))
            .filter(|_| !navigates)
            .map(|p| self.click_at(ui, rect, p));
        if self.dragged.is_some_and(|d| d.done) {
            self.dragged = None;
        }
        if self.rotate_mode {
            self.dragged = None;
            return;
        }
        let left = egui::PointerButton::Primary;
        if resp.drag_started_by(left)
            && let Some(p) = ui.input(|i| i.pointer.press_origin())
        {
            let from = self.click_at(ui, rect, p);
            self.dragged = Some(Dragged {
                from,
                to: from,
                done: false,
            });
        }
        if let Some(mut d) = self.dragged {
            if let Some(p) = resp.interact_pointer_pos() {
                d.to = self.click_at(ui, rect, p);
            }
            d.done = !resp.dragged_by(left);
            self.dragged = Some(d);
        }
    }

    /// The reference planes through the origin (HDOC-064), see-through.
    fn draw_planes(&self, painter: &egui::Painter) {
        let Some(h) = self.planes.map(|e| e / 2.0) else {
            return;
        };
        for (u, v, [r, g, b]) in [
            (v3(h, 0.0, 0.0), v3(0.0, h, 0.0), [50, 100, 220]),
            (v3(h, 0.0, 0.0), v3(0.0, 0.0, h), [50, 170, 65]),
            (v3(0.0, h, 0.0), v3(0.0, 0.0, h), [220, 50, 45]),
        ] {
            let corners = [-u - v, u - v, u + v, v - u].map(|p| self.on_screen(p));
            let color = |a| egui::Color32::from_rgba_unmultiplied(r, g, b, a);
            // A plane seen on its edge has no area to fill.
            let area = (corners[1] - corners[0]).x * (corners[3] - corners[0]).y
                - (corners[1] - corners[0]).y * (corners[3] - corners[0]).x;
            let fill = if area.abs() > 1.0 { 28 } else { 0 };
            painter.add(egui::Shape::convex_polygon(
                corners.to_vec(),
                color(fill),
                egui::Stroke::new(1.0, color(140)),
            ));
        }
    }

    /// Draws the marks over the scene.
    fn draw_overlay(&self, painter: &egui::Painter) {
        let on_screen = |p: &Vec3| self.on_screen(*p);
        for m in &self.overlay {
            match m {
                Mark3d::Line {
                    points,
                    color,
                    width,
                } => {
                    painter.line(
                        points.iter().map(on_screen).collect(),
                        egui::Stroke::new(*width, *color),
                    );
                }
                Mark3d::Fill { points, color } => {
                    painter.add(egui::Shape::convex_polygon(
                        points.iter().map(on_screen).collect(),
                        *color,
                        egui::Stroke::NONE,
                    ));
                }
                Mark3d::Point { at, color, filled } => {
                    let r = egui::Rect::from_center_size(
                        on_screen(at),
                        egui::Vec2::splat(self.point_size),
                    );
                    if *filled {
                        painter.rect_filled(r, 0.0, *color);
                    }
                    painter.rect_stroke(
                        r,
                        0.0,
                        egui::Stroke::new(2.0, *color),
                        egui::StrokeKind::Middle,
                    );
                }
                Mark3d::Note {
                    at,
                    text,
                    font,
                    color,
                } => {
                    let line = |on: bool| {
                        let w = if on { font.size as f32 / 12.0 } else { 0.0 };
                        egui::Stroke::new(w, *color)
                    };
                    let format = egui::TextFormat {
                        font_id: egui::FontId::proportional(font.size.clamp(4.0, 200.0) as f32),
                        color: *color,
                        italics: font.italic,
                        underline: line(font.underline),
                        ..Default::default()
                    };
                    let job = egui::text::LayoutJob::single_section(text.clone(), format);
                    let galley = painter.layout_job(job);
                    let at = on_screen(at) - egui::vec2(0.0, galley.size().y);
                    painter.galley(at, galley, *color);
                }
                Mark3d::Label {
                    at,
                    text,
                    font,
                    color,
                } => {
                    let galley = painter.layout_no_wrap(text.clone(), font.clone(), *color);
                    let r = egui::Rect::from_center_size(on_screen(at), galley.size());
                    painter.rect_filled(
                        r.expand(2.0),
                        2.0,
                        egui::Color32::from_rgba_unmultiplied(255, 255, 255, 200),
                    );
                    painter.galley(r.min, galley, *color);
                }
                Mark3d::Text { at, text } => {
                    let font = self.label_font.clone();
                    let galley =
                        painter.layout_no_wrap(text.clone(), font, egui::Color32::from_gray(20));
                    let r = egui::Rect::from_min_size(
                        on_screen(at) + egui::vec2(10.0, -22.0),
                        galley.size(),
                    );
                    painter.rect_filled(
                        r.expand(3.0),
                        2.0,
                        egui::Color32::from_rgba_unmultiplied(255, 255, 255, 220),
                    );
                    painter.galley(r.min, galley, egui::Color32::from_gray(20));
                }
            }
        }
    }

    /// Where scene point `p` is on the screen.
    pub fn on_screen(&self, p: Vec3) -> egui::Pos2 {
        let (x, y) = self.camera.to_screen(p);
        let ppp = self.pixels_per_point;
        self.centre + egui::vec2((x / ppp) as f32, (y / ppp) as f32)
    }

    /// `n` points of the screen in the scene (mm).
    pub fn points(&self, n: f64) -> f64 {
        n * self.pixels_per_point * self.camera.scale
    }

    /// How far beside the mouse a point or an edge is still taken (mm).
    pub fn reach(&self) -> f64 {
        SNAP_POINTS * self.pixels_per_point * self.camera.scale
    }

    /// Where the pointer is in the view, in pixels from its centre.
    pub fn pixels(&self, c: &Click) -> (f64, f64) {
        self.camera.to_screen(c.origin)
    }

    /// The viewport with its cube and status bar, filling `ui`; what the mouse does over the
    /// scene.
    pub fn ui(&mut self, ui: &mut egui::Ui, settings: &Settings, i: &I18n) -> egui::Response {
        let animate = settings.bool(vs::ANIMATE_SETTING);
        let bar_height = ui.spacing().interact_size.y + 6.0;
        let avail = ui.available_size();
        let (rect, resp) = ui.allocate_exact_size(
            egui::vec2(avail.x, (avail.y - bar_height).max(40.0)),
            egui::Sense::click_and_drag(),
        );
        let ppp = f64::from(ui.ctx().pixels_per_point());
        self.pixels_per_point = ppp;
        self.centre = rect.center();
        let size = (
            f64::from(rect.width()) * ppp,
            f64::from(rect.height()) * ppp,
        );
        self.size_px = (
            size.0.round().max(1.0) as u32,
            size.1.round().max(1.0) as u32,
        );
        self.show_axes(settings.bool(vs::TRIAD_SETTING));
        if !self.fitted && self.layout_space.is_some() {
            // Nothing drawn and no axes: as with them.
            let l = self.axis_length;
            let (lo, hi) = self.scene.bounds.unwrap_or((Vec3::default(), v3(l, l, l)));
            // While the view turns: as it will be seen at the end.
            let now = self.camera.view;
            if let Some(a) = &self.animation {
                self.camera.view = a.to;
            }
            self.camera.fit(lo, hi, size);
            self.camera.view = now;
            self.fitted = true;
        }
        if let Some((lo, hi)) = self.zoom_request.take() {
            self.camera.fit(lo, hi, size);
        }
        // HPRJ-067: the predefined views on the number keys while the mouse is over the view.
        self.hovered = resp.hovered();
        if resp.hovered() && !ui.ctx().egui_wants_keyboard_input() {
            let harness = self.nearest_cube;
            let key = ui.input(|inp| {
                if harness {
                    return HARNESS_VIEW_KEYS
                        .into_iter()
                        .find(|(k, _)| inp.key_pressed(*k))
                        .map(|(_, v)| v);
                }
                // The keys with Ctrl are shortcuts of the viewpoint actions.
                if self.digits_taken || inp.modifiers.command {
                    return None;
                }
                VIEW_KEYS
                    .into_iter()
                    .find(|(k, _)| inp.key_pressed(*k))
                    .map(|(_, v)| v)
            });
            if let Some(p) = key {
                self.go_to(p.view(), animate);
            }
            if harness {
                // HPRJ-003: 0 fits all, 8 and 2 turn the view a quarter.
                let (fit, turn) = ui.input(|inp| {
                    let pressed = |k| inp.key_pressed(k);
                    let quarter =
                        f64::from(pressed(egui::Key::Num8)) - f64::from(pressed(egui::Key::Num2));
                    (pressed(egui::Key::Num0), quarter * 90.0)
                });
                if fit {
                    self.fit_all();
                }
                if turn != 0.0 {
                    let mut v = self.camera.view;
                    v.roll = seized_geom::view3d::wrap(v.roll + turn);
                    self.go_to(v, animate);
                }
            }
        }
        self.orbits = false;
        // Navigation (P3D-008, GED-050): pixels, as the camera counts them.
        let (delta, shift, scroll, hover) = ui.input(|inp| {
            (
                inp.pointer.delta(),
                inp.modifiers.shift,
                inp.smooth_scroll_delta.y,
                inp.pointer.hover_pos(),
            )
        });
        for (button, b) in [
            (egui::PointerButton::Middle, Button::Middle),
            (egui::PointerButton::Primary, Button::Left),
        ] {
            if resp.dragged_by(button) {
                self.gesture(
                    Gesture::Drag {
                        button: b,
                        shift,
                        dx: f64::from(delta.x) * ppp,
                        dy: f64::from(delta.y) * ppp,
                    },
                    vs::middle_rotates(settings),
                );
            }
        }
        if resp.hovered()
            && scroll != 0.0
            && let Some(p) = hover
        {
            let c = rect.center();
            let inverted = settings.bool(seized_core::settings::INVERT_ZOOM_SETTING);
            let steps = f64::from(scroll) / SCROLL_PER_STEP;
            self.gesture(
                Gesture::Scroll {
                    cursor: (f64::from(p.x - c.x) * ppp, f64::from(p.y - c.y) * ppp),
                    steps: if inverted { -steps } else { steps },
                },
                false,
            );
        }
        // Two fingers on a touch screen: apart and together zoom about the point between them.
        let pinch = ui.input(|inp| inp.multi_touch().map(|t| (t.zoom_delta, t.center_pos)));
        if let Some((zoom, at)) = pinch
            && rect.contains(at)
            && zoom > 0.0
            && zoom != 1.0
        {
            let c = rect.center();
            self.gesture(
                Gesture::Scroll {
                    cursor: (f64::from(at.x - c.x) * ppp, f64::from(at.y - c.y) * ppp),
                    steps: f64::from(zoom).ln() / seized_geom::view3d::ZOOM_STEP.ln(),
                },
                false,
            );
        }
        let device = crate::mouse3d::take(&resp);
        if let Some(m) = device {
            self.follow(m, size.1);
            if m.turns() {
                self.turned = Some(ui.input(|inp| inp.time));
            }
        }
        self.read_pointer(ui, rect, &resp);
        if self.tick(f64::from(ui.input(|inp| inp.stable_dt))) {
            ui.ctx().request_repaint();
        }
        // HDOC-064: small things are left out while the view moves too slowly.
        let moving = self.animation.is_some()
            || device.is_some()
            || (resp.hovered() && scroll != 0.0)
            || resp.dragged_by(egui::PointerButton::Middle)
            || (self.rotate_mode && resp.dragged_by(egui::PointerButton::Primary));
        let seconds = ui.input(|inp| inp.stable_dt);
        let before = self.moving_culling;
        self.moving_culling = vs::frame_rate_culling(settings, before, moving, seconds);
        if before > 0.0 && !moving {
            ui.ctx().request_repaint();
        }
        let mut quality = vs::quality(settings);
        quality.culling = quality.culling.max(self.moving_culling);
        let frame = self.frame(
            resp.id,
            [size.0.round() as u32, size.1.round() as u32],
            quality,
            self.background.unwrap_or_else(|| background(settings)),
        );
        ui.painter()
            .add(eframe::egui_wgpu::Callback::new_paint_callback(rect, frame));
        let painter = ui.painter_at(rect);
        self.draw_planes(&painter);
        self.draw_overlay(&painter);
        if self.orbits && settings.bool(vs::ROTATION_CENTRE_SETTING) {
            let c = self.on_screen(self.pivot.unwrap_or(self.camera.target));
            let stroke = egui::Stroke::new(1.5, egui::Color32::from_rgb(220, 60, 40));
            painter.circle_stroke(c, 6.0, stroke);
            painter.line_segment(
                [c - egui::vec2(10.0, 0.0), c + egui::vec2(10.0, 0.0)],
                stroke,
            );
            painter.line_segment(
                [c - egui::vec2(0.0, 10.0), c + egui::vec2(0.0, 10.0)],
                stroke,
            );
        }
        if let Some(left) = self
            .turned
            .map(|at| at + CENTRE_SHOWN - ui.input(|inp| inp.time))
            .filter(|left| *left > 0.0)
            && settings.bool(vs::TURN_CENTRE_SETTING)
        {
            // Over the scene, so that no object hides it; the rim keeps it seen on black.
            let c = self.on_screen(self.turn_centre());
            painter.circle(
                c,
                5.0,
                egui::Color32::BLACK,
                egui::Stroke::new(1.0, egui::Color32::WHITE),
            );
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(left));
        }
        // The status bar below the view first: the overlays placed after it do not move it.
        if self.layout_space.is_none() && !self.own_scene {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                i.tr("Open a layout space in the layout space navigator"),
                egui::FontId::proportional(16.0),
                egui::Color32::from_gray(40),
            );
        }
        self.status_bar(ui, i, animate);
        // The navigation cube with its buttons, top right (P3D-009).
        if settings.bool(vs::CUBE_VISIBLE_SETTING) {
            self.cube_ui(ui, rect, settings, i, animate);
        }
        resp
    }

    fn cube_ui(
        &mut self,
        ui: &mut egui::Ui,
        rect: egui::Rect,
        settings: &Settings,
        i: &I18n,
        animate: bool,
    ) {
        let size = vs::cube_size(settings);
        let cube_rect = egui::Rect::from_min_size(
            egui::pos2(rect.right() - size - 8.0, rect.top() + 8.0 + size * 0.25),
            egui::vec2(size, size),
        );
        if let Some(region) = cube(ui, cube_rect, self.camera.view) {
            // HPRJ-024: in harness documents a click turns to the nearest orientation and
            // Shift+click to the exact standard one; elsewhere the exact one (P3D-009).
            let exact = ui.input(|i| i.modifiers.shift) || !self.nearest_cube;
            let view = if exact {
                cube_view(region)
            } else {
                seized_geom::view3d::nearest_cube_view(self.camera.view, region)
            };
            if let Some(view) = view {
                self.go_to(view, animate);
            }
        }
        // Buttons scale with the cube (P3D-009).
        let font = egui::FontId::proportional((size / 6.0).max(9.0));
        let button = |ui: &mut egui::Ui, at: egui::Pos2, text: &str, tip: &str| {
            let width = font.size * 0.7 * text.len().max(1) as f32 + 10.0;
            let r = egui::Rect::from_center_size(at, egui::vec2(width, font.size + 6.0));
            ui.put(
                r,
                egui::Button::new(egui::RichText::new(text).font(font.clone()))
                    .small()
                    .wrap_mode(egui::TextWrapMode::Extend),
            )
            .on_hover_text(i.tr(tip))
            .clicked()
        };
        let c = cube_rect.center();
        let h = size * 0.5;
        let mut turn = None;
        if button(
            ui,
            egui::pos2(c.x - h * 0.45, cube_rect.top() - size * 0.12),
            "CCW",
            "Rotate 90° counter-clockwise",
        ) {
            turn = Some((-1, 0, 0));
        }
        if button(
            ui,
            egui::pos2(c.x + h * 0.45, cube_rect.top() - size * 0.12),
            "CW",
            "Rotate 90° clockwise",
        ) {
            turn = Some((1, 0, 0));
        }
        let orthogonal = Viewpoint::ALL
            .iter()
            .any(|v| v.is_orthogonal() && v.view() == self.camera.view);
        if orthogonal {
            for (at, text, t) in [
                (
                    egui::pos2(c.x, cube_rect.top() + size * 0.04),
                    "^",
                    (0, 1, 0),
                ),
                (
                    egui::pos2(c.x, cube_rect.bottom() - size * 0.04),
                    "v",
                    (0, -1, 0),
                ),
                (
                    egui::pos2(cube_rect.left() + size * 0.04, c.y),
                    "<",
                    (0, 0, 1),
                ),
                (
                    egui::pos2(cube_rect.right() - size * 0.04, c.y),
                    ">",
                    (0, 0, -1),
                ),
            ] {
                if button(ui, at, text, "Turn the view by 90°") {
                    turn = Some(t);
                }
            }
        }
        if let Some((roll, tilt, around)) = turn {
            self.go_to(quarter_turn(self.camera.view, roll, tilt, around), animate);
        }
        if button(
            ui,
            egui::pos2(c.x, cube_rect.bottom() + size * 0.16),
            "Home",
            "Home view; with Shift the view as it is becomes the home view",
        ) {
            if ui.input(|i| i.modifiers.shift) {
                self.keep_home = true;
            } else {
                self.go_to(home_view(settings), animate);
            }
        }
    }

    /// The viewport's status bar (UI-013, P3D-008): the viewing angle, the viewpoints and the
    /// rotate viewing angle mode.
    fn status_bar(&mut self, ui: &mut egui::Ui, i: &I18n, animate: bool) {
        ui.horizontal(|ui| {
            let v = self.camera.view;
            let current = Viewpoint::ALL.into_iter().find(|p| p.view() == v);
            let mut chosen = None;
            let l = ui.label(i.tr("Viewpoint"));
            egui::ComboBox::from_id_salt("view3d_viewpoint")
                .selected_text(current.map_or_else(
                    || i.tr("Free view").to_string(),
                    |p| i.tr(p.label()).to_string(),
                ))
                .show_ui(ui, |ui| {
                    for p in Viewpoint::ALL {
                        if ui
                            .selectable_label(current == Some(p), i.tr(p.label()))
                            .clicked()
                        {
                            chosen = Some(p);
                        }
                    }
                })
                .response
                .labelled_by(l.id);
            if let Some(p) = chosen {
                self.go_to(p.view(), animate);
            }
            ui.toggle_value(&mut self.rotate_mode, i.tr("Rotate viewing angle"));
            if let Some(p) = self.at {
                ui.monospace(format!("X {:.1}  Y {:.1}  Z {:.1}", p.x, p.y, p.z));
            }
            // Last, and cut off when the view is narrow.
            let angle = format!(
                "{} {:.0}°, {} {:.0}°",
                i.tr("Azimuth"),
                v.azimuth,
                i.tr("Elevation"),
                v.elevation
            );
            ui.add(egui::Label::new(angle).truncate());
        });
    }
}

/// The viewpoint actions with their shortcuts over the 3D view (P3D-008, P3D-009). Digits
/// without Ctrl are kept for the input box; the view reads them itself while no command does.
const VIEWPOINT_ACTIONS: [(&str, Viewpoint, Option<&str>); 10] = [
    ("view3d.top", Viewpoint::Top, None),
    ("view3d.bottom", Viewpoint::Bottom, Some("Ctrl+7")),
    ("view3d.left", Viewpoint::Left, Some("Ctrl+3")),
    ("view3d.right", Viewpoint::Right, None),
    ("view3d.front", Viewpoint::Front, None),
    ("view3d.rear", Viewpoint::Rear, Some("Ctrl+1")),
    ("view3d.sw", Viewpoint::SouthWest, None),
    ("view3d.se", Viewpoint::SouthEast, Some("Ctrl+5")),
    ("view3d.ne", Viewpoint::NorthEast, Some("Ctrl+6")),
    ("view3d.nw", Viewpoint::NorthWest, Some("Ctrl+4")),
];

impl crate::state::AppState {
    /// Changes the 3D view's viewpoint, animated as the user wants (P3D-008).
    pub fn view3d_go_to(&mut self, view: View) {
        let animate = self.settings.bool(vs::ANIMATE_SETTING);
        self.view3d.go_to(view, animate);
    }
}

pub fn register(r: &mut seized_core::action::ActionRegistry<crate::state::AppState>) {
    use seized_core::action::{ActionDef, KeyScope};
    r.register(
        ActionDef::new("view.view3d", "3D view", "Show or hide the 3D view"),
        |s, _| {
            crate::dock::toggle_panel(&mut s.dock, &mut s.flyouts, crate::dock::Tab::View3d);
            Ok(())
        },
    );
    let def = |id, label, text, key| {
        ActionDef::new(id, label, text)
            .shortcut(key)
            .scope(KeyScope::View3d)
    };
    for (id, v, key) in VIEWPOINT_ACTIONS {
        r.register(
            def(
                id,
                v.label(),
                "Look at the 3D view from this viewpoint",
                key,
            ),
            move |s, _| {
                s.view3d_go_to(v.view());
                Ok(())
            },
        );
    }
    for (id, label, key, roll) in [
        ("view3d.turn_cw", "Rotate 90° clockwise", "Ctrl+8", 1),
        (
            "view3d.turn_ccw",
            "Rotate 90° counter-clockwise",
            "Ctrl+2",
            -1,
        ),
    ] {
        r.register(
            def(id, label, "Turn the 3D view on the screen", Some(key)),
            move |s, _| {
                s.view3d_go_to(quarter_turn(s.view3d.camera.view, roll, 0, 0));
                Ok(())
            },
        );
    }
    r.register(
        def(
            "view3d.rotate_mode",
            "Rotate viewing angle",
            "Rotate the 3D view by dragging with the left mouse button",
            None,
        ),
        |s, _| {
            s.view3d.rotate_mode = !s.view3d.rotate_mode;
            Ok(())
        },
    );
    r.register(
        def(
            "view3d.home",
            "Home view",
            "Go to the home view of the 3D view",
            Some("Home"),
        ),
        |s, _| {
            let home = home_view(&s.settings);
            s.view3d_go_to(home);
            Ok(())
        },
    );
    r.register(
        def(
            "view3d.set_home",
            "Set as home view",
            "Make the current viewpoint of the 3D view the home view",
            Some("Ctrl+Home"),
        ),
        |s, _| s.keep_home_view().map_err(crate::actions::fail),
    );
    for (id, label, steps) in [
        ("view3d.zoom_in", "Zoom in", 1.0),
        ("view3d.zoom_out", "Zoom out", -1.0),
    ] {
        r.register(
            def(
                id,
                label,
                "Zoom the 3D view about the coordinate origin",
                None,
            ),
            move |s, _| {
                s.view3d.camera.zoom_origin(steps);
                Ok(())
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::settings::SettingsRegistry;
    use seized_core::value::Value;

    #[test]
    fn the_middle_button_pans_and_shift_rotates_unless_set_otherwise() {
        // GED-050 AC: with "pan, Shift rotates" middle-drag pans and Shift+middle-drag
        // rotates; the other setting swaps them.
        let mut s = Settings::new(SettingsRegistry::standard());
        let mut v = Viewport3d::default();
        let start = v.camera;
        let drag = |shift| Gesture::Drag {
            button: Button::Middle,
            shift,
            dx: 20.0,
            dy: 0.0,
        };
        v.gesture(drag(false), vs::middle_rotates(&s));
        assert_eq!(v.camera.view, start.view, "panned");
        assert_ne!(v.camera.target, start.target);
        let target = v.camera.target;
        v.gesture(drag(true), vs::middle_rotates(&s));
        assert_ne!(v.camera.view, start.view, "rotated");
        assert_eq!(v.camera.target, target);
        s.set(vs::MIDDLE_BUTTON_SETTING, Value::Text("rotate".into()))
            .unwrap();
        let view = v.camera.view;
        v.gesture(drag(false), vs::middle_rotates(&s));
        assert_ne!(v.camera.view, view, "now the middle button rotates");
        // A left drag orbits only in the rotate viewing angle mode.
        let view = v.camera.view;
        let left = Gesture::Drag {
            button: Button::Left,
            shift: false,
            dx: 20.0,
            dy: 0.0,
        };
        v.gesture(left, false);
        assert_eq!(v.camera.view, view);
        v.rotate_mode = true;
        v.gesture(left, false);
        assert_ne!(v.camera.view, view);
        // The wheel zooms.
        let scale = v.camera.scale;
        v.gesture(
            Gesture::Scroll {
                cursor: (0.0, 0.0),
                steps: 1.0,
            },
            false,
        );
        assert!(v.camera.scale < scale);
    }

    #[test]
    fn viewpoints_animate_or_jump_to_the_same_camera() {
        // P3D-008 AC: NW isometric with and without animation.
        let mut jump = Viewport3d::default();
        jump.go_to(Viewpoint::NorthWest.view(), false);
        assert_eq!(jump.camera.view, Viewpoint::NorthWest.view());
        let mut anim = Viewport3d::default();
        anim.go_to(Viewpoint::NorthWest.view(), true);
        assert_ne!(
            anim.camera.view,
            Viewpoint::NorthWest.view(),
            "not there yet"
        );
        while anim.tick(1.0 / 60.0) {}
        assert_eq!(anim.camera, jump.camera);
    }

    #[test]
    fn two_colours_make_a_gradient_and_the_home_view_is_a_setting() {
        // P3D-008 AC: two background colours give a gradient; P3D-009: the home view.
        let mut s = Settings::new(SettingsRegistry::standard());
        let [top, bottom] = background(&s);
        assert_ne!(top, bottom, "the default is a gradient");
        s.set(vs::BACKGROUND_2_SETTING, Value::Text("#dce3ec".into()))
            .unwrap();
        let [top, bottom] = background(&s);
        assert_eq!(top, bottom, "identical colours are a flat background");
        assert_eq!(parse_color("#ff0000"), [1.0, 0.0, 0.0, 1.0]);
        s.set(vs::HOME_VIEW_SETTING, Value::Text("front".into()))
            .unwrap();
        assert_eq!(home_view(&s), Viewpoint::Front.view());
    }

    #[test]
    fn viewpoint_actions_and_the_home_view() {
        // P3D-009: the viewpoints and the home view by command; set as home view.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.settings
            .set(vs::ANIMATE_SETTING, Value::Bool(false))
            .unwrap();
        let reg = crate::actions::build_registry();
        let mut c = seized_core::action::ActionContext::new();
        reg.execute(&mut s, "view3d.front", &mut c).unwrap();
        assert_eq!(s.view3d.camera.view, Viewpoint::Front.view());
        reg.execute(&mut s, "view3d.set_home", &mut c).unwrap();
        reg.execute(&mut s, "view3d.nw", &mut c).unwrap();
        reg.execute(&mut s, "view3d.home", &mut c).unwrap();
        assert_eq!(s.view3d.camera.view, Viewpoint::Front.view());
        // HPRJ-024: any other view can be the user's own home view too.
        let own = View {
            azimuth: 12.5,
            elevation: -30.0,
            roll: 4.0,
        };
        s.view3d.go_to(own, false);
        reg.execute(&mut s, "view3d.set_home", &mut c).unwrap();
        reg.execute(&mut s, "view3d.nw", &mut c).unwrap();
        reg.execute(&mut s, "view3d.home", &mut c).unwrap();
        assert_eq!(s.view3d.camera.view, own);
        let scale = s.view3d.camera.scale;
        reg.execute(&mut s, "view3d.zoom_in", &mut c).unwrap();
        assert!(s.view3d.camera.scale < scale);
        reg.execute(&mut s, "view.view3d", &mut c).unwrap();
        assert!(s.dock.find_tab(&crate::dock::Tab::View3d).is_some());
    }
}
