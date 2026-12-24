//! The production 3D view (T12.18, ADR-0213; spec BLD-042): the order's mounting layout as
//! boxes next to the work list, in the selected layout space; the selected and the marked items
//! highlighted, the selected one focused, with its dimensions; transparency levels; clipping
//! along Z; view stepping in 45° jumps, zoom in 25 % steps and pan; pins freezing the angle,
//! the zoom or the section; the overview and the clipping layers beside the view; full screen
//! and undocking into a window of its own.

use eframe::egui;
use seized_core::prod_order::{Box3d, BoxKind, WorkStep};
use seized_geom::view3d::v3;

use crate::prod_scene::box_color;
use crate::state::AppState;
use crate::viewport3d::{Mark3d, Viewport3d};

/// The production 3D view's state.
#[derive(Debug)]
pub struct ProductionView3d {
    pub viewport: Viewport3d,
    /// 1 (default): ducts transparent; 2: electrical items, rails, ducts and panels
    /// transparent; 3: electrical items, rails and ducts half transparent, coloured.
    pub level: u8,
    /// How much is cut away from the top, 0 to 1 of the layout's height.
    pub clip: f64,
    /// Pins: the view angle, the zoom and the section stay when the selection changes.
    pub pin_angle: bool,
    pub pin_zoom: bool,
    pub pin_section: bool,
    pub undocked: bool,
    /// The view covers the client; the work list is hidden.
    pub full: bool,
    /// The selected item's dimensions and its place on the panel show.
    pub dimensions: bool,
    pub background: Background,
    /// The layout space shown; none: the first.
    pub space: Option<String>,
    /// The box the view was last focused on (the selected item's).
    pub focused: Option<([f64; 3], [f64; 3])>,
    /// The item it was focused for.
    focused_item: Option<(WorkStep, usize)>,
    /// The 3D models of the parts, as they come from the server.
    pub models: crate::prod_scene::OrderModels,
    /// The drill holes and cut-outs show (BLD-042).
    pub holes: bool,
    /// The selected wire is drawn red when it is black or grey (BLD-042).
    pub dark_wires: bool,
    /// When the animation along the selected connection began (BLD-037).
    pub animated: Option<f64>,
    /// The view is being rotated (a drag over it), for the reduced rotation (BLD-044).
    pub rotating: bool,
}

impl Default for ProductionView3d {
    fn default() -> Self {
        let mut viewport = Viewport3d::default();
        viewport.own_scene = true;
        // From the front and a little above, the way one stands before the cabinet.
        viewport.camera.view.azimuth = -90.0;
        viewport.camera.view.elevation = 60.0;
        // There is nothing to select with a drag here: it turns the view.
        viewport.rotate_mode = true;
        ProductionView3d {
            viewport,
            level: 1,
            clip: 0.0,
            pin_angle: false,
            pin_zoom: false,
            pin_section: false,
            undocked: false,
            full: false,
            dimensions: false,
            background: Background::Application,
            space: None,
            focused: None,
            focused_item: None,
            models: Default::default(),
            holes: false,
            dark_wires: true,
            animated: None,
            rotating: false,
        }
    }
}

/// What is behind the layout (BLD-042: background change).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Background {
    /// The 3D view's own setting.
    #[default]
    Application,
    White,
    Dark,
}

impl Background {
    fn next(self) -> Self {
        match self {
            Background::Application => Background::White,
            Background::White => Background::Dark,
            Background::Dark => Background::Application,
        }
    }

    fn colours(self) -> Option<[[f32; 4]; 2]> {
        match self {
            Background::Application => None,
            Background::White => Some([[1.0; 4]; 2]),
            Background::Dark => Some([[0.1, 0.1, 0.12, 1.0]; 2]),
        }
    }
}

impl ProductionView3d {
    /// Whether the view alone fills the client.
    pub fn covers(&self) -> bool {
        self.full && !self.undocked
    }
}

impl AppState {
    /// Whether the open order has a layout to show, in its work step.
    pub fn production3d_shown(&self) -> bool {
        self.production
            .as_ref()
            .is_some_and(|v| v.step.is_some() && !v.order.data.layout.is_empty())
    }

    /// The 3D view as it stands, as a picture for a comment (BLD-033).
    pub fn production_picture(&self) -> Result<seized_core::mail::MailFile, String> {
        let v = &self.production3d.viewport;
        let (meshes, models) = self.production_scene();
        let img = seized_io::raster3d::render(
            &meshes,
            &models,
            &v.camera,
            v.size_px,
            v.background
                .unwrap_or_else(|| crate::viewport3d::background(&self.settings)),
        );
        Ok(seized_core::mail::MailFile {
            name: "3d-view.png".into(),
            data: seized_io::raster3d::png(&img)?,
        })
    }

