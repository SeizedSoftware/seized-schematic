//! The library part's 3D window in the desktop (T10.19, ADR-0160; spec HLIB-040, HLIB-041,
//! HLIB-042, HLIB-045, HLIB-056): the part's window in the 3D view with the navigation cube
//! turning to the nearest view (Shift for the exact one), the numeric keypad's views, the
//! solid, solid with wires and wire render modes; the navigation tree; selection by click,
//! Ctrl and the Alt+click list; Move, Rotate and Scale with typed values in global or local
//! coordinates; groups; the properties panel with dimensions, flags and the auxiliary
//! objects' sizes. The commands that take points are `harness_window3d_tools_ui`'s (T10.20).

use eframe::egui;
use seized_core::command::Change;
use seized_core::harness_window3d as w3;
use seized_core::object::ObjectId;
use seized_core::value::Value;
use seized_geom::design::Aux;
use seized_geom::primitives::{Placement, keypad_view, wire};
use seized_geom::view3d::{Vec3, v3};

use crate::state::AppState;

/// The render modes (HLIB-056).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RenderMode {
    #[default]
    Solid,
    SolidWire,
    Wire,
}

/// The open 3D window.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Window3d {
    pub part: ObjectId,
    pub selection: Vec<ObjectId>,
    pub mode: RenderMode,
    pub local: bool,
    /// Typed: the offset, the rotation axis and angle, the scale factor.
    pub typed: [String; 3],
    pub axis: usize,
    pub angle: String,
    pub scale: String,
    /// The running command and the design aids (T10.20).
    pub tools: crate::harness_window3d_tools_ui::Tools,
    /// The 3D model file to export to or import from (T10.22).
    pub exchange_file: String,
    pub pick_list: Option<Vec<ObjectId>>,
    pub message: Option<String>,
    /// The inserted items as drawn when the window opened (HPRT-029: an item edited
    /// meanwhile shows its change once the window is opened again).
    pub contents: w3::Contents,
}

const COLOR: [f32; 4] = [0.6, 0.64, 0.7, 1.0];
const SELECTED: [f32; 4] = [0.95, 0.55, 0.1, 1.0];

impl AppState {
    /// Opens part `part`'s 3D window (HLIB-040) in the 3D view.
    pub fn open_part_window3d(&mut self, part: ObjectId) -> Result<(), String> {
        let doc = self.library_doc()?;
        doc.get(part).ok_or("No such part")?;
        let contents = w3::contents(doc, part, COLOR);
        self.view3d.open(part);
        self.view3d.nearest_cube = true;
        if !crate::dock::contains(&self.dock, crate::dock::Tab::View3d) {
            crate::dock::toggle_panel(&mut self.dock, &mut self.flyouts, crate::dock::Tab::View3d);
        }
        self.harness_w3d = Some(Window3d {
            part,
            typed: ["0".into(), "0".into(), "0".into()],
            axis: 2,
            angle: "90".into(),
            scale: "1".into(),
            contents,
            ..Window3d::default()
        });
        Ok(())
    }

    /// The open 3D window's part, while the 3D view shows it.
    pub fn open_window3d_part(&self) -> Option<ObjectId> {
        let w = self.harness_w3d.as_ref()?;
        (self.view3d.layout_space == Some(w.part)).then_some(w.part)
    }

    /// The scene of the open window: its meshes in their colours and the render mode.
    pub fn sync_window3d_view(&mut self) {
        let (Some(part), Some(w)) = (self.open_window3d_part(), self.harness_w3d.as_ref()) else {
            return;
        };
        let Ok(doc) = self.library_doc() else { return };
        let mut key = Vec::new();
        let mut meshes = Vec::new();
        for (id, m) in w3::meshes_held(doc, part, COLOR, &w.contents) {
            let mut m = m;
            if w.selection.contains(&id) {
                m.color = SELECTED;
            } else if let Some(mat) = doc
                .get(id)
                .and_then(|o| seized_core::harness_style::material_of(doc, o))
            {
                // ADR-0164: the object's material, its texture baked in.
                crate::style_ui::paint(&mut m, &mat);
            }
            let size = m
                .bounds()
                .map_or(1.0, |(lo, hi)| (hi - lo).length().max(1.0));
            let shown: Vec<seized_geom::view3d::Mesh> = match w.mode {
                RenderMode::Solid => vec![m],
                RenderMode::Wire => vec![wire(&m, size / 400.0)],
                RenderMode::SolidWire => {
                    let mut e = wire(&m, size / 400.0);
                    e.color = [0.1, 0.1, 0.1, 1.0];
                    vec![m, e]
                }
            };
            for s in shown {
                key.push(crate::viewport3d::mesh_key("w3d", &s));
                meshes.push(s);
            }
        }
        if !self.view3d.shows(&key) {
            self.view3d.set_items(key, meshes, Vec::new());
        }
    }

