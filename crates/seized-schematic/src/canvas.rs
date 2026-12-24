//! The graphical editor canvas: a zoomable, pannable sheet with a grid.
//!
//! World coordinates are millimetres on the sheet, with the origin at the
//! bottom-left corner and Y pointing up (the usual drawing convention).
//! Screen coordinates are egui points with Y pointing down.

use eframe::egui::{self, Color32, PointerButton, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

/// What a page editor shows on top of the sheet.
pub struct Scene<'a> {
    pub content: &'a seized_io::scene::PageContent,
    /// The active command's rubber band.
    pub overlay: &'a [seized_geom::Shape],
    /// Lines drawn solid and wide, each set in its colour: the tracked potential or signal
    /// (CON-050); a piping whose route is edited, with the lines it may take in (PRE-047); the
    /// marks of a 2D window (HLIB-058).
    pub tracked: &'a [(Vec<seized_geom::Shape>, Color32)],
    pub selected: &'a indexmap::IndexSet<seized_core::object::ObjectId>,
    /// Drawn in the link colour: what an agent just changed (MCP-002), what the mouse is over
    /// in a tree (HLIB-058).
    pub marked: &'a [seized_core::object::ObjectId],
    /// The group or block a click on an element takes, or the element itself (GED-025):
    /// the elements of one unit are highlighted together.
    pub unit_of: &'a dyn Fn(seized_core::object::ObjectId) -> seized_core::object::ObjectId,
    /// On a harness drawing, what else stands for the object an element is of (HDOC-037):
    /// highlighted with it.
    pub along: &'a dyn Fn(
        seized_core::object::ObjectId,
    ) -> std::collections::BTreeSet<seized_core::object::ObjectId>,
    /// What the mouse points at outside the page, in the drawing's tree.
    pub pointed: &'a [seized_core::object::ObjectId],
    /// Whether an element is highlighted under the mouse (HLIB-058).
    pub highlightable: &'a dyn Fn(seized_core::object::ObjectId) -> bool,
    /// Whether the selected elements show the points they are reshaped by.
    pub handles: bool,
    /// A selection window being dragged, from and to in mm.
    pub window: Option<(Pos2, Pos2)>,
    /// The base point of a base point shift (GED-017), drawn as a small coordinate cross.
    pub base: Option<Pos2>,
    /// The colours of the paper and of what is marked on it.
    pub look: Look,
    /// Crosshairs across the whole editor instead of a small cross (GED-049).
    pub crosshairs: bool,
    /// Mark the insertion points of texts (GED-022).
    pub insertion_points: bool,
    /// Connection points marked with an arrow (GED-022: cable connection points, external
    /// targets): where, and which way the point faces.
    pub point_arrows: &'a [(Pos2, seized_core::symbol::Direction)],
    /// QR codes encode Shift JIS rather than UTF-8 (GED-048).
    pub qr_shift_jis: bool,
    /// The texture of each image file reference; `None` when the file is missing (GED-043).
    pub images: &'a std::collections::HashMap<String, Option<egui::TextureId>>,
    /// The text greeking limit in screen points (HDOC-066).
    pub greeking: f32,
    /// The project's size of text boxes (mm), when it has one (GED-048).
    pub text_box_mm: Option<(f64, f64)>,
    /// The font of each text not in the built-in font, and whether it is an italic face
    /// (GED-053).
    pub fonts: &'a std::collections::HashMap<seized_core::object::ObjectId, crate::fonts::TextFont>,
    /// Where check messages lie on the page, with their category (RPT-007: the faulty
    /// objects marked with an exclamation mark).
    pub message_marks: &'a [(Pos2, seized_core::check::Category)],
}

/// The colours of the page editor (GED-049, HDOC-066).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    /// The palette's side the inks are taken from.
    background: seized_core::color::Background,
    paper: Color32,
    /// None: the theme's.
    selected: Option<Color32>,
    highlight: Option<Color32>,
    grip: f32,
}