    /// The selected item's box and the panel it is on (the largest below it).
    fn production_selected_box(&self) -> Option<(Box3d, Option<Box3d>)> {
        let selected = self
            .production
            .as_ref()
            .and_then(|v| v.step.zip(v.selected))?;
        let boxes = self.production_boxes();
        let b = self.production_box(selected.0, selected.1)?;
        let area = |p: &Box3d| (p.max[0] - p.min[0]) * (p.max[1] - p.min[1]);
        let panel = boxes
            .iter()
            .filter(|p| p.kind == BoxKind::Panel)
            .filter(|p| (0..2).all(|k| p.min[k] <= b.min[k] + 1e-6 && b.max[k] <= p.max[k] + 1e-6))
            .max_by(|p, q| area(p).total_cmp(&area(q)));
        Some(((*b).clone(), panel.map(|p| (*p).clone())))
    }

    /// The dimensions of the selected item and its distance (X, Y) from the panel's left and lower
    /// edge (BLD-035: mounting position, BLD-042: dimensions).
    pub fn production_dimensions(&self) -> Vec<Mark3d> {
        let Some((b, panel)) = self
            .production_selected_box()
            .filter(|_| self.production3d.dimensions)
        else {
            return Vec::new();
        };
        let z = b.max[2];
        let mut out = Vec::new();
        let mut line = |from: [f64; 3], to: [f64; 3], label: &str| {
            let length = (0..3)
                .map(|k| (to[k] - from[k]).powi(2))
                .sum::<f64>()
                .sqrt();
            if length < 0.05 {
                return;
            }
            let (from, to) = (v3(from[0], from[1], from[2]), v3(to[0], to[1], to[2]));
            out.push(Mark3d::Line {
                points: vec![from, to],
                color: egui::Color32::from_rgb(0xc6, 0x28, 0x28),
                width: 2.0,
            });
            out.push(Mark3d::Text {
                at: (from + to) * 0.5,
                text: format!("{label} {length:.1}").trim().to_string(),
            });
        };
        let (lo, hi) = (b.min, b.max);
        line([lo[0], hi[1], z], [hi[0], hi[1], z], "");
        line([hi[0], lo[1], z], [hi[0], hi[1], z], "");
        line([hi[0], lo[1], lo[2]], [hi[0], lo[1], z], "");
        if let Some(p) = panel {
            line([p.min[0], lo[1], z], [lo[0], lo[1], z], "X");
            line([lo[0], p.min[1], z], [lo[0], lo[1], z], "Y");
        }
        out
    }

    /// Focuses the view on the selected item (BLD-042), unless the section is pinned; the
    /// zoom is kept when it is pinned.
    pub fn production_focus(&mut self) {
        let selected = self
            .production
            .as_ref()
            .and_then(|v| v.step.zip(v.selected));
        if selected == self.production3d.focused_item || self.production3d.pin_section {
            return;
        }
        self.production3d.focused_item = selected;
        let found = match self.production_wire() {
            // BLD-037: a connection with its whole way.
            Some(w) => self
                .production_way(w)
                .iter()
                .map(|p| ([p.x, p.y, p.z], [p.x, p.y, p.z]))
                .reduce(|(lo, hi), (p, _)| {
                    (
                        std::array::from_fn(|k| f64::min(lo[k], p[k])),
                        std::array::from_fn(|k| f64::max(hi[k], p[k])),
                    )
                }),
            None => selected
                .and_then(|(s, k)| self.production_box(s, k))
                .map(|b| (b.min, b.max)),
        };
        let Some((lo, hi)) = found else {
            return;
        };
        self.production3d.focused = Some((lo, hi));
        if self.production3d.pin_zoom {
            let c = v3(
                (lo[0] + hi[0]) / 2.0,
                (lo[1] + hi[1]) / 2.0,
                (lo[2] + hi[2]) / 2.0,
            );
            self.production3d.viewport.camera.target = c;
        } else {
            // With its neighbours, which tell where in the cabinet it is.
            const AROUND: f64 = 80.0;
            self.production3d.viewport.zoom_to(
                v3(lo[0] - AROUND, lo[1] - AROUND, lo[2]),
                v3(hi[0] + AROUND, hi[1] + AROUND, hi[2]),
            );
        }
    }

