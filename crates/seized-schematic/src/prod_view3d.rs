//! The production 3D view (T12.18, ADR-0213; spec BLD-042): the order's mounting layout as
//! boxes next to the work list, in the selected layout space; the selected item highlighted
//! and focused; transparency levels; clipping along Z; view stepping in 45° jumps, zoom in
//! 25 % steps and pan; pins freezing the angle, the zoom or the section; undocking into a
//! window of its own.

use eframe::egui;
use seized_core::prod_order::{Box3d, BoxKind, WorkStep};
use seized_geom::view3d::{Mesh, v3};

use crate::state::AppState;
use crate::viewport3d::Viewport3d;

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
    /// The layout space shown; none: the first.
    pub space: Option<String>,
    /// The box the view was last focused on (the selected item's).
    pub focused: Option<([f64; 3], [f64; 3])>,
    /// The item it was focused for.
    focused_item: Option<(WorkStep, usize)>,
    /// The view is being rotated (a drag over it), for the reduced rotation (BLD-044).
    pub rotating: bool,
}

impl Default for ProductionView3d {
    fn default() -> Self {
        ProductionView3d {
            viewport: Viewport3d::default(),
            level: 1,
            clip: 0.0,
            pin_angle: false,
            pin_zoom: false,
            pin_section: false,
            undocked: false,
            space: None,
            focused: None,
            focused_item: None,
            rotating: false,
        }
    }
}

const SELECTED: [f32; 4] = [1.0, 0.8, 0.0, 1.0];

/// The twelve edges of box `min`..`max` as thin bars, opaque (BLD-044: the lines drawn while
/// a reduced rotation turns the view).
fn edges(min: [f64; 3], max: [f64; 3], color: [f32; 4]) -> Vec<Mesh> {
    let t = 0.5;
    let color = [color[0], color[1], color[2], 1.0];
    let mut out = Vec::with_capacity(12);
    for axis in 0..3 {
        let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
        for pa in [min[a], max[a]] {
            for pb in [min[b], max[b]] {
                let mut lo = [0.0; 3];
                let mut hi = [0.0; 3];
                lo[axis] = min[axis];
                hi[axis] = max[axis];
                lo[a] = pa - t;
                hi[a] = pa + t;
                lo[b] = pb - t;
                hi[b] = pb + t;
                out.push(Mesh::cuboid(
                    v3(lo[0], lo[1], lo[2]),
                    v3(hi[0], hi[1], hi[2]),
                    color,
                ));
            }
        }
    }
    out
}

/// The colour of a box of `kind` at transparency `level` (BLD-042), selected or not.
pub fn box_color(kind: BoxKind, level: u8, selected: bool) -> [f32; 4] {
    if selected {
        return SELECTED;
    }
    let (rgb, alpha): ([f32; 3], f32) = match (kind, level) {
        (BoxKind::Enclosure, _) => ([0.75, 0.75, 0.78], 0.15),
        (BoxKind::Duct, 1) => ([0.55, 0.55, 0.6], 0.3),
        (BoxKind::Panel, 2) => ([0.85, 0.85, 0.8], 0.25),
        (BoxKind::Panel, _) => ([0.85, 0.85, 0.8], 1.0),
        (BoxKind::Rail | BoxKind::Duct | BoxKind::Device, 2) => ([0.6, 0.6, 0.65], 0.25),
        (BoxKind::Rail, 3) => ([0.2, 0.5, 0.9], 0.5),
        (BoxKind::Duct, 3) => ([0.3, 0.7, 0.3], 0.5),
        (BoxKind::Device, 3) => ([0.9, 0.4, 0.2], 0.5),
        (BoxKind::Rail, _) => ([0.6, 0.6, 0.65], 1.0),
        (BoxKind::Duct, _) => ([0.55, 0.55, 0.6], 1.0),
        (BoxKind::Device, _) => ([0.35, 0.35, 0.4], 1.0),
    };
    [rgb[0], rgb[1], rgb[2], alpha]
}

impl AppState {
    /// The boxes of the open order's layout space the 3D view shows.
    pub fn production_boxes(&self) -> Vec<&Box3d> {
        let Some(v) = &self.production else {
            return Vec::new();
        };
        let first = v.order.data.layout.first().map(|b| b.space.clone());
        let space = self.production3d.space.clone().or(first);
        v.order
            .data
            .layout
            .iter()
            .filter(|b| Some(&b.space) == space.as_ref())
            .collect()
    }