pub fn rgb([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}

impl Look {
    /// The look by the settings; the paper by setting `paper` when that holds a colour.
    pub fn of(s: &seized_core::settings::Settings, paper: Option<&str>) -> Look {
        use seized_core::color::Background;
        use seized_core::harness_prefs::optional_color;
        use seized_core::settings as st;
        let own = paper.and_then(|path| optional_color(s, path));
        let background = match own {
            // Dark ink on a light paper and the other way round.
            Some([r, g, b]) => {
                let light = 0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b);
                if light < 128.0 {
                    Background::Black
                } else {
                    Background::White
                }
            }
            None => Background::from_key(&s.text("user.graphics.background")),
        };
        Look {
            background,
            paper: rgb(own.unwrap_or_else(|| background.rgb())),
            selected: optional_color(s, st::SELECTED_COLOR_SETTING).map(rgb),
            highlight: optional_color(s, st::HIGHLIGHT_COLOR_SETTING).map(rgb),
            grip: s.int(st::GRIP_SIZE_SETTING) as f32,
        }
    }

    pub fn background(&self) -> seized_core::color::Background {
        self.background
    }
}

/// Screen size of snap markers, in points.
const MARKER: f32 = 5.0;

/// The zoom range, in screen points per mm.
const ZOOM_RANGE: std::ops::RangeInclusive<f32> = 0.05..=200.0;

/// One step of the zoom commands and of a wheel notch (GED-008: 10 percent).
pub const ZOOM_STEP: f32 = 1.1;

/// Wheel distance of one notch in points (egui's line scroll speed).
const NOTCH: f32 = 40.0;

/// What a turn of the mouse wheel does (GED-008, GED-049).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WheelAction {
    /// Zoom by the factor around the cursor.
    Zoom(f32),
    /// Move the page content by the vector (screen points).
    Scroll(Vec2),
}

/// The wheel's effect: `delta` moves the content (points, egui's sign: up is positive y).
/// Word-processing style scrolls, Ctrl zooms; CAD style swaps the two; Shift scrolls
/// sideways in both.
pub fn wheel_action(delta: Vec2, modifiers: egui::Modifiers, cad: bool) -> WheelAction {
    if modifiers.shift {
        let d = if delta.x != 0.0 { delta.x } else { delta.y };
        return WheelAction::Scroll(Vec2::new(d, 0.0));
    }
    let ctrl = modifiers.ctrl || modifiers.command;
    if cad != ctrl {
        WheelAction::Zoom(ZOOM_STEP.powf(delta.y / NOTCH))
    } else {
        WheelAction::Scroll(delta)
    }
}

pub struct CanvasView {
    /// Screen points per millimetre.
    pub zoom: f32,
    /// Screen offset of the world origin, relative to the canvas rect's min corner.
    pub pan: Vec2,
    /// Grid spacing in mm.
    pub grid_mm: f32,
    pub show_grid: bool,
    /// Snap to grid and object snap, switched in the editor status bar (UI-013); placing
    /// and moving objects (Phase 2) follow them.
    pub snap_grid: bool,
    pub snap_objects: bool,
    /// A coordinate system chosen for the time being instead of the page's (GED-003: in the
    /// status bar or the coordinate input dialog).
    pub coord_override: Option<seized_core::coords::CoordSystem>,
    /// Last cursor position in world mm, if the cursor is over the canvas.
    pub cursor_mm: Option<Pos2>,
    /// The keyboard cursor in world mm (GED-005), while the keyboard drives it; the mouse
    /// takes over when it moves.
    pub key_cursor: Option<Pos2>,
    /// Where a selection window drag started (mm).
    pub window_from: Option<Pos2>,
    /// Where a drag of the selected elements started (mm, GED-024).
    pub move_from: Option<Pos2>,
    /// The routing connections a drag on a topology page takes along (CAB-056).
    pub route_from: Option<crate::routing_ui::RouteHandle>,
    /// The selected component's property text the drag moves alone (DEV-040).
    pub move_placed: Option<seized_io::scene::PlacedRef>,
    /// The object snap target near the mouse, while a command runs (GED-011). Kept in
    /// full precision: a snapped point must coincide exactly (GED-020).
    pub snap_target: Option<(seized_geom::Point, crate::snap::SnapKind)>,
    /// The editor has the keyboard: it was clicked last (the navigator takes it back).
    pub has_keys: bool,
    /// The wheel zooms (CAD style) rather than scrolls (GED-008).
    pub cad_wheel: bool,
    /// The wheel zooms the other way round (HLIB-066).
    pub invert_zoom: bool,
    /// The view before the zoom changed, until the view history takes it (GED-007).
    pub zoom_from: Option<(f32, Vec2)>,
    /// When the wheel last zoomed: a wheel turn is one change in the view history.
    last_wheel: f64,
    /// Screen rectangle of the canvas in the last frame.
    last_rect: Rect,
    needs_fit: bool,
    /// Fitted at least once: later fits are zoom changes the history keeps.
    fitted: bool,
}