    /// Steps the view angle by 45° (BLD-042), unless the angle is pinned.
    pub fn production_step(&mut self, azimuth: i32, elevation: i32) {
        if self.production3d.pin_angle {
            return;
        }
        let v = &mut self.production3d.viewport.camera.view;
        v.azimuth = (v.azimuth + 45.0 * f64::from(azimuth)).rem_euclid(360.0);
        v.elevation = (v.elevation + 45.0 * f64::from(elevation)).clamp(-90.0, 90.0);
    }

    /// Zooms in (positive) or out by 25 % steps (BLD-042), unless the zoom is pinned.
    pub fn production_zoom(&mut self, steps: i32) {
        if self.production3d.pin_zoom {
            return;
        }
        let c = &mut self.production3d.viewport.camera;
        c.scale = (c.scale / 1.25_f64.powi(steps)).clamp(1e-4, 1e5);
    }
}

/// The view's controls: every one, or with compact buttons (BLD-044) those of daily use with
/// the others in a menu.
fn controls(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    let (compact, undock) = state
        .production_client
        .as_ref()
        .map(|p| (p.user.compact_buttons, p.user.undock))
        .unwrap_or_default();
    ui.horizontal_wrapped(|ui| {
        let mut spaces: Vec<&String> = state
            .production
            .iter()
            .flat_map(|v| v.order.data.layout.iter().map(|b| &b.space))
            .collect();
        spaces.dedup();
        if spaces.len() > 1 {
            let mut chosen = state.production3d.space.clone();
            for (k, sp) in spaces.iter().enumerate() {
                let on = chosen.as_ref().map_or(k == 0, |c| c == *sp);
                if ui.selectable_label(on, *sp).clicked() {
                    chosen = Some((*sp).clone());
                }
            }
            state.production3d.space = chosen;
        }
        if ui
            .small_button("+")
            .on_hover_text(i.tr("Zoom in"))
            .clicked()
        {
            state.production_zoom(1);
        }
        if ui
            .small_button("-")
            .on_hover_text(i.tr("Zoom out"))
            .clicked()
        {
            state.production_zoom(-1);
        }
        if ui.small_button(i.tr("Reset")).clicked() {
            state.production3d.viewport.fit_all();
        }
        let label = format!("{} {}", i.tr("Transparency"), state.production3d.level);
        if ui.button(label).clicked() {
            state.production3d.level = state.production3d.level % 3 + 1;
        }
        if compact {
            ui.menu_button(i.tr("More"), |ui| more_controls(state, ui, undock));
        } else {
            more_controls(state, ui, undock);
        }
    });
}

fn more_controls(state: &mut AppState, ui: &mut egui::Ui, undock: bool) {
    let i = state.i18n.clone();
    for (label, a, e) in [
        ("Left", -1, 0),
        ("Right", 1, 0),
        ("Up", 0, 1),
        ("Down", 0, -1),
    ] {
        if ui.small_button(i.tr(label)).clicked() {
            state.production_step(a, e);
        }
    }
    if ui.small_button(i.tr("Focus")).clicked() {
        state.production3d.focused_item = None;
        state.production_focus();
    }
    let v = &mut state.production3d;
    ui.toggle_value(&mut v.pin_angle, i.tr("Pin angle"));
    ui.toggle_value(&mut v.pin_zoom, i.tr("Pin zoom"));
    ui.toggle_value(&mut v.pin_section, i.tr("Pin section"));
    ui.toggle_value(&mut v.dimensions, i.tr("Dimensions"));
    ui.toggle_value(&mut v.holes, i.tr("Drill holes"));
    ui.toggle_value(&mut v.dark_wires, i.tr("Dark wires red"));
    if ui.small_button(i.tr("Background")).clicked() {
        v.background = v.background.next();
    }
    if !v.undocked {
        ui.toggle_value(&mut v.full, i.tr("Full screen"));
    }
    if undock {
        let label = if v.undocked { "Dock" } else { "Undock" };
        if ui.small_button(i.tr(label)).clicked() {
            v.undocked = !v.undocked;
        }
    }
}

