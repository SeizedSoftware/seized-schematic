//! The library part's 3D window in the desktop (T10.19, ADR-0160; spec HLIB-040, HLIB-041,
//! HLIB-042, HLIB-045, HLIB-056): the part's window in the 3D view with the navigation cube
//! turning to the nearest view (Shift for the exact one), the numeric keypad's views, the
//! solid, solid with wires and wire render modes; the navigation tree; selection by click,
//! Ctrl and the Alt+click list; Move, Rotate and Scale with typed values in global or local
//! coordinates; groups; the properties panel with dimensions, flags and the auxiliary
//! objects' sizes. The commands that take points are `harness_window3d_tools_ui`'s (T10.20).

use eframe::egui;
use seized_core::command::Change;
use seized_core::harness_pins as pn;
use seized_core::harness_prefs::Colors;
use seized_core::harness_window3d as w3;
use seized_core::object::ObjectId;
use seized_core::value::Value;
use seized_geom::design::Aux;
use seized_geom::primitives::{Placement, keypad_view, wire};
use seized_geom::view3d::{Vec3, v3};

use crate::harness_library_ui::Ask;
use crate::state::AppState;
use crate::widgets::{kept, text_field};

/// The render modes (HLIB-056).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RenderMode {
    #[default]
    Solid,
    SolidWire,
    Wire,
}

/// The open 3D window.
#[derive(Debug, Default)]
pub struct Window3d {
    /// The layout space the 3D view showed before, shown again on Close.
    pub before: Option<ObjectId>,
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
    /// The mouse in the view, and the tree.
    pub view: crate::harness_window3d_view_ui::View,
    pub tree: crate::harness_tree_ui::Tree<ObjectId>,
    /// The connection pin whose mapping is edited (HLIB-050).
    pub mapping: Option<crate::harness_window3d_pins_ui::Mapping>,
    /// The component navigator choosing the item to insert (HLIB-053).
    pub chooser: Option<crate::harness_chooser_ui::Chooser>,
    pub pick_list: Option<Vec<ObjectId>>,
    pub message: Option<String>,
    /// The inserted items as drawn when the window opened (HPRT-029: an item edited
    /// meanwhile shows its change once the window is opened again).
    pub contents: w3::Contents,
}

/// How much larger a selected or hovered pin is drawn (HDOC-064).
const ENLARGED: f64 = 1.6;

/// The length of the axes of a part with nothing in it yet, mm: about a connector's size.
const EMPTY_SIZE: f64 = 30.0;

impl AppState {
    /// Opens part `part`'s 3D window (HLIB-040) in the 3D view.
    pub fn open_part_window3d(&mut self, part: ObjectId) -> Result<(), String> {
        self.library_doc()?.get(part).ok_or("No such part")?;
        self.first_harness_macro(part);
        let doc = self.library_doc()?;
        let contents = w3::contents(doc, part, Colors::of(&self.settings).item);
        self.activate_view3d(None);
        // The project's space the view goes back to: never another part's window.
        let before = match self.open_window3d_part() {
            Some(_) => self.harness_w3d.as_ref().and_then(|w| w.before),
            None => self.view3d.layout_space,
        };
        self.view3d.open_scaled(part, EMPTY_SIZE);
        // The page editor is out of sight: Del and paste must not reach its selection.
        self.canvas.has_keys = false;
        self.view3d.nearest_cube = true;
        if let Some(l) = &mut self.harness_window {
            l.behind = true;
        }
        self.harness_w2d = None;
        self.harness_w3d = Some(Window3d {
            part,
            before,
            typed: ["0".into(), "0".into(), "0".into()],
            axis: 2,
            angle: "90".into(),
            scale: "1".into(),
            contents,
            tools: crate::harness_window3d_tools_ui::Tools::new(&self.settings),
            ..Window3d::default()
        });
        Ok(())
    }

    /// The open 3D window's part, while the 3D view shows it.
    pub fn open_window3d_part(&self) -> Option<ObjectId> {
        let w = self.harness_w3d.as_ref()?;
        (self.view3d.layout_space == Some(w.part)).then_some(w.part)
    }