impl Default for CanvasView {
    fn default() -> Self {
        Self {
            zoom: 2.0,
            pan: Vec2::ZERO,
            grid_mm: 4.0,
            show_grid: true,
            snap_grid: true,
            snap_objects: true,
            coord_override: None,
            cursor_mm: None,
            key_cursor: None,
            window_from: None,
            move_from: None,
            route_from: None,
            move_placed: None,
            snap_target: None,
            has_keys: false,
            cad_wheel: false,
            invert_zoom: false,
            zoom_from: None,
            last_wheel: f64::NEG_INFINITY,
            last_rect: Rect::NOTHING,
            needs_fit: true,
            fitted: false,
        }
    }
}

impl CanvasView {
    pub fn request_fit(&mut self) {
        self.needs_fit = true;
    }

    /// Notes the view before a zoom change, for the view history (the first change since
    /// the history took the last one counts).
    fn mark(&mut self) {
        self.zoom_from.get_or_insert((self.zoom, self.pan));
    }

    /// Shows `zoom` and `pan` as they were (the view history going back or forward).
    pub fn set_view(&mut self, zoom: f32, pan: Vec2) {
        self.zoom = zoom;
        self.pan = pan;
        self.needs_fit = false;
        self.fitted = true;
    }

    /// Zooms by `factor` keeping screen point `at` over the same page point.
    fn zoom_around(&mut self, rect: Rect, at: Pos2, factor: f32) {
        let before = self.to_world(rect, at);
        self.zoom = (self.zoom * factor).clamp(*ZOOM_RANGE.start(), *ZOOM_RANGE.end());
        let after = self.to_screen(rect, before);
        self.pan += at - after;
    }

    /// Zoom in or out by `factor` around the middle of the editor (GED-008).
    pub fn zoom_by(&mut self, factor: f32) {
        self.mark();
        let r = self.last_rect;
        self.zoom_around(r, r.center(), factor);
    }

    /// Shows the area between page points `a` and `b` (mm) as large as it fits (GED-008:
    /// window zoom).
    pub fn zoom_to(&mut self, a: Pos2, b: Pos2) {
        let r = self.last_rect;
        let area = Rect::from_two_pos(a, b);
        if !r.is_positive() || area.width() <= 0.0 || area.height() <= 0.0 {
            return;
        }
        self.mark();
        self.zoom = (r.width() / area.width())
            .min(r.height() / area.height())
            .clamp(*ZOOM_RANGE.start(), *ZOOM_RANGE.end());
        let c = area.center();
        self.pan = Vec2::new(
            r.width() / 2.0 - c.x * self.zoom,
            r.height() / 2.0 + c.y * self.zoom,
        );
    }

    fn to_screen(&self, rect: Rect, p: Pos2) -> Pos2 {
        Pos2::new(
            rect.min.x + self.pan.x + p.x * self.zoom,
            rect.min.y + self.pan.y - p.y * self.zoom,
        )
    }

    fn to_world(&self, rect: Rect, s: Pos2) -> Pos2 {
        Pos2::new(
            (s.x - rect.min.x - self.pan.x) / self.zoom,
            -(s.y - rect.min.y - self.pan.y) / self.zoom,
        )
    }

    fn fit(&mut self, rect: Rect, sheet: Vec2) {
        let margin = 24.0;
        let zx = (rect.width() - 2.0 * margin) / sheet.x;
        let zy = (rect.height() - 2.0 * margin) / sheet.y;
        self.zoom = zx.min(zy).clamp(*ZOOM_RANGE.start(), *ZOOM_RANGE.end());
        let used = sheet * self.zoom;
        self.pan = Vec2::new(
            (rect.width() - used.x) / 2.0,
            (rect.height() - used.y) / 2.0 + used.y,
        );
    }

    /// Where page point `mm` was on screen in the last frame.
    pub fn screen_of(&self, mm: Pos2) -> Pos2 {
        self.to_screen(self.last_rect, mm)
    }