/// The view's controls and the viewport, in `ui`.
fn view(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    state.production_focus();
    state.production_models(ui.ctx());
    let key = state.production_scene_key();
    if !state.production3d.viewport.shows(&key) {
        let (meshes, models) = state.production_scene();
        state.production3d.viewport.set_items(key, meshes, models);
    }
    state.production3d.viewport.background = state.production3d.background.colours();
    let now = ui.input(|i| i.time);
    let mut marks = state.production_dimensions();
    marks.extend(state.production_connection_marks(now));
    state.production3d.viewport.overlay = marks;
    if state.production3d.animated.is_some() && state.production_wire().is_some() {
        ui.ctx().request_repaint();
    }
    controls(state, ui);
    if state
        .production_client
        .as_ref()
        .is_some_and(|p| p.user.overview_areas)
    {
        egui::Panel::left("production_3d_areas")
            .resizable(false)
            .exact_size(120.0)
            .show(ui, |ui| areas(state, ui));
    } else {
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Clipping"));
            ui.add(egui::Slider::new(&mut state.production3d.clip, 0.0..=1.0))
                .labelled_by(l.id);
        });
    }
    let settings = state.settings.clone();
    let v = &mut state.production3d;
    let before = v.viewport.camera;
    v.viewport.ui(ui, &settings, &i);
    // The pins hold against the mouse too; a scene fitted for the first time is no gesture.
    if v.viewport.hovered {
        let c = &mut v.viewport.camera;
        if v.pin_angle {
            c.view = before.view;
        }
        if v.pin_zoom {
            c.scale = before.scale;
        }
        if v.pin_section {
            c.target = before.target;
        }
    }
    v.rotating = v.viewport.hovered && ui.input(|i| i.pointer.is_decidedly_dragging());
}

/// The overview and the clipping layers beside the main view (BLD-042, BLD-044): the layout
/// from the front with the part of it in view, a click going there; and its layers from the
/// side, a drag upwards cutting them away from the top.
fn areas(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    let boxes: Vec<Box3d> = state.production_boxes().into_iter().cloned().collect();
    let Some(first) = boxes.first() else { return };
    let (lo, hi) = boxes.iter().fold((first.min, first.max), |(lo, hi), b| {
        (
            std::array::from_fn(|k| f64::min(lo[k], b.min[k])),
            std::array::from_fn(|k| f64::max(hi[k], b.max[k])),
        )
    });
    let selected = state
        .production
        .as_ref()
        .and_then(|v| v.step.zip(v.selected));
    // The boxes drawn flat: `across` and `up` are the axes shown. The layers are stretched to
    // the area: a cabinet is far flatter than wide.
    let flat = |ui: &mut egui::Ui, across: usize, up: usize, name: &str| {
        let (rect, r) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), 130.0),
            egui::Sense::click_and_drag(),
        );
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, name));
        let (w, h) = (hi[across] - lo[across], hi[up] - lo[up]);
        let kx = f64::from(rect.width()) / w.max(1.0);
        let ky = f64::from(rect.height()) / h.max(1.0);
        let (kx, k) = if up == 2 {
            (kx, ky)
        } else {
            (kx.min(ky), kx.min(ky))
        };
        let c = rect.center();
        let place = move |x: f64, y: f64| {
            egui::pos2(
                c.x + ((x - (lo[across] + hi[across]) / 2.0) * kx) as f32,
                c.y - ((y - (lo[up] + hi[up]) / 2.0) * k) as f32,
            )
        };
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 2.0, ui.visuals().extreme_bg_color);
        for b in &boxes {
            let [cr, cg, cb, _] = box_color(b.kind, 1, b.item == selected && selected.is_some());
            let fill: egui::Color32 = egui::Rgba::from_rgba_unmultiplied(cr, cg, cb, 0.5).into();
            let of = egui::Rect::from_two_pos(
                place(b.min[across], b.min[up]),
                place(b.max[across], b.max[up]),
            );
            if b.kind != BoxKind::Enclosure {
                p.rect_filled(of, 0.0, fill);
            }
            let edge = egui::Stroke::new(0.5, ui.visuals().text_color());
            p.rect_stroke(of, 0.0, edge, egui::StrokeKind::Inside);
        }
        (rect, r, p, k)
    };
    let mark = egui::Stroke::new(1.5, ui.visuals().selection.bg_fill);
    ui.weak(i.tr("Overview"));
    let (rect, r, p, k) = flat(ui, 0, 1, i.tr("Overview"));
    let camera = state.production3d.viewport.camera;
    let middle = rect.center()
        + egui::vec2(
            ((camera.target.x - (lo[0] + hi[0]) / 2.0) * k) as f32,
            (-(camera.target.y - (lo[1] + hi[1]) / 2.0) * k) as f32,
        );
    let (w, h) = state.production3d.viewport.size_px;
    let seen = egui::vec2(w as f32, h as f32) * (camera.scale * k) as f32;
    p.rect_stroke(
        egui::Rect::from_center_size(middle, seen),
        0.0,
        mark,
        egui::StrokeKind::Middle,
    );
    if !state.production3d.pin_section
        && let Some(at) = r.interact_pointer_pos()
    {
        let t = &mut state.production3d.viewport.camera.target;
        t.x = (lo[0] + hi[0]) / 2.0 + f64::from(at.x - rect.center().x) / k;
        t.y = (lo[1] + hi[1]) / 2.0 - f64::from(at.y - rect.center().y) / k;
    }
    ui.weak(i.tr("Clipping"));
    let (rect, r, p, k) = flat(ui, 0, 2, i.tr("Clipping"));
    let clip = &mut state.production3d.clip;
    let depth = (hi[2] - lo[2]).max(1.0);
    if r.dragged() {
        // Up cuts away, down brings back.
        *clip = (*clip - f64::from(r.drag_delta().y) / (depth * k)).clamp(0.0, 1.0);
    }
    if r.double_clicked() {
        *clip = 0.0;
    }
    let y = rect.center().y - ((depth / 2.0 - *clip * depth) * k) as f32;
    p.hline(rect.x_range(), y, mark);
    r.on_hover_text(i.tr("Drag up to cut layers away, down to bring them back"));
}