    /// Closes the 3D window: the view goes back to the project's space it showed before.
    pub fn close_window3d(&mut self) {
        if self.open_window3d_part().is_none() {
            return;
        }
        match self.harness_w3d.take().and_then(|w| w.before) {
            Some(space) => self.view3d.open(space),
            None => self.view3d.close(),
        }
    }

    /// Whether a library part's 3D window or 2D windows cover the work area.
    pub fn library_part_open(&self) -> bool {
        self.open_window3d_part().is_some() || self.harness_w2d.is_some()
    }

    /// The scene of the open window: its meshes in their colours and the render mode.
    pub fn sync_window3d_view(&mut self) {
        let (Some(part), Some(w)) = (self.open_window3d_part(), self.harness_w3d.as_ref()) else {
            return;
        };
        let Ok(doc) = self.library_doc() else { return };
        let colors = Colors::of(&self.settings);
        let enlarge = self
            .settings
            .bool(seized_core::harness_prefs::ENLARGE_PINS_SETTING);
        let mut key = Vec::new();
        let mut meshes = Vec::new();
        let painter = crate::style_ui::Painter::new(doc);
        for b in w3::bodies(doc, part, colors.item, Some(&w.contents)) {
            let mut m = b.mesh;
            let marked = w.selection.contains(&b.id) || w.view.hovered == Some(b.id);
            if enlarge
                && marked
                && doc.get(b.id).is_some_and(|o| o.class == pn::PIN_CLASS)
                && let Some((lo, hi)) = m.bounds()
            {
                let c = (lo + hi) * 0.5;
                for p in &mut m.positions {
                    *p = c + (*p - c) * ENLARGED;
                }
            }
            if w.selection.contains(&b.id) {
                m.color = colors.selected;
            } else if let Some(o) = doc.get(b.look) {
                painter.paint(&mut m, o, &b.frame);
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
            // The axes fit the part: a terminal is a few millimetres, a cabinet metres.
            self.view3d.axis_length = (w3::extent(&meshes) * 0.8).max(5.0);
            self.view3d.set_items(key, meshes, Vec::new());
        }
    }

    /// Commits changes of the open window's part, with the width handle they ask for
    /// (HLIB-054) in the same undo step.
    pub fn window3d_commit(&mut self, what: &str, mut changes: Vec<Change>) -> Result<(), String> {
        let doc = self.library_doc()?;
        if let Some(part) = self.harness_w3d.as_ref().map(|w| w.part)
            && w3::objects(doc, part)
                .iter()
                .any(|o| matches!(w3::aux(o), Some(Aux::Handle)))
        {
            let mut after = doc.clone();
            seized_core::command::apply_raw(&mut after, changes.clone());
            changes.extend(seized_core::harness_part_logic::width_handle(&after, part));
        }
        self.library_commit(what, changes)
    }

    /// Takes the 3D view's click for the open window (HLIB-041, HLIB-042).
    pub fn take_window3d_click(&mut self) {
        if self.open_window3d_part().is_none() {
            return;
        }
        let Some(c) = self.view3d.clicked.take() else {
            return;
        };
        if self.take_window3d_tool_click(&c) {
            return;
        }
        self.select_window3d_click(&c);
    }

    /// Applies `f` to each selected window object.
    fn each_selected(
        &mut self,
        what: &str,
        f: impl Fn(&seized_core::object::Object) -> Result<Vec<Change>, String>,
    ) -> Result<(), String> {
        let sel = self.window3d_selection();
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

    /// Move (HLIB-041) the selection by typed values, along the axes the handles show.
    pub fn move_window3d(&mut self, d: Vec3, local: bool) -> Result<(), String> {
        let sel = self.window3d_selection();
        let axes = w3::frame(self.library_doc()?, &sel, local)
            .ok_or("Select window objects first")?
            .q;
        self.move_window3d_by(&Placement {
            t: axes.rotate(d),
            ..Placement::default()
        })
    }

    /// Rotate (HLIB-041) the selection about an axis of the handles.
    pub fn rotate_window3d(&mut self, axis: Vec3, degrees: f64, local: bool) -> Result<(), String> {
        let sel = self.window3d_selection();
        let f = w3::frame(self.library_doc()?, &sel, local).ok_or("Select window objects first")?;
        self.move_window3d_by(&w3::turn(f.t, f.q.rotate(axis), degrees))
    }

    pub fn scale_window3d(&mut self, factor: f64) -> Result<(), String> {
        self.each_selected("Scale", |o| w3::scale_by(o, factor))
    }

    pub fn group_window3d(&mut self) -> Result<ObjectId, String> {
        let w = self.harness_w3d.as_ref().ok_or("Open a 3D window")?;
        let (part, sel) = (w.part, w.selection.clone());
        let doc = self.library_doc()?;
        let n = w3::objects(doc, part)
            .iter()
            .filter(|o| w3::is_group(o))
            .count();
        let name = format!("{} {}", self.i18n.tr("Group"), n + 1);
        let (g, cs) = w3::group(doc, part, &sel, &name)?;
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

/// An annotation's font (HLIB-051); whether it was changed.
pub fn font_fields(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    font: &mut seized_geom::design::Font,
) -> bool {
    let mut done = false;
    ui.label(i.tr("Font"));
    ui.horizontal(|ui| {
        let r = ui
            .add(egui::DragValue::new(&mut font.size).range(4.0..=200.0))
            .accessible_name(i.tr("Size"))
            .on_hover_text(i.tr("Size"));
        done |= r.drag_stopped() || (r.changed() && !r.dragged());
        done |= ui.toggle_value(&mut font.italic, i.tr("Italic")).changed();
        done |= ui
            .toggle_value(&mut font.underline, i.tr("Underline"))
            .changed();
        done |= color_field(ui, i, &mut font.color);
    });
    done
}

/// A colour stored as `#rrggbb`, chosen on a swatch; whether it was changed.
pub fn color_field(ui: &mut egui::Ui, i: &crate::i18n::I18n, color: &mut String) -> bool {
    let [r, g, b, _] = seized_core::connection_data::rgba(color).unwrap_or([0.5, 0.5, 0.5, 1.0]);
    let mut rgb = [r, g, b].map(|c| (c * 255.0).round() as u8);
    let changed = ui
        .color_edit_button_srgb(&mut rgb)
        .on_hover_text(i.tr("Color"))
        .changed();
    if changed {
        let [r, g, b] = rgb;
        *color = format!("#{r:02x}{g:02x}{b:02x}");
    }
    changed
}

/// An auxiliary object's sizes (HLIB-051: a grid's size and cells, a radial grid's rays and
/// circle distance), committed when an edit ends.
fn aux_fields(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    id: ObjectId,
    a: Aux,
    ask: &mut Option<Ask>,
) {
    let mut e = a.clone();
    let mut done = false;
    let mut field = |ui: &mut egui::Ui, label: &str, v: &mut f64| {
        let l = ui.label(i.tr(label)).id;
        let r = ui
            .add(egui::DragValue::new(v).range(0.0..=100_000.0))
            .labelled_by(l);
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
            let l = ui.label(i.tr("Rays")).id;
            let r = ui
                .add(egui::DragValue::new(rays).range(1..=360))
                .labelled_by(l);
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
        Aux::Annotation { text, font } => {
            let l = ui.label(i.tr("Text")).id;
            done |= kept(ui, (id, "text"), text, |ui, t| {
                ui.add(text_field(t, 180.0)).labelled_by(l)
            });
            ui.end_row();
            done |= font_fields(ui, i, font);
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

/// Fit, Zoom to and Zoom to area (HLIB-042), and highlighting on or off (HLIB-041).
fn view_row(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    w: &mut Window3d,
    ask: &mut Option<Ask>,
) {
    if ui.small_button(i.tr("Fit")).clicked() {
        *ask = Some(Box::new(|s: &mut AppState| s.zoom_window3d(false)));
    }
    let some = !w.selection.is_empty();
    let to = egui::Button::new(i.tr("Zoom to")).small();
    if ui.add_enabled(some, to).clicked() {
        *ask = Some(Box::new(|s: &mut AppState| s.zoom_window3d(true)));
    }
    let area = egui::Button::selectable(w.view.zoom_area, i.tr("Zoom to area")).small();
    if ui.add(area).clicked() {
        w.view.zoom_area = !w.view.zoom_area;
    }
    let mut asks = Vec::new();
    highlighting(state, ui, i, &mut asks);
    if let Some(a) = asks.pop() {
        *ask = Some(a);
    }
}

/// Whether what is under the mouse is highlighted (HLIB-042, HLIB-058): one setting for the
/// 3D and the 2D window.
pub fn highlighting(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    asks: &mut Vec<Ask>,
) {
    use seized_core::harness_visibility::HOVER_SETTING;
    let mut on = state.settings.bool(HOVER_SETTING);
    if ui.checkbox(&mut on, i.tr("Highlighting")).changed() {
        asks.push(Box::new(move |s: &mut AppState| {
            s.set_setting(HOVER_SETTING, Value::Bool(on))
                .map_err(|e| e.to_string())
        }));
    }
}

fn name_field(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    o: &seized_core::object::Object,
    ask: &mut Option<Ask>,
) {
    let l = ui.label(i.tr("Name")).id;
    let id = o.id;
    let mut name = o.text(w3::NAME_KEY).to_string();
    let changed = kept(ui, (id, "name"), &mut name, |ui, t| {
        ui.add(text_field(t, 150.0)).labelled_by(l)
    });
    // An empty name would leave a row of the tree without a label.
    if changed && !name.trim().is_empty() {
        *ask = Some(Box::new(move |s: &mut AppState| {
            let name = Value::Text(name.trim().into());
            s.window3d_commit("Name", vec![Change::set(id, w3::NAME_KEY, name)])
        }));
    }
    ui.end_row();
}

/// An object's position and rotation, in its group's coordinates (HLIB-051, HLIB-056); a pin
/// has a position.
fn placement_fields(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    o: &seized_core::object::Object,
    ask: &mut Option<Ask>,
) {
    let pin = o.class == seized_core::harness_pins::PIN_CLASS;
    let mut p = w3::placement(o);
    if pin {
        p.t = w3::pin_position(o);
    }
    let mut done = false;
    let mut row = |ui: &mut egui::Ui, label: &str, v: &mut [f64; 3]| {
        let l = ui.label(i.tr(label)).id;
        ui.horizontal(|ui| {
            for (k, x) in v.iter_mut().enumerate() {
                let r = ui
                    .add(egui::DragValue::new(x).speed(0.1).max_decimals(3))
                    .labelled_by(l)
                    .on_hover_text(["X", "Y", "Z"][k]);
                done |= r.drag_stopped() || (r.changed() && !r.dragged());
            }
        });
        ui.end_row();
    };
    let mut t = [p.t.x, p.t.y, p.t.z];
    row(ui, "Position", &mut t);
    let turned = p.q.to_xyz();
    let mut deg = turned.map(|d| (d * 1e6).round() / 1e6);
    let shown = deg;
    if !pin {
        row(ui, "Rotation", &mut deg);
    }
    if !done {
        return;
    }
    let id = o.id;
    let q = if deg == shown {
        p.q
    } else {
        seized_geom::model3d::Quat::from_xyz(deg)
    };
    let p = Placement {
        t: v3(t[0], t[1], t[2]),
        q,
        ..p
    };
    *ask = Some(Box::new(move |s: &mut AppState| {
        let cs = if pin {
            w3::set_pin_position(id, p.t)
        } else {
            w3::set_placement(id, &p)
        };
        s.window3d_commit("Position", cs)
    }));
}

fn num(t: &str) -> Option<f64> {
    t.trim().replace(',', ".").parse().ok()
}

/// The 3D window over the work area (HLIB-040): the tree on the left, the tools and
/// properties on the right, the view between them. Panels beside the view, not a window over
/// it: a click on the part must never land on a button that covers it.
pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    state.take_window3d_click();
    panels(state, ui);
    let i = state.i18n.clone();
    state.sync_view3d();
    state.set_label_font(ui.ctx());
    state.view3d.ui(ui, &state.settings, &i);
    if state.open_window3d_part().is_some() {
        state.window3d_mouse(ui.ctx());
    }
}

fn panels(state: &mut AppState, ui: &mut egui::Ui) {
    let Some(part) = state.open_window3d_part() else {
        return;
    };
    let ctx = ui.ctx().clone();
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
    let mut ask: Option<Ask> = None;
    egui::Panel::top("w3d_bar").show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            for (m, label) in [
                (RenderMode::Solid, "Solid"),
                (RenderMode::SolidWire, "Solid and wire"),
                (RenderMode::Wire, "Wire"),
            ] {
                ui.selectable_value(&mut w.mode, m, i.tr(label));
            }
            ui.separator();
            view_row(state, ui, &i, &mut w, &mut ask);
            ui.separator();
            if ui.button(i.tr("Harness library")).clicked() {
                ask = Some(Box::new(|s: &mut AppState| {
                    s.harness_window.get_or_insert_with(Default::default).behind = false;
                    Ok(())
                }));
            }
            if ui.button(i.tr("2D windows")).clicked() {
                ask = Some(Box::new(move |s: &mut AppState| s.open_part_window2d(part)));
            }
            if ui.button(i.tr("Close")).clicked() {
                open = false;
            }
        });
    });
    egui::Panel::left("w3d_tree")
        .default_size(170.0)
        .show(ui, |ui| {
            let Ok(doc) = state.library_doc() else { return };
            if let Some(o) = doc.get(part) {
                ui.strong(seized_core::parts::Part(o).number());
            }
            let rows = crate::harness_window3d_tree_ui::rows(doc, part, &i);
            w.view.tree_hover = w.tree.show(ui, &rows, &mut w.selection).0;
            pick_list(ui, &i, doc, &mut w, &mut ask);
        });
    egui::Panel::right("w3d_tools")
        .default_size(330.0)
        .show(ui, |ui| {
            if let Some(m) = &w.message {
                ui.colored_label(ui.visuals().warn_fg_color, i.tr(m));
            }
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| tools(state, ui, &i, &mut w, &mut ask));
        });
    if !open {
        state.harness_w3d = Some(w);
        state.close_window3d();
        return;
    }
    crate::harness_chooser_ui::window(state, &ctx, &i, &mut w.chooser, &mut ask);
    if let Ok(doc) = state.library_doc() {
        crate::harness_window3d_pins_ui::mapping(&ctx, &i, doc, &mut w, &mut ask);
    }
    state.harness_w3d = Some(w);
    if let Some(a) = ask {
        let r = a(state);
        if let Some(w) = &mut state.harness_w3d {
            w.message = r.err();
        }
    }
}

/// The object selection dialog (HLIB-041), opened by Alt+click: what lies under the pointer
/// and the parts it belongs with, each to be selected, shown or hidden.
fn pick_list(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    doc: &seized_core::object::Document,
    w: &mut Window3d,
    ask: &mut Option<Ask>,
) {
    let Some(list) = w.pick_list.clone() else {
        return;
    };
    let show = |ids: Vec<ObjectId>, on: bool| -> Ask {
        Box::new(move |s: &mut AppState| {
            let cs = ids
                .iter()
                .map(|id| Change::set(*id, w3::VISIBLE_KEY, Value::Bool(on)))
                .collect();
            s.window3d_commit("Visibility", cs)
        })
    };
    let listed: Vec<_> = list.iter().filter_map(|id| doc.get(*id)).collect();
    ui.separator();
    ui.horizontal(|ui| {
        ui.strong(i.tr("Under the mouse"));
        if ui.small_button(i.tr("Close list")).clicked() {
            w.pick_list = None;
        }
    });
    let mut all = listed.iter().all(|o| w3::visible(o));
    if ui.checkbox(&mut all, i.tr("Show all")).changed() {
        *ask = Some(show(list, all));
    }
    for o in listed {
        let name = o.text(w3::NAME_KEY);
        ui.horizontal(|ui| {
            let mut on = w3::visible(o);
            if ui
                .checkbox(&mut on, "")
                .accessible_name(format!("{} {name}", i.tr("Visible")))
                .changed()
            {
                *ask = Some(show(vec![o.id], on));
            }
            if ui
                .selectable_label(w.selection.contains(&o.id), name)
                .clicked()
            {
                w.selection = vec![o.id];
            }
        });
    }
}

/// The commands, the handles and the selection's properties.
fn tools(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    w: &mut Window3d,
    ask: &mut Option<Ask>,
) {
    let Ok(doc) = state.library_doc() else { return };
    crate::harness_window3d_tools_ui::panel(state, ui, i, w, ask);
    crate::harness_exchange_ui::window_exchange(state, ui, i, &w.selection, ask);
    // Move, Rotate, Scale (HLIB-041).
    ui.horizontal_wrapped(|ui| {
        use crate::harness_window3d_view_ui::Handles;
        ui.label(i.tr("Handles"));
        for (h, label, tip) in [
            (Handles::Move, "Move", "Drag an arrow or a square"),
            (
                Handles::Rotate,
                "Rotate",
                "Drag a ring; Ctrl turns in steps of 15°",
            ),
            (Handles::Scale, "Scale", "Drag the end of the line"),
        ] {
            let on = w.view.handles == Some(h);
            let r = ui
                .add(egui::Button::selectable(on, i.tr(label)).small())
                .on_hover_text(i.tr(tip));
            if r.clicked() {
                w.view.handles = (!on).then_some(h);
            }
        }
        ui.checkbox(&mut w.local, i.tr("Local coordinates"));
    });
    ui.horizontal_wrapped(|ui| {
        for (k, a) in ["X", "Y", "Z"].iter().enumerate() {
            let l = ui.label(*a).id;
            ui.add(text_field(&mut w.typed[k], 40.0)).labelled_by(l);
        }
        if ui.button(i.tr("Move")).clicked() {
            let d = [0, 1, 2].map(|k| num(&w.typed[k]).unwrap_or(0.0));
            let local = w.local;
            *ask = Some(Box::new(move |s: &mut AppState| {
                s.move_window3d(v3(d[0], d[1], d[2]), local)
            }));
        }
    });
    ui.horizontal_wrapped(|ui| {
        for (k, a) in ["X", "Y", "Z"].iter().enumerate() {
            ui.radio_value(&mut w.axis, k, *a);
        }
        ui.add(text_field(&mut w.angle, 40.0))
            .accessible_name(i.tr("Angle"));
        if ui.button(i.tr("Rotate")).clicked() {
            let axis = [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)][w.axis.min(2)];
            let (deg, local) = (num(&w.angle).unwrap_or(0.0), w.local);
            *ask = Some(Box::new(move |s: &mut AppState| {
                s.rotate_window3d(axis, deg, local)
            }));
        }
        ui.add(text_field(&mut w.scale, 40.0))
            .accessible_name(i.tr("Scale"));
        if ui.button(i.tr("Scale")).clicked() {
            let f = num(&w.scale).unwrap_or(1.0);
            *ask = Some(Box::new(move |s: &mut AppState| s.scale_window3d(f)));
        }
    });
    ui.horizontal_wrapped(|ui| {
        if ui.button(i.tr("Group")).clicked() {
            *ask = Some(Box::new(|s: &mut AppState| s.group_window3d().map(drop)));
        }
        if let Some(g) = w
            .selection
            .first()
            .copied()
            .filter(|g| doc.get(*g).is_some_and(w3::is_group))
            && ui.button(i.tr("Ungroup")).clicked()
        {
            *ask = Some(Box::new(move |s: &mut AppState| s.ungroup_window3d(g)));
        }
    });
    // The properties panel (HLIB-045): dimensions and flags of the selection.
    if let Some(o) = w.selection.first().and_then(|id| doc.get(*id)) {
        egui::Grid::new("w3d_props").show(ui, |ui| {
            if o.class == w3::CLASS {
                name_field(ui, i, o, ask);
            } else {
                crate::harness_window3d_pins_ui::properties(ui, i, o, ask);
            }
            if let Some(p) = w3::primitive(o) {
                for (k, (name, v)) in p.params().into_iter().enumerate() {
                    let l = ui.label(i.tr(name)).id;
                    let mut t = format!("{v}");
                    if kept(ui, (o.id, k), &mut t, |ui, t| {
                        ui.add(text_field(t, 60.0)).labelled_by(l)
                    }) && let Some(x) = num(&t)
                    {
                        let id = o.id;
                        *ask = Some(Box::new(move |s: &mut AppState| {
                            let doc = s.library_doc()?;
                            let c = w3::set_param(doc.get(id).ok_or("gone")?, k, x)?;
                            s.window3d_commit("Dimensions", vec![c])
                        }));
                    }
                    ui.end_row();
                }
            }
            if let Some(a) = w3::aux(o)
                && !crate::harness_window3d_logic_ui::properties(ui, i, o.id, &a, ask)
            {
                aux_fields(ui, i, o.id, a, ask);
            }
            crate::harness_window3d_logic_ui::insert_properties(ui, i, doc, o, ask);
            // HLIB-038: primitives and imported geometry take a material.
            if o.class == w3::CLASS && w3::aux(o).is_none() {
                let mut asks = Vec::new();
                crate::style_ui::style_row(
                    ui,
                    i,
                    state,
                    crate::style_ui::Home::Library,
                    o,
                    seized_core::harness_style::MATERIAL_CLASS,
                    None,
                    &mut asks,
                );
                if let Some(a) = asks.pop() {
                    *ask = Some(a);
                }
                ui.end_row();
            }
            let flags: &[(&'static str, &str)] = if o.class == seized_core::harness_pins::PIN_CLASS
            {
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
                let l = ui.label(i.tr(label)).id;
                if ui.checkbox(&mut on, "").labelled_by(l).changed() {
                    let (id, key) = (o.id, *key);
                    *ask = Some(Box::new(move |s: &mut AppState| {
                        s.window3d_commit("Flag", vec![Change::set(id, key, Value::Bool(on))])
                    }));
                }
                ui.end_row();
            }
            placement_fields(ui, i, o, ask);
        });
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
        let library = crate::style_ui::Home::Library;
        s.assign_style(library, cyl, st::MATERIAL_CLASS, "Glass")
            .unwrap();
        // Selected objects show the selection colour, not their material.
        s.harness_w3d.as_mut().unwrap().selection.clear();
        s.sync_window3d_view();
        let m = s
            .view3d
            .scene
            .meshes
            .iter()
            .find(|m| m.surface.is_some())
            .expect("the textured cylinder");
        assert!((m.color[3] - 0.5).abs() < 1e-6);
        // On its top, 10 mm up, red left of the middle of a tile and blue right of it.
        let surface = m.surface.as_ref().unwrap();
        let up = v3(0.0, 0.0, 1.0);
        let at = |x: f64| surface.lit(v3(x, 0.0, 10.0), up, up, -up);
        assert!(at(10.0)[0] > 0.9 && at(10.0)[2] < 0.3);
        assert!(at(-10.0)[2] > 0.9 && at(-10.0)[0] < 0.3);
        // Reset: back to the default look.
        let o = s.library_doc().unwrap().get(cyl).unwrap();
        let reset = st::reset(o, st::MATERIAL_CLASS);
        library.commit(&mut s, reset).unwrap();
        s.sync_window3d_view();
        assert!(s.view3d.scene.meshes.iter().all(|m| m.surface.is_none()));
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
                shift: false,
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
        s.harness_w3d.as_mut().unwrap().tools.tool = Tool::measure();
        click(&mut s, 40.0, false);
        click(&mut s, 70.0, false);
        let Tool::Measure { pts, .. } = s.harness_w3d.as_ref().unwrap().tools.tool.clone() else {
            panic!("measuring")
        };
        assert!((seized_geom::primitives::chain(&pts).1 - 30.0).abs() < 1e-9);
        // Wire mode draws edges.
        s.harness_w3d.as_mut().unwrap().mode = RenderMode::Wire;
        s.sync_window3d_view();
    }
}