    /// The page area in view, in world mm (min lower left, max upper right).
    pub fn visible_mm(&self) -> Rect {
        let r = self.last_rect;
        Rect::from_two_pos(
            self.to_world(r, r.left_bottom()),
            self.to_world(r, r.right_top()),
        )
    }

    /// Scrolls so that `p` (mm) is in view, by whole `step`s (GED-005: at the window edge
    /// the view scrolls by the increment).
    pub fn scroll_to(&mut self, p: Pos2, step: Vec2) {
        let v = self.visible_mm();
        if !v.is_positive() {
            return;
        }
        let steps = |below: f32, above: f32, at: f32, step: f32| -> f32 {
            if at < below {
                -((below - at) / step).ceil()
            } else if at > above {
                ((at - above) / step).ceil()
            } else {
                0.0
            }
        };
        let dx = steps(v.min.x, v.max.x, p.x, step.x) * step.x;
        let dy = steps(v.min.y, v.max.y, p.y, step.y) * step.y;
        self.pan += Vec2::new(-dx * self.zoom, dy * self.zoom);
    }

    /// Where the pointer was pressed, in mm (a drag starts there, not where it is noticed).
    pub fn press_mm(&self, ui: &egui::Ui) -> Option<Pos2> {
        ui.input(|i| i.pointer.press_origin())
            .map(|s| self.to_world(self.last_rect, s))
    }

    /// The point the next pick goes to: the keyboard cursor while it is used, else the
    /// mouse at its snap target (GED-011) or on the grid while snap to grid is on (GED-018).
    pub fn pick_point(&self) -> Option<Pos2> {
        self.key_cursor.or(self.cursor_mm.map(|p| {
            let m = self.mouse_point(p);
            Pos2::new(m.x as f32, m.y as f32)
        }))
    }

    /// Where a click at `p` (mm) picks: the object snap target, else the grid point.
    pub fn mouse_point(&self, p: Pos2) -> seized_geom::Point {
        self.snap_target.map_or_else(
            || {
                let s = self.snapped(p);
                seized_geom::pt(f64::from(s.x), f64::from(s.y))
            },
            |t| t.0,
        )
    }

    /// Whether the mouse is drawn to the grid.
    pub fn snaps(&self) -> bool {
        self.snap_grid
    }

    /// `p` on the nearest grid point while snap to grid is on (GED-018).
    pub fn snapped(&self, p: Pos2) -> Pos2 {
        self.snapped_to(p, self.grid_mm)
    }

    /// [`Self::snapped`] with a quarter of the grid (P3D-058: Shift, for fine positions).
    pub fn snapped_finely(&self, p: Pos2) -> Pos2 {
        self.snapped_to(p, self.grid_mm / 4.0)
    }

    fn snapped_to(&self, p: Pos2, g: f32) -> Pos2 {
        if self.snaps() && g > 0.0 {
            Pos2::new((p.x / g).round() * g, (p.y / g).round() * g)
        } else {
            p
        }
    }

    /// Hit tolerance in mm: a few screen points at the current zoom.
    pub fn tolerance_mm(&self) -> f64 {
        f64::from(4.0 / self.zoom)
    }