/// Shows the 3D view beside the work list, over the whole client, or in a window of its own
/// when undocked; nothing for an order without 3D data.
pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    if !state.production3d_shown() {
        // Nothing would lead back from a full view of nothing.
        state.production3d.full = false;
        return;
    }
    // The user may have switched undocking off since (BLD-044).
    if state
        .production_client
        .as_ref()
        .is_some_and(|p| !p.user.undock)
    {
        state.production3d.undocked = false;
    }
    if state.production3d.undocked {
        let ctx = ui.ctx().clone();
        let builder = egui::ViewportBuilder::default()
            .with_title(state.i18n.tr("3D view"))
            .with_inner_size([720.0, 560.0]);
        let id = egui::ViewportId::from_hash_of("production_3d_window");
        ctx.show_viewport_immediate(id, builder, |ui, class| {
            if class == egui::ViewportClass::EmbeddedWindow {
                // A system without further windows shows it inside the client's.
                view(state, ui);
            } else {
                egui::CentralPanel::default().show(ui, |ui| view(state, ui));
                if ui.input(|i| i.viewport().close_requested()) {
                    state.production3d.undocked = false;
                }
            }
        });
    } else if state.production3d.covers() {
        egui::CentralPanel::default().show(ui, |ui| view(state, ui));
    } else {
        egui::Panel::right("production_3d")
            .resizable(true)
            .default_size(ui.available_width() * 0.45)
            .show(ui, |ui| view(state, ui));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_two_makes_mounting_panels_transparent() {
        // BLD-042 AC.
        assert_eq!(box_color(BoxKind::Panel, 1, false)[3], 1.0);
        assert!(box_color(BoxKind::Panel, 2, false)[3] < 1.0);
        assert!(box_color(BoxKind::Rail, 2, false)[3] < 1.0);
        assert!(box_color(BoxKind::Device, 2, false)[3] < 1.0);
        assert!(
            box_color(BoxKind::Duct, 1, false)[3] < 1.0,
            "level 1: ducts"
        );
        assert_eq!(box_color(BoxKind::Rail, 1, false)[3], 1.0);
        assert_eq!(box_color(BoxKind::Device, 3, false)[3], 0.5);
        assert_eq!(
            box_color(BoxKind::Device, 2, true),
            crate::prod_scene::SELECTED
        );
    }

    #[test]
    fn the_selected_item_is_focused() {
        // BLD-042 AC: selecting rail 2 focuses the view on it; a pinned section keeps it.
        use crate::actions::tests::test_state;
        use seized_core::prod_order::{NewOrder, OrderSource, from_rows, template};
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("server");
        let admin = seized_server::init(&dir, "Acme", "admin@example.com", "Admin")
            .unwrap()
            .secret;
        let server: std::sync::Arc<dyn seized_core::cloud::Transport> =
            std::sync::Arc::new(seized_server::InProcess::new(&dir).unwrap());
        let client = seized_cloud::Client::with(server.clone(), &admin);
        let mut data = from_rows(&template()).unwrap();
        let b = |kind, label: &str, x: f64, item| Box3d {
            kind,
            label: label.into(),
            space: "+CAB".into(),
            min: [x, 0.0, 0.0],
            max: [x + 500.0, 35.0, 7.5],
            item,
            model: None,
        };
        data.layout = vec![
            b(BoxKind::Panel, "MP1", 0.0, None),
            b(BoxKind::Rail, "R1", 0.0, Some((WorkStep::RailsAndDucts, 0))),
            b(
                BoxKind::Duct,
                "D1",
                600.0,
                Some((WorkStep::RailsAndDucts, 1)),
            ),
        ];
        let id = client
            .create_order(&NewOrder {
                name: "Cabinet 1".into(),
                source: OrderSource::Data { data },
                workplaces: vec![],
            })
            .unwrap()
            .id;
        let mut s = test_state(tmp.path());
        s.cloud_transport = Some(server);
        crate::cloud_ui::save_connection(
            &s.config.root,
            &crate::cloud_ui::Connection {
                url: "https://orders.example.com".into(),
                token: admin,
            },
        )
        .unwrap();
        s.set_production_mode(true);
        s.production_open_order(&id, WorkStep::RailsAndDucts)
            .unwrap();
        // Installing rail 1 opens rail 2 (the duct), which the view focuses.
        s.production_click(0).unwrap();
        s.production_focus();
        assert_eq!(
            s.production3d.focused,
            Some(([600.0, 0.0, 0.0], [1100.0, 35.0, 7.5]))
        );
        assert_eq!(s.production_scene().0.len(), 3);
        // The selected box is highlighted; level 2 shows the panel transparent.
        s.production3d.level = 2;
        let (scene, _) = s.production_scene();
        assert!(scene[0].color[3] < 1.0);
        assert_eq!(scene[2].color, crate::prod_scene::SELECTED);
        // Clipping cuts the tops away; a pinned section keeps the focus.
        s.production3d.clip = 0.5;
        assert!(
            s.production_scene()
                .0
                .iter()
                .all(|m| m.positions.iter().all(|p| p.z <= 3.75 + 1e-9))
        );
        s.production3d.pin_section = true;
        s.production.as_mut().unwrap().selected = Some(0);
        s.production_focus();
        assert_eq!(s.production3d.focused.unwrap().0, [600.0, 0.0, 0.0]);
        // Stepping in 45 degrees; a pinned angle stays.
        let before = s.production3d.viewport.camera.view.azimuth;
        s.production_step(1, 0);
        assert!(
            ((s.production3d.viewport.camera.view.azimuth - before).rem_euclid(360.0) - 45.0).abs()
                < 1e-9
        );
        s.production3d.pin_angle = true;
        let now = s.production3d.viewport.camera.view.azimuth;
        s.production_step(1, 0);
        assert_eq!(s.production3d.viewport.camera.view.azimuth, now);
    }

    #[test]
    fn reduced_rotation_renders_lines_while_rotating() {
        // BLD-044 AC: twelve edge bars per box while rotating, the box itself otherwise.
        use crate::actions::tests::test_state;
        use seized_core::prod_order::{Order, from_rows, template};
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.set_production_mode(true);
        let mut data = from_rows(&template()).unwrap();
        data.layout = vec![Box3d {
            kind: BoxKind::Panel,
            label: "MP1".into(),
            space: "+CAB".into(),
            min: [0.0, 0.0, 0.0],
            max: [500.0, 500.0, 2.0],
            item: None,
            model: None,
        }];
        let order = Order {
            id: "o".into(),
            name: "Cabinet 1".into(),
            workplaces: vec![],
            groups: Default::default(),
            created: 0,
            edited: 0,
            in_use_by: None,
            check_mode: false,
            data,
            modification_mode: false,
            modifications: vec![],
            steps: Default::default(),
            locks: Default::default(),
            history: vec![],
            instructions: vec![],
            comments: vec![],
            tags: Default::default(),
            activity: vec![],
            people: Default::default(),
        };
        s.production = Some(crate::prod_order_ui::ProductionView::new(order, None, None));
        s.production3d.rotating = true;
        assert_eq!(s.production_scene().0.len(), 1, "full rotation");
        s.production_client.as_mut().unwrap().user.reduced_rotation = true;
        assert_eq!(s.production_scene().0.len(), 12, "lines while rotating");
        s.production3d.rotating = false;
        assert_eq!(s.production_scene().0.len(), 1);
    }
}