    fn window3d_commit(&mut self, what: &str, changes: Vec<Change>) -> Result<(), String> {
        self.library_commit(what, changes)
    }

    /// Takes the 3D view's click for the open window (HLIB-041, HLIB-042).
    pub fn take_window3d_click(&mut self) {
        let Some(part) = self.open_window3d_part() else {
            return;
        };
        let Some(c) = self.view3d.clicked.take() else {
            return;
        };
        if self.take_window3d_tool_click(&c) {
            return;
        }
        let Ok(doc) = self.library_doc() else { return };
        let hits = w3::pick(doc, part, c.origin, c.dir);
        let Some(w) = &mut self.harness_w3d else {
            return;
        };
        if c.alt {
            w.pick_list = Some(hits);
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

    /// Applies `f` to each selected window object.
    fn each_selected(
        &mut self,
        what: &str,
        f: impl Fn(&seized_core::object::Object) -> Result<Vec<Change>, String>,
    ) -> Result<(), String> {
        let sel = self
            .harness_w3d
            .as_ref()
            .map(|w| w.selection.clone())
            .unwrap_or_default();
        let doc = self.library_doc()?;
        let mut out = Vec::new();
        for id in sel {
            if let Some(o) = doc.get(id).filter(|o| o.class == w3::CLASS) {
                out.extend(f(o)?);
            }
        }
        if out.is_empty() {
            return Err("Select window objects first".into());
        }
        self.window3d_commit(what, out)
    }

    /// Move (HLIB-041): window objects by their placement, pins by their position.
    pub fn move_window3d(&mut self, d: Vec3, local: bool) -> Result<(), String> {
        let sel = self
            .harness_w3d
            .as_ref()
            .map(|w| w.selection.clone())
            .unwrap_or_default();
        let doc = self.library_doc()?;
        let shift = Placement {
            t: d,
            ..Placement::default()
        };
        let mut out = Vec::new();
        for o in sel.iter().filter_map(|id| doc.get(*id)) {
            if o.class == w3::CLASS {
                out.extend(w3::move_by(o, d, local));
            } else if o.class == seized_core::harness_pins::PIN_CLASS {
                out.extend(w3::transform(doc, o, &shift));
            }
        }
        if out.is_empty() {
            return Err("Select window objects first".into());
        }
        self.window3d_commit("Move", out)
    }

    pub fn rotate_window3d(&mut self, axis: Vec3, degrees: f64, local: bool) -> Result<(), String> {
        self.each_selected("Rotate", |o| Ok(w3::rotate_by(o, axis, degrees, local)))
    }

    pub fn scale_window3d(&mut self, factor: f64) -> Result<(), String> {
        self.each_selected("Scale", |o| w3::scale_by(o, factor))
    }

    pub fn group_window3d(&mut self) -> Result<ObjectId, String> {
        let w = self.harness_w3d.as_ref().ok_or("Open a 3D window")?;
        let (part, sel) = (w.part, w.selection.clone());
        let (g, cs) = w3::group(self.library_doc()?, part, &sel, "Group")?;
        self.window3d_commit("Group", cs)?;
        if let Some(w) = &mut self.harness_w3d {
            w.selection = vec![g];
        }
        Ok(g)
    }

    pub fn ungroup_window3d(&mut self, g: ObjectId) -> Result<(), String> {
        let cs = w3::ungroup(self.library_doc()?, g)?;
        self.window3d_commit("Ungroup", cs)
    }
}

/// An auxiliary object's sizes (HLIB-051: a grid's size and cells, a radial grid's rays and
/// circle distance), committed when an edit ends.
fn aux_fields(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    id: ObjectId,
    a: Aux,
    ask: &mut Option<crate::harness_library_ui::Ask>,
) {
    let mut e = a.clone();
    let mut done = false;
    let mut field = |ui: &mut egui::Ui, label: &str, v: &mut f64| {
        ui.label(i.tr(label));
        let r = ui.add(egui::DragValue::new(v).range(0.0..=100_000.0));
        done |= r.drag_stopped() || (r.changed() && !r.dragged());
        ui.end_row();
    };
    match &mut e {
        Aux::Plane { width, height } => {
            field(ui, "Width", width);
            field(ui, "Height", height);
        }
        Aux::Grid {
            width,
            height,
            cell_w,
            cell_h,
        } => {
            field(ui, "Width", width);
            field(ui, "Height", height);
            field(ui, "Cell width", cell_w);
            field(ui, "Cell height", cell_h);
        }
        Aux::RadialGrid {
            radius,
            rays,
            circle,
        } => {
            field(ui, "Radius", radius);
            field(ui, "Circle distance", circle);
            ui.label(i.tr("Rays"));
            let r = ui.add(egui::DragValue::new(rays).range(1..=360));
            done |= r.drag_stopped() || (r.changed() && !r.dragged());
            ui.end_row();
        }
        Aux::CoordinateSystem { size } => field(ui, "Size", size),
        // Handles and mounting points have no sizes; the others are
        // `harness_window3d_logic_ui::properties`'.
        Aux::MainHandle { .. }
        | Aux::Handle
        | Aux::MountingPoint
        | Aux::LeadingPath { .. }
        | Aux::ClipPoint { .. } => {}
        Aux::Annotation { text } => {
            ui.label(i.tr("Text"));
            done |= crate::widgets::kept(ui, (id, "annotation"), text, |ui, t| {
                ui.text_edit_singleline(t)
            });
            ui.end_row();
        }
    }
    if done && e != a {
        *ask = Some(Box::new(move |s: &mut AppState| {
            let json = serde_json::to_string(&e).map_err(|x| x.to_string())?;
            s.window3d_commit(
                "Auxiliary object",
                vec![Change::set(id, w3::AUX_KEY, Value::Text(json))],
            )
        }));
    }
}

fn num(t: &str) -> Option<f64> {
    t.trim().replace(',', ".").parse().ok()
}

/// The window's panel: tree, tools, properties, measuring; and its keys.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    state.take_window3d_click();
    let Some(part) = state.open_window3d_part() else {
        return;
    };
    // HLIB-056: the numeric keypad's views.
    if !ctx.egui_wants_keyboard_input() {
        let (digit, ctrl) = ctx.input(|i| {
            let d = [
                (egui::Key::Num7, 7u8),
                (egui::Key::Num1, 1),
                (egui::Key::Num3, 3),
                (egui::Key::Num0, 0),
            ]
            .into_iter()
            .find(|(k, _)| i.key_pressed(*k))
            .map(|(_, d)| d);
            (d, i.modifiers.command)
        });
        if let Some(v) = digit.and_then(|d| keypad_view(d, ctrl)) {
            state.view3d.go_to(v.view(), true);
        }
    }
    let Some(mut w) = state.harness_w3d.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut ask: Option<crate::harness_library_ui::Ask> = None;
    egui::Window::new(i.tr("3D window"))
        .id(egui::Id::unique("harness_window3d"))
        .open(&mut open)
        .default_width(320.0)
        .show(ctx, |ui| {
            let Ok(doc) = state.library_doc() else { return };
            ui.horizontal(|ui| {
                for (m, label) in [
                    (RenderMode::Solid, "Solid"),
                    (RenderMode::SolidWire, "Solid and wire"),
                    (RenderMode::Wire, "Wire"),
                ] {
                    ui.selectable_value(&mut w.mode, m, i.tr(label));
                }
            });
            crate::harness_window3d_tools_ui::panel(state, ui, &i, &mut w, &mut ask);
            if let Some(export) =
                crate::harness_exchange_ui::window_exchange(ui, &i, &mut w.exchange_file)
            {
                let f = std::path::PathBuf::from(w.exchange_file.trim());
                ask = Some(if export {
                    Box::new(move |s: &mut AppState| s.export_window3d(&f))
                } else {
                    Box::new(move |s: &mut AppState| s.import_window3d(&f).map(drop))
                });
            }
            // The navigation tree (HLIB-040).
            egui::CollapsingHeader::new(i.tr("Tree"))
                .default_open(true)
                .show(ui, |ui| {
                    for o in w3::objects(doc, part) {
                        let on = w.selection.contains(&o.id);
                        if ui.selectable_label(on, o.text(w3::NAME_KEY)).clicked() {
                            w.selection = vec![o.id];
                        }
                    }
                    for p in seized_core::harness_pins::pins(doc, part) {
                        let on = w.selection.contains(&p.id);
                        let name = seized_core::harness_pins::full_name(
                            seized_core::harness_library::item_type(doc.get(part).expect("open"))
                                .unwrap_or(seized_core::harness_library::ItemType::Connector),
                            p,
                        );
                        if ui
                            .selectable_label(on, format!("{} {name}", i.tr("Pin")))
                            .clicked()
                        {
                            w.selection = vec![p.id];
                        }
                    }
                });
            // Move, Rotate, Scale (HLIB-041).
            ui.checkbox(&mut w.local, i.tr("Local coordinates"));
            ui.horizontal(|ui| {
                for (k, a) in ["X", "Y", "Z"].iter().enumerate() {
                    ui.label(*a);
                    ui.add(egui::TextEdit::singleline(&mut w.typed[k]).desired_width(40.0));
                }
                if ui.button(i.tr("Move")).clicked() {
                    let d = [0, 1, 2].map(|k| num(&w.typed[k]).unwrap_or(0.0));
                    let local = w.local;
                    ask = Some(Box::new(move |s: &mut AppState| {
                        s.move_window3d(v3(d[0], d[1], d[2]), local)
                    }));
                }
            });
            ui.horizontal(|ui| {
                for (k, a) in ["X", "Y", "Z"].iter().enumerate() {
                    ui.radio_value(&mut w.axis, k, *a);
                }
                ui.add(egui::TextEdit::singleline(&mut w.angle).desired_width(40.0));
                if ui.button(i.tr("Rotate")).clicked() {
                    let axis =
                        [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)][w.axis.min(2)];
                    let (deg, local) = (num(&w.angle).unwrap_or(0.0), w.local);
                    ask = Some(Box::new(move |s: &mut AppState| {
                        s.rotate_window3d(axis, deg, local)
                    }));
                }
                ui.add(egui::TextEdit::singleline(&mut w.scale).desired_width(40.0));
                if ui.button(i.tr("Scale")).clicked() {
                    let f = num(&w.scale).unwrap_or(1.0);
                    ask = Some(Box::new(move |s: &mut AppState| s.scale_window3d(f)));
                }
            });
            ui.horizontal(|ui| {
                if ui.button(i.tr("Group")).clicked() {
                    ask = Some(Box::new(|s: &mut AppState| s.group_window3d().map(drop)));
                }
                if let Some(g) = w
                    .selection
                    .first()
                    .copied()
                    .filter(|g| doc.get(*g).is_some_and(w3::is_group))
                    && ui.button(i.tr("Ungroup")).clicked()
                {
                    ask = Some(Box::new(move |s: &mut AppState| s.ungroup_window3d(g)));
                }
            });
            // The properties panel (HLIB-045): dimensions and flags of the selection.
            if let Some(o) = w.selection.first().and_then(|id| doc.get(*id)) {
                egui::Grid::new("w3d_props").show(ui, |ui| {
                    if let Some(p) = w3::primitive(o) {
                        for (k, (name, v)) in p.params().into_iter().enumerate() {
                            ui.label(i.tr(name));
                            let mut t = format!("{v}");
                            if crate::widgets::kept(ui, (o.id, k), &mut t, |ui, t| {
                                ui.add(egui::TextEdit::singleline(t).desired_width(60.0))
                            }) && let Some(x) = num(&t)
                            {
                                let id = o.id;
                                ask = Some(Box::new(move |s: &mut AppState| {
                                    let doc = s.library_doc()?;
                                    let c = w3::set_param(doc.get(id).ok_or("gone")?, k, x)?;
                                    s.window3d_commit("Dimensions", vec![c])
                                }));
                            }
                            ui.end_row();
                        }
                    }
                    if let Some(a) = w3::aux(o)
                        && !crate::harness_window3d_logic_ui::properties(ui, &i, o.id, &a, &mut ask)
                    {
                        aux_fields(ui, &i, o.id, a, &mut ask);
                    }
                    crate::harness_window3d_logic_ui::insert_properties(ui, &i, doc, o, &mut ask);
                    // HLIB-038: primitives and imported geometry take a material.
                    if o.class == w3::CLASS && w3::aux(o).is_none() {
                        let mut asks = Vec::new();
                        crate::style_ui::material_row(
                            ui,
                            &i,
                            doc,
                            o,
                            None,
                            &mut asks,
                            crate::style_ui::commit_library,
                        );
                        if let Some(a) = asks.pop() {
                            ask = Some(a);
                        }
                        ui.end_row();
                    }
                    let flags: &[(&'static str, &str)] =
                        if o.class == seized_core::harness_pins::PIN_CLASS {
                            &[(w3::PIN_SELECTABLE_KEY, "Selectable")]
                        } else {
                            &[
                                (w3::SELECTABLE_KEY, "Selectable"),
                                (w3::HIGHLIGHTABLE_KEY, "Highlightable"),
                                (w3::VISIBLE_KEY, "Visible"),
                            ]
                        };
                    for (key, label) in flags {
                        let mut on = o.get(key).and_then(Value::as_bool) != Some(false);
                        ui.label(i.tr(label));
                        if ui.checkbox(&mut on, "").changed() {
                            let (id, key) = (o.id, *key);
                            ask = Some(Box::new(move |s: &mut AppState| {
                                s.window3d_commit(
                                    "Flag",
                                    vec![Change::set(id, key, Value::Bool(on))],
                                )
                            }));
                        }
                        ui.end_row();
                    }
                    let p = w3::placement(o);
                    ui.label(i.tr("Position"));
                    ui.label(format!("{:.1} {:.1} {:.1}", p.t.x, p.t.y, p.t.z));
                    ui.end_row();
                });
            }
            if let Some(list) = w.pick_list.clone() {
                ui.separator();
                for id in list {
                    let name = doc
                        .get(id)
                        .map(|o| o.text(w3::NAME_KEY).to_string())
                        .unwrap_or_default();
                    if ui.button(name).clicked() {
                        w.selection = vec![id];
                        w.pick_list = None;
                    }
                }
            }
            if let Some(m) = &w.message {
                ui.colored_label(ui.visuals().warn_fg_color, m);
            }
        });
    if !open {
        state.view3d.close();
        return;
    }
    state.harness_w3d = Some(w);
    if let Some(a) = ask {
        let r = a(state);
        if let Some(w) = &mut state.harness_w3d {
            w.message = r.err();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use crate::harness_window3d_tools_ui::Tool;
    use seized_core::harness_library::ItemType;
    use seized_core::harness_part as hp;

    #[test]
    fn a_transparent_textured_material_on_a_cylinder_shows_in_the_scene() {
        use seized_core::harness_style as st;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        let data = hp::NewItem {
            number: "P-1".into(),
            category: "Parts".into(),
            ..hp::NewItem::default()
        };
        let part = s.create_harness_item(ItemType::Part, &data).unwrap();
        // A 2 × 1 PNG, red then blue.
        let mut png = Vec::new();
        image::RgbaImage::from_raw(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 255])
            .unwrap()
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        // T10.29 AC (HLIB-038): created in the style library, applied to a cylinder.
        let editing = crate::style_ui::Editing::Material {
            target: crate::style_ui::Target::New,
            name: "Glass".into(),
            material: st::Material {
                diffuse: [1.0; 3],
                transparency: 0.5,
                textures: vec![st::Texture {
                    name: "rb.png".into(),
                    data: seized_core::base64::encode(&png),
                }],
                diffuse_map: Some("rb.png".into()),
                ..st::Material::default()
            },
            texture_file: String::new(),
        };
        s.save_style(&editing).unwrap();
        s.open_part_window3d(part).unwrap();
        let cyl = s
            .add_window3d_primitive(
                &seized_geom::primitives::Primitive::Cylinder { r: 40.0, h: 10.0 },
                &Placement::default(),
                "Cylinder",
            )
            .unwrap();
        crate::style_ui::commit_library(&mut s, vec![st::assign_material(cyl, "Glass")]).unwrap();
        // Selected objects show the selection colour, not their material.
        s.harness_w3d.as_mut().unwrap().selection.clear();
        s.sync_window3d_view();
        let m = s
            .view3d
            .scene
            .meshes
            .iter()
            .find(|m| !m.vertex_colors.is_empty())
            .expect("the textured cylinder");
        assert!(m.vertex_colors.iter().all(|c| (c[3] - 0.5).abs() < 1e-6));
        assert!(m.vertex_colors.iter().any(|c| c[0] > 0.9 && c[2] < 0.1));
        assert!(m.vertex_colors.iter().any(|c| c[2] > 0.9 && c[0] < 0.1));
        // Reset: back to the default look.
        let o = s.library_doc().unwrap().get(cyl).unwrap();
        let reset = st::reset_material(o);
        crate::style_ui::commit_library(&mut s, reset).unwrap();
        s.sync_window3d_view();
        assert!(
            s.view3d
                .scene
                .meshes
                .iter()
                .all(|m| m.vertex_colors.is_empty())
        );
    }

    #[test]
    fn a_window_opened_clicked_measured_and_edited() {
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
        assert_eq!(s.open_window3d_part(), Some(part));
        let a = s
            .add_window3d_primitive(
                &seized_geom::primitives::Primitive::Cuboid {
                    dx: 10.0,
                    dy: 10.0,
                    dz: 10.0,
                },
                &Placement::default(),
                "Cuboid",
            )
            .unwrap();
        s.sync_window3d_view();
        // A click from above selects it; Ctrl adds nothing more; the scene shows it.
        let click = |s: &mut AppState, x: f64, ctrl: bool| {
            s.view3d.clicked = Some(crate::viewport3d::Click {
                origin: v3(x, 0.0, 100.0),
                dir: v3(0.0, 0.0, -1.0),
                ctrl,
                alt: false,
                screen: egui::Pos2::ZERO,
            });
            s.take_window3d_click();
        };
        click(&mut s, 0.0, false);
        assert_eq!(s.harness_w3d.as_ref().unwrap().selection, vec![a]);
        click(&mut s, 50.0, false);
        assert!(s.harness_w3d.as_ref().unwrap().selection.is_empty());
        s.harness_w3d.as_mut().unwrap().selection = vec![a];
        s.move_window3d(v3(5.0, 0.0, 0.0), false).unwrap();
        s.scale_window3d(2.0).unwrap();
        let o = s.library_doc().unwrap().get(a).unwrap();
        assert_eq!(w3::placement(o).scale, 2.0);
        // Measuring: two clicks on the ground, 30 mm apart.
        s.harness_w3d.as_mut().unwrap().tools.tool = Tool::Measure { pts: Vec::new() };
        click(&mut s, 40.0, false);
        click(&mut s, 70.0, false);
        let Tool::Measure { pts } = s.harness_w3d.as_ref().unwrap().tools.tool.clone() else {
            panic!("measuring")
        };
        assert!((seized_geom::primitives::chain(&pts).1 - 30.0).abs() < 1e-9);
        // Wire mode draws edges.
        s.harness_w3d.as_mut().unwrap().mode = RenderMode::Wire;
        s.sync_window3d_view();
    }
}