    /// Draws the sheet and the page's elements and handles pan and zoom. Returns the canvas
    /// response and the element under the cursor, which is drawn highlighted (GED-002).
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        page: &seized_io::scene::FrameView,
        scene: &Scene<'_>,
    ) -> (egui::Response, Option<seized_core::object::ObjectId>) {
        let content = scene.content;
        let sheet_mm = page.size_mm;
        let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let rect = response.rect;
        self.last_rect = rect;
        let sheet = Vec2::new(sheet_mm.0 as f32, sheet_mm.1 as f32);

        if self.needs_fit && rect.width() > 1.0 {
            if self.fitted {
                self.mark();
            }
            self.fit(rect, sheet);
            self.needs_fit = false;
            self.fitted = true;
        }

        // Pan with the middle or right mouse button; the cursor becomes a hand (GED-008).
        if response.dragged_by(PointerButton::Middle)
            || response.dragged_by(PointerButton::Secondary)
        {
            self.pan += response.drag_delta();
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }

        // A 3D mouse moves the page and brings it nearer (HLIB-047); a page does not turn.
        if let Some(m) = crate::mouse3d::take(&response) {
            let time = ui.input(|i| i.time);
            if time - self.last_wheel > 0.6 {
                self.mark();
            }
            self.last_wheel = time;
            self.pan += Vec2::new(m.pan[0] as f32, -m.pan[1] as f32) * rect.height();
            self.zoom_around(rect, rect.center(), m.zoom.exp() as f32);
        }

        // The wheel scrolls or zooms around the cursor by the scroll style; a pinch zooms.
        if let Some(hover) = response.hover_pos() {
            let (events, time) = ui.input(|i| (i.events.clone(), i.time));
            for e in events {
                let action = match e {
                    egui::Event::MouseWheel {
                        unit,
                        delta,
                        modifiers,
                        ..
                    } => {
                        let points = match unit {
                            egui::MouseWheelUnit::Point => delta,
                            egui::MouseWheelUnit::Line => delta * NOTCH,
                            egui::MouseWheelUnit::Page => delta * rect.height(),
                        };
                        match wheel_action(points, modifiers, self.cad_wheel) {
                            WheelAction::Zoom(f) if self.invert_zoom => WheelAction::Zoom(1.0 / f),
                            other => other,
                        }
                    }
                    egui::Event::Zoom(f) => WheelAction::Zoom(f),
                    _ => continue,
                };
                match action {
                    WheelAction::Zoom(f) if (f - 1.0).abs() > f32::EPSILON => {
                        // A turn of the wheel is one step back in the view history.
                        if time - self.last_wheel > 0.6 {
                            self.mark();
                        }
                        self.last_wheel = time;
                        self.zoom_around(rect, hover, f);
                    }
                    WheelAction::Zoom(_) => {}
                    WheelAction::Scroll(d) => self.pan += d,
                }
            }
            let at = self.to_world(rect, hover);
            // The mouse moved on screen: it drives again. Scrolling or zooming under a
            // resting mouse changes the page point beneath it, but is no mouse move.
            if ui.input(|i| i.pointer.delta() != Vec2::ZERO) {
                self.key_cursor = None;
            }
            self.cursor_mm = Some(at);
        } else {
            self.cursor_mm = None;
        }

        if response.double_clicked_by(PointerButton::Middle) {
            self.request_fit();
        }

        let visuals = ui.visuals();
        let dark = visuals.dark_mode;
        let bg = if dark {
            Color32::from_gray(30)
        } else {
            Color32::from_gray(200)
        };
        // The paper and the frame follow the colour scheme (GED-049), not the UI theme.
        let paper = scene.look.paper;
        let color = |index: u8| rgb(seized_core::color::rgb(index, scene.look.background));
        let ink = color(seized_core::color::INK);
        let grid = paper.lerp_to_gamma(ink, 0.25);

        painter.rect_filled(rect, 0.0, bg);

        let sheet_rect = Rect::from_two_pos(
            self.to_screen(rect, Pos2::ZERO),
            self.to_screen(rect, Pos2::new(sheet.x, sheet.y)),
        );
        painter.rect_filled(sheet_rect, 0.0, paper);

        // Grid: skip it when the dots would be too dense to be useful.
        if self.show_grid && self.grid_mm * self.zoom >= 6.0 {
            let visible = sheet_rect.intersect(rect);
            let w0 = self.to_world(rect, visible.left_bottom());
            let w1 = self.to_world(rect, visible.right_top());
            let g = self.grid_mm;
            let mut x = (w0.x / g).ceil() * g;
            while x <= w1.x {
                let mut y = (w0.y / g).ceil() * g;
                while y <= w1.y {
                    painter.circle_filled(self.to_screen(rect, Pos2::new(x, y)), 0.8, grid);
                    y += g;
                }
                x += g;
            }
        }

        // The page's elements, the one under the cursor highlighted (GED-002).
        let hovered = self.cursor_mm.and_then(|c| {
            content
                .hit(
                    seized_geom::pt(f64::from(c.x), f64::from(c.y)),
                    self.tolerance_mm(),
                )
                .map(|it| it.id)
        });
        let lit = hovered.filter(|id| (scene.highlightable)(*id));
        // FUN-021: a group's members are highlighted together.
        let hovered_unit = lit.map(|id| (scene.unit_of)(id));
        let along = lit.map(|id| (scene.along)(id)).unwrap_or_default();
        let under_cursor = |id: seized_core::object::ObjectId| {
            Some(id) == lit
                || along.contains(&id)
                || scene.pointed.contains(&id)
                || hovered_unit.is_some_and(|u| Some(u) != lit && (scene.unit_of)(id) == u)
        };
        let highlight = scene
            .look
            .highlight
            .unwrap_or(visuals.selection.stroke.color);
        let selected_color = scene.look.selected.unwrap_or(visuals.warn_fg_color);
        // Invisible elements, when shown, are drawn in a grey of their own (GED-049).
        let invisible = Color32::from_gray(150);
        let to_screen =
            |p: seized_geom::Point| self.to_screen(rect, Pos2::new(p.x as f32, p.y as f32));
        let mut surface = crate::egui_surface::EguiSurface {
            painter: &painter,
            zoom: self.zoom,
            to_screen: &to_screen,
            images: scene.images,
            greeking: scene.greeking,
        };
        use crate::egui_surface::rgba;
        use seized_io::paint;
        // Plot frame (ADR-0014): from the page's frame, grown with the page scale.
        paint::frame(&mut surface, page, rgba(ink));
        // Background layers first, behind everything (GED-027).
        for it in content.drawn() {
            let marked = if scene.selected.contains(&it.id) {
                Some(selected_color)
            } else if scene.marked.contains(&it.id) {
                Some(visuals.hyperlink_color)
            } else if under_cursor(it.id) {
                Some(highlight)
            } else if it.format.invisible {
                Some(invisible)
            } else {
                None
            };
            let line = marked.unwrap_or_else(|| color(it.format.color));
            let look = paint::Look {
                line: rgba(line),
                fill: rgba(
                    marked.map_or_else(|| color(it.format.fill_color), |c| c.gamma_multiply(0.35)),
                ),
                pattern: rgba(if it.format.fill.solid() {
                    line
                } else {
                    marked.unwrap_or_else(|| color(it.format.fill_color))
                }),
            };
            if let Some(t) = &it.text {
                paint::text(
                    &mut surface,
                    t,
                    scene.fonts.get(&it.id),
                    scene.text_box_mm,
                    look.line,
                );
                if scene.insertion_points {
                    // GED-011, GED-022: a small filled square, the same size at any zoom.
                    let at = to_screen(t.at);
                    painter.rect_filled(Rect::from_center_size(at, Vec2::splat(MARKER)), 0.0, ink);
                }
                continue;
            }
            if let Some(content) = &it.qr {
                paint::qr(
                    &mut surface,
                    &it.shape,
                    content,
                    scene.qr_shift_jis,
                    rgba(marked.unwrap_or(ink)),
                    rgba(paper),
                );
                continue;
            }
            if let Some(file) = &it.image {
                paint::image(&mut surface, &it.shape, file, rgba(ink));
                if let Some(m) = marked {
                    let c: Vec<Pos2> = it.shape.vertices().into_iter().map(to_screen).collect();
                    painter.add(egui::Shape::closed_line(c, Stroke::new(1.5, m)));
                }
                continue;
            }
            if let Some((d, layer_color)) = &it.dim {
                // GED-061: lines in the layer's colour, the value in the dimension's.
                let lines = marked.unwrap_or_else(|| color(*layer_color));
                paint::dimension(&mut surface, d, rgba(lines), look.line);
                continue;
            }
            paint::element(&mut surface, &it.shape, &it.format, &look);
        }
        // Element points of the selection, as unfilled squares; a text's insertion point as
        // a filled one (GED-011).
        for it in content
            .items
            .iter()
            .filter(|it| scene.handles && scene.selected.contains(&it.id))
        {
            for p in it.handles() {
                let c = self.to_screen(rect, Pos2::new(p.x as f32, p.y as f32));
                let square = Rect::from_center_size(c, Vec2::splat(scene.look.grip));
                if it.text.is_some() {
                    painter.rect_filled(square, 0.0, selected_color);
                } else {
                    painter.rect_stroke(
                        square,
                        0.0,
                        Stroke::new(1.0, selected_color),
                        StrokeKind::Inside,
                    );
                }
            }
        }
        // The selection window: solid takes what is wholly inside, dashed also what it
        // touches (GED-023).
        if let Some((a, b)) = scene.window {
            let r = Rect::from_two_pos(self.to_screen(rect, a), self.to_screen(rect, b));
            let stroke = Stroke::new(1.0, highlight);
            if b.x >= a.x {
                painter.rect_stroke(r, 0.0, stroke, StrokeKind::Inside);
            } else {
                let c = [
                    r.left_top(),
                    r.right_top(),
                    r.right_bottom(),
                    r.left_bottom(),
                    r.left_top(),
                ];
                painter.add(egui::Shape::dashed_line(&c, stroke, 6.0, 4.0));
            }
        }
        // GED-022: an arrow at each marked connection point, pointing out of it the way
        // the point faces.
        for (at, direction) in scene.point_arrows {
            let c = self.to_screen(rect, *at);
            let v = direction.vector();
            let d = Vec2::new(v.x as f32, -(v.y as f32));
            let tip = c + d * 12.0;
            let s = Stroke::new(1.5, highlight);
            painter.line_segment([c, tip], s);
            let side = Vec2::new(-d.y, d.x) * 3.5;
            painter.line_segment([tip, tip - d * 5.0 + side], s);
            painter.line_segment([tip, tip - d * 5.0 - side], s);
        }
        // The base point of a base point shift: a small coordinate cross, x and y arms
        // (GED-017).
        if let Some(b) = scene.base {
            let c = self.to_screen(rect, b);
            let s = Stroke::new(1.5, highlight);
            painter.line_segment([c, c + Vec2::X * 14.0], s);
            painter.line_segment([c, c - Vec2::Y * 14.0], s);
            painter.circle_stroke(c, 3.0, s);
        }
        // The object snap target, its marker telling what it is (GED-011).
        if let Some((at, kind)) = self.snap_target {
            use crate::snap::SnapKind;
            let c = self.to_screen(rect, Pos2::new(at.x as f32, at.y as f32));
            let s = Stroke::new(1.5, highlight);
            let m = MARKER;
            match kind {
                SnapKind::ElementPoint => {
                    painter.rect_stroke(
                        Rect::from_center_size(c, Vec2::splat(2.0 * m)),
                        0.0,
                        s,
                        StrokeKind::Middle,
                    );
                }
                SnapKind::Midpoint => {
                    let pts = vec![
                        c + Vec2::new(0.0, -m),
                        c + Vec2::new(m, m),
                        c + Vec2::new(-m, m),
                    ];
                    painter.add(egui::Shape::closed_line(pts, s));
                }
                SnapKind::Center => {
                    painter.circle_stroke(c, m, s);
                    painter.circle_filled(c, 1.5, highlight);
                }
                SnapKind::Intersection => {
                    painter.line_segment([c - Vec2::splat(m), c + Vec2::splat(m)], s);
                    painter.line_segment([c + Vec2::new(-m, m), c + Vec2::new(m, -m)], s);
                }
                SnapKind::Perpendicular => {
                    painter.line_segment([c + Vec2::new(-m, m), c + Vec2::new(m, m)], s);
                    painter.line_segment([c + Vec2::new(0.0, m), c + Vec2::new(0.0, -m)], s);
                }
                // GED-019: a small double cross, and a small circle.
                SnapKind::QuickSnap => {
                    for d in [-m * 0.4, m * 0.4] {
                        painter.line_segment([c + Vec2::new(-m, d), c + Vec2::new(m, d)], s);
                        painter.line_segment([c + Vec2::new(d, -m), c + Vec2::new(d, m)], s);
                    }
                }
                SnapKind::InsertionPoint => {
                    painter.circle_stroke(c, m * 0.6, s);
                }
                SnapKind::Tangent => {
                    painter.circle_stroke(c, m * 0.7, s);
                    painter.line_segment(
                        [
                            c + Vec2::new(-m * 1.4, -m * 0.7),
                            c + Vec2::new(m * 1.4, -m * 0.7),
                        ],
                        s,
                    );
                }
            }
        }
        // Crosshairs through the mouse across the whole editor (GED-049).
        if scene.crosshairs
            && self.key_cursor.is_none()
            && let Some(c) = self.cursor_mm
        {
            let c = self.to_screen(rect, c);
            let s = Stroke::new(1.0, ink.gamma_multiply(0.5));
            painter.line_segment(
                [Pos2::new(rect.left(), c.y), Pos2::new(rect.right(), c.y)],
                s,
            );
            painter.line_segment(
                [Pos2::new(c.x, rect.top()), Pos2::new(c.x, rect.bottom())],
                s,
            );
        }
        // RPT-007: an exclamation mark beside each object a check message is about.
        for (at, category) in scene.message_marks {
            let c = self.to_screen(rect, *at) + Vec2::new(8.0, -8.0);
            let color = match category {
                seized_core::check::Category::Error => visuals.error_fg_color,
                seized_core::check::Category::Warning => visuals.warn_fg_color,
                seized_core::check::Category::Note => visuals.hyperlink_color,
            };
            painter.circle_filled(c, 6.0, color);
            painter.text(
                c,
                egui::Align2::CENTER_CENTER,
                "!",
                egui::FontId::proportional(10.0),
                Color32::WHITE,
            );
        }
        // CON-050: the tracked potential or signal, solid and wide in its kind's colour.
        for (shape, color) in scene
            .tracked
            .iter()
            .flat_map(|(shapes, color)| shapes.iter().map(move |s| (s, *color)))
        {
            for line in shape.flatten(f64::from(0.3 / self.zoom)) {
                let pts: Vec<Pos2> = line
                    .iter()
                    .map(|p| self.to_screen(rect, Pos2::new(p.x as f32, p.y as f32)))
                    .collect();
                painter.add(egui::Shape::line(pts, Stroke::new(3.0, color)));
            }
        }
        // The command's rubber band, and the keyboard cursor as a crosshair (GED-005).
        let band = Stroke::new(1.0, highlight);
        for shape in scene.overlay {
            for line in shape.flatten(f64::from(0.3 / self.zoom)) {
                let pts: Vec<Pos2> = line
                    .iter()
                    .map(|p| self.to_screen(rect, Pos2::new(p.x as f32, p.y as f32)))
                    .collect();
                painter.add(egui::Shape::dashed_line(&pts, band, 6.0, 4.0));
            }
        }
        if let Some(k) = self.key_cursor {
            let c = self.to_screen(rect, k);
            painter.line_segment([c - Vec2::X * 12.0, c + Vec2::X * 12.0], band);
            painter.line_segment([c - Vec2::Y * 12.0, c + Vec2::Y * 12.0], band);
        }
        (response, hovered)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wheel_scrolls_or_zooms_by_the_scroll_style() {
        // GED-008: word processing scrolls, Ctrl zooms; CAD swaps them; Shift goes sideways.
        let up = Vec2::new(0.0, NOTCH);
        let none = egui::Modifiers::NONE;
        let ctrl = egui::Modifiers::CTRL;
        assert_eq!(wheel_action(up, none, false), WheelAction::Scroll(up));
        assert_eq!(wheel_action(up, ctrl, false), WheelAction::Zoom(ZOOM_STEP));
        assert_eq!(wheel_action(up, none, true), WheelAction::Zoom(ZOOM_STEP));
        assert_eq!(wheel_action(up, ctrl, true), WheelAction::Scroll(up));
        assert_eq!(
            wheel_action(-up, none, true),
            WheelAction::Zoom(1.0 / ZOOM_STEP),
            "wheel down zooms out"
        );
        assert_eq!(
            wheel_action(up, egui::Modifiers::SHIFT, true),
            WheelAction::Scroll(Vec2::new(NOTCH, 0.0))
        );
    }

    #[test]
    fn a_drawing_background_of_its_own_brings_its_ink() {
        // HDOC-066: dark ink on a light paper and the other way round.
        use seized_core::color::Background;
        use seized_core::harness_prefs::NAILBOARD_SETTING;
        use seized_core::settings::{Settings, SettingsRegistry};
        use seized_core::value::Value;
        let mut s = Settings::new(SettingsRegistry::standard());
        let nailboard = |s: &Settings| Look::of(s, Some(NAILBOARD_SETTING));
        assert_eq!(nailboard(&s), Look::of(&s, None), "empty: as every page");
        for (paper, side) in [
            ("#10203a", Background::Black),
            ("#fff8dc", Background::White),
        ] {
            s.set(NAILBOARD_SETTING, Value::Text(paper.into())).unwrap();
            assert_eq!(nailboard(&s).background(), side);
        }
        assert_eq!(nailboard(&s).paper, rgb([0xff, 0xf8, 0xdc]));
        assert_eq!(Look::of(&s, None).paper, Color32::WHITE);
    }
}