    /// The scene of the production 3D view (BLD-042): each box in its level's colour, the
    /// selected item highlighted, everything above the clipping height cut away.
    pub fn production_scene(&self) -> Vec<Mesh> {
        let selected = self
            .production
            .as_ref()
            .and_then(|v| v.step.zip(v.selected));
        let boxes = self.production_boxes();
        let (zmin, zmax) = boxes
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| {
                (a.min(x.min[2]), b.max(x.max[2]))
            });
        let cut = zmax - self.production3d.clip.clamp(0.0, 1.0) * (zmax - zmin);
        // BLD-044: reduced rotation draws each box's edges only while the view rotates.
        let lines = self
            .production_client
            .as_ref()
            .is_some_and(|p| p.user.lines_only(self.production3d.rotating));
        boxes
            .iter()
            .flat_map(|b| {
                let color = box_color(b.kind, self.production3d.level, b.item == selected);
                if lines {
                    edges(b.min, b.max, color)
                } else {
                    vec![Mesh::cuboid(
                        v3(b.min[0], b.min[1], b.min[2]),
                        v3(b.max[0], b.max[1], b.max[2]),
                        color,
                    )]
                }
            })
            .map(|mesh| {
                if self.production3d.clip > 0.0 {
                    mesh.clipped(v3(0.0, 0.0, 1.0), cut)
                } else {
                    mesh
                }
            })
            .filter(|m| !m.triangles.is_empty())
            .collect()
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
        let found = self
            .production_boxes()
            .into_iter()
            .find(|b| b.item.is_some() && b.item == selected)
            .map(|b| (b.min, b.max));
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
            self.production3d
                .viewport
                .zoom_to(v3(lo[0], lo[1], lo[2]), v3(hi[0], hi[1], hi[2]));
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

/// The view's controls and the viewport, in `ui`.
fn view(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    state.production_focus();
    let meshes = state.production_scene();
    let keys = meshes
        .iter()
        .enumerate()
        .map(|(k, m)| crate::viewport3d::mesh_key(&format!("production{k}"), m))
        .collect();
    state
        .production3d
        .viewport
        .set_items(keys, meshes, Vec::new());
    let spaces: Vec<String> = {
        let mut s: Vec<String> = state
            .production
            .as_ref()
            .map(|v| {
                v.order
                    .data
                    .layout
                    .iter()
                    .map(|b| b.space.clone())
                    .collect()
            })
            .unwrap_or_default();
        s.dedup();
        s
    };
    ui.horizontal_wrapped(|ui| {
        for sp in &spaces {
            if ui
                .selectable_label(state.production3d.space.as_ref() == Some(sp), sp)
                .clicked()
            {
                state.production3d.space = Some(sp.clone());
            }
        }
        if ui
            .button(format!(
                "{} {}",
                i.tr("Transparency"),
                state.production3d.level
            ))
            .clicked()
        {
            state.production3d.level = state.production3d.level % 3 + 1;
        }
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
        ui.toggle_value(&mut state.production3d.pin_angle, i.tr("Pin angle"));
        ui.toggle_value(&mut state.production3d.pin_zoom, i.tr("Pin zoom"));
        ui.toggle_value(&mut state.production3d.pin_section, i.tr("Pin section"));
        let undock = if state.production3d.undocked {
            "Dock"
        } else {
            "Undock"
        };
        if ui.small_button(i.tr(undock)).clicked() {
            state.production3d.undocked = !state.production3d.undocked;
        }
    });
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Clipping"));
        ui.add(egui::Slider::new(&mut state.production3d.clip, 0.0..=1.0))
            .labelled_by(l.id);
    });
    let settings = state.settings.clone();
    state.production3d.viewport.ui(ui, &settings, &i);
    state.production3d.rotating =
        state.production3d.viewport.hovered && ui.input(|i| i.pointer.is_decidedly_dragging());
}

/// Shows the 3D view beside the work list, or in a window of its own when undocked; nothing
/// for an order without 3D data.
pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    if state
        .production
        .as_ref()
        .is_none_or(|v| v.order.data.layout.is_empty())
    {
        return;
    }
    if state.production3d.undocked {
        let ctx = ui.ctx().clone();
        let title = state.i18n.tr("3D view").to_string();
        egui::Window::new(title)
            .id(egui::Id::unique("production_3d_window"))
            .default_size([480.0, 420.0])
            .show(&ctx, |ui| view(state, ui));
    } else {
        egui::Panel::right("production_3d")
            .resizable(true)
            .default_size(420.0)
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
        assert_eq!(box_color(BoxKind::Device, 2, true), SELECTED);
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
        assert_eq!(s.production_scene().len(), 3);
        // The selected box is highlighted; level 2 shows the panel transparent.
        s.production3d.level = 2;
        let scene = s.production_scene();
        assert!(scene[0].color[3] < 1.0);
        assert_eq!(scene[2].color, SELECTED);
        // Clipping cuts the tops away; a pinned section keeps the focus.
        s.production3d.clip = 0.5;
        assert!(
            s.production_scene()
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
        }];
        let order = Order {
            id: "o".into(),
            name: "Cabinet 1".into(),
            workplaces: vec![],
            created: 0,
            edited: 0,
            in_use_by: None,
            check_mode: false,
            data,
            modification_mode: false,
            modifications: vec![],
            steps: Default::default(),
            locks: Default::default(),
            edit_rules: Default::default(),
            history: vec![],
            instructions: vec![],
            comments: vec![],
            tags: Default::default(),
            activity: vec![],
        };
        s.production = Some(crate::prod_order_ui::ProductionView::new(order, None, None));
        s.production3d.rotating = true;
        assert_eq!(s.production_scene().len(), 1, "full rotation");
        s.production_client.as_mut().unwrap().user.reduced_rotation = true;
        assert_eq!(s.production_scene().len(), 12, "lines while rotating");
        s.production3d.rotating = false;
        assert_eq!(s.production_scene().len(), 1);
    }
}
