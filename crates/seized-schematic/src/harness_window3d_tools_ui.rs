//! Building in a library part's 3D window (T10.20, ADR-0160; spec HLIB-042, HLIB-043,
//! HLIB-044, HLIB-046, HLIB-048, HLIB-049, HLIB-051): the commands that take points (solids,
//! extrusions, revolved extrusions, auxiliary objects, pins, measuring) by click or typed in
//! the command bar, under the design aids; surface, point and edge alignment; patterns.
//! Space repeats the last finished command.

use eframe::egui;
use seized_core::harness_pins as pn;
use seized_core::harness_window3d as w3;
use seized_core::object::ObjectId;
use seized_geom::design::{self, Aux, Constraint, Face, Kind, Pattern};
use seized_geom::primitives::{Placement, chain};
use seized_geom::view3d::{Vec3, v3};

use crate::harness_library_ui::Ask;
use crate::harness_window3d_ui::{RenderMode, Window3d};
use crate::state::AppState;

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
    Measure {
        pts: Vec<Vec3>,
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
    /// The points taken so far, the last one first used by the locks.
    fn points(&self) -> &[Vec3] {
        match self {
            Tool::Solid { pts, .. }
            | Tool::Aux { pts, .. }
            | Tool::Measure { pts }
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
            Tool::Measure { .. } => Tool::Measure { pts: Vec::new() },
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
    pub angle: String,
    pub offset: String,
    pub pin_radius: f64,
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

impl Default for Tools {
    fn default() -> Self {
        Tools {
            tool: Tool::Select,
            last: None,
            aid: Aid::Free,
            lock_axis: 0,
            constraint: None,
            typed: ["0".into(), "0".into(), "0".into()],
            angle: "360".into(),
            offset: "0".into(),
            pin_radius: 0.5,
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

const AXES: [Vec3; 3] = [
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

fn num(t: &str) -> Option<f64> {
    t.trim().replace(',', ".").parse().ok()
}

/// How near the ray a key point snaps, from the window's size.
fn tolerance(doc: &seized_core::object::Document, part: ObjectId) -> f64 {
    let pts = w3::key_points(doc, part);
    let (lo, hi) = pts.iter().fold(
        (
            v3(f64::MAX, f64::MAX, f64::MAX),
            v3(f64::MIN, f64::MIN, f64::MIN),
        ),
        |(lo, hi), p| {
            (
                v3(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z)),
                v3(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z)),
            )
        },
    );
    if pts.is_empty() {
        return 0.5;
    }
    ((hi - lo).length() * 0.02).max(0.5)
}

impl AppState {
    fn tools(&mut self) -> Option<&mut Tools> {
        self.harness_w3d.as_mut().map(|w| &mut w.tools)
    }

    /// Takes a 3D view click for the running command; false when none runs.
    pub fn take_window3d_tool_click(&mut self, c: &crate::viewport3d::Click) -> bool {
        let Some(w) = &self.harness_w3d else {
            return false;
        };
        let part = w.part;
        match &w.tools.tool {
            Tool::Select => false,
            Tool::Align { mode, src } => {
                let (mode, src) = (*mode, *src);
                let r = self.align_click(part, mode, src, c);
                self.report(r);
                true
            }
            Tool::ControlPoint => {
                let r = self.control_point_click(part, c);
                self.report(r);
                true
            }
            _ => {
                let Ok(doc) = self.library_doc() else {
                    return true;
                };
                let tol = tolerance(doc, part);
                let tools = &self.harness_w3d.as_ref().expect("open").tools;
                // The Surface aid's first click picks the plane.
                if tools.aid == Aid::Surface && tools.constraint.is_none() {
                    let meshes: Vec<_> = w3::meshes(doc, part, [1.0; 4])
                        .into_iter()
                        .map(|m| m.1)
                        .collect();
                    let picked =
                        design::surface(c.origin, c.dir, &meshes).map(|(_, f)| Constraint::Plane {
                            origin: f.point,
                            normal: f.normal,
                        });
                    if let Some(t) = self.tools() {
                        t.constraint = picked;
                    }
                    return true;
                }
                let last = tools.tool.points().last().copied();
                let axis = AXES[tools.lock_axis.min(2)];
                let constraint = match (tools.aid, last) {
                    (Aid::Free, _) => Constraint::Ground,
                    (Aid::LockAxis, Some(o)) => Constraint::Axis {
                        origin: o,
                        dir: axis,
                    },
                    (Aid::LockPlane, Some(o)) => Constraint::Plane {
                        origin: o,
                        normal: axis,
                    },
                    _ => tools.constraint.unwrap_or(Constraint::Ground),
                };
                let keys = if tools.aid == Aid::KeyPoint {
                    w3::key_points(doc, part)
                } else {
                    Vec::new()
                };
                if let Some(p) = design::place(c.origin, c.dir, &constraint, &keys, tol) {
                    let r = self.window3d_point(p);
                    self.report(r);
                }
                true
            }
        }
    }

    fn report(&mut self, r: Result<(), String>) {
        if let Some(w) = &mut self.harness_w3d {
            w.message = r.err();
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
                }
                Ok(())
            }
            Tool::Aux { template, pts } => {
                pts.push(p);
                if design::aux_clicks(template).is_some_and(|n| pts.len() < n) {
                    return Ok(());
                }
                let r = design::aux_from_clicks(template, pts, normal);
                self.finish_tool();
                let (a, at) = r?;
                self.add_window3d_aux(part, &a, &at).map(drop)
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
                self.library_commit("Add pin", vec![c])?;
                if let Some(w) = &mut self.harness_w3d {
                    w.selection = vec![id];
                }
                Ok(())
            }
            Tool::Measure { pts } => {
                pts.push(p);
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
    ) -> Result<ObjectId, String> {
        let doc = self.library_doc()?;
        let name =
            seized_core::harness_part_logic::default_name(doc, part, a).unwrap_or_else(|| {
                match a {
                    Aux::Plane { .. } => "Plane",
                    Aux::Grid { .. } => "Grid",
                    Aux::RadialGrid { .. } => "Radial grid",
                    Aux::Annotation { text } => text.as_str(),
                    _ => "Coordinate system",
                }
                .to_string()
            });
        let (id, cs) = w3::add_aux(doc, part, a, at, &name)?;
        self.library_commit("Add auxiliary object", cs)?;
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
        self.add_window3d_aux(part, &a, &at).map(drop)
    }

    /// A control point click (HLIB-052): on a leading path, where the ray meets it.
    fn control_point_click(
        &mut self,
        part: ObjectId,
        c: &crate::viewport3d::Click,
    ) -> Result<(), String> {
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
        c: &crate::viewport3d::Click,
    ) -> Result<(), String> {
        if mode == AlignMode::Surfaces
            && self
                .harness_w3d
                .as_ref()
                .is_some_and(|w| w.mode == RenderMode::Wire)
        {
            return Err("Surfaces are not aligned in the wire render mode".into());
        }
        let doc = self.library_doc()?;
        let tol = tolerance(doc, part);
        let meshes = w3::meshes(doc, part, [1.0; 4]);
        let id = *w3::pick(doc, part, c.origin, c.dir)
            .first()
            .ok_or("Click an object")?;
        let m = &meshes
            .iter()
            .find(|(i, _)| *i == id)
            .ok_or("Click an object")?
            .1;
        let picked = match mode {
            AlignMode::Surfaces => {
                let (_, f) = design::surface(c.origin, c.dir, std::slice::from_ref(m))
                    .ok_or("Click a surface")?;
                Picked::Face(f)
            }
            AlignMode::Points => {
                let keys = design::key_points(m);
                let p = design::place(c.origin, c.dir, &Constraint::Ground, &keys, tol)
                    .filter(|p| keys.contains(p))
                    .ok_or("Click a key point")?;
                Picked::Point(p)
            }
            AlignMode::Edges => {
                let (a, b) = design::nearest_edge(c.origin, c.dir, &design::edges(m), tol)
                    .ok_or("Click an edge")?;
                Picked::Edge(a, b)
            }
        };
        let Some((sid, s)) = src else {
            if let Some(t) = self.tools() {
                t.tool = Tool::Align {
                    mode,
                    src: Some((id, picked)),
                };
            }
            return Ok(());
        };
        if sid == id {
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
        self.library_commit("Align", cs)
    }

    /// Pattern (HLIB-046) of the selection.
    pub fn pattern_window3d(&mut self) -> Result<(), String> {
        let w = self.harness_w3d.as_ref().ok_or("Open a 3D window")?;
        let (sel, pat) = (w.selection.clone(), w.tools.pattern.clone());
        let cs = w3::pattern(self.library_doc()?, &sel, &pat)?;
        self.library_commit("Pattern", cs)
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
    egui::CollapsingHeader::new(i.tr("Handles and items")).show(ui, |ui| {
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
                if ui.small_button(i.tr("Pin")).clicked() {
                    t.tool = Tool::Pin;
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
            ui.horizontal(|ui| {
                ui.label(i.tr("Pin radius"));
                ui.add(egui::DragValue::new(&mut t.pin_radius).range(0.01..=1000.0));
                ui.label(i.tr("Cells"));
                ui.add(egui::DragValue::new(&mut t.grid[0]).range(0.01..=1000.0));
                ui.add(egui::DragValue::new(&mut t.grid[1]).range(0.01..=1000.0));
            });
            ui.horizontal(|ui| {
                ui.label(i.tr("Rays"));
                ui.add(egui::DragValue::new(&mut t.rays).range(1..=360));
                ui.label(i.tr("Circle distance"));
                ui.add(egui::DragValue::new(&mut t.circle).range(0.0..=1000.0));
                ui.label(i.tr("Text"));
                ui.add(egui::TextEdit::singleline(&mut t.note).desired_width(80.0));
            });
            ui.horizontal(|ui| {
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
                ui.label(i.tr("Offset"));
                ui.add(egui::TextEdit::singleline(&mut t.offset).desired_width(40.0));
            });
            if ui
                .selectable_label(matches!(t.tool, Tool::Measure { .. }), i.tr("Measure"))
                .clicked()
            {
                t.tool = if matches!(t.tool, Tool::Measure { .. }) {
                    Tool::Select
                } else {
                    Tool::Measure { pts: Vec::new() }
                };
            }
        });
    // The design aids (HLIB-043).
    ui.horizontal_wrapped(|ui| {
        for (a, label) in Aid::ALL {
            ui.selectable_value(&mut t.aid, a, i.tr(label));
        }
    });
    if matches!(t.aid, Aid::LockAxis | Aid::LockPlane) {
        ui.horizontal(|ui| {
            for (k, a) in ["X", "Y", "Z"].iter().enumerate() {
                ui.radio_value(&mut t.lock_axis, k, *a);
            }
        });
    }
    if t.aid == Aid::Plane {
        ui.horizontal_wrapped(|ui| {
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
        ui.horizontal(|ui| {
            for (k, a) in ["X", "Y", "Z"].iter().enumerate() {
                ui.label(*a);
                ui.add(egui::TextEdit::singleline(&mut t.typed[k]).desired_width(40.0));
            }
            if ui.button(i.tr("OK")).clicked() {
                let p = [0, 1, 2].map(|k| num(&t.typed[k]).unwrap_or(0.0));
                *ask = Some(Box::new(move |s: &mut AppState| {
                    s.window3d_point(v3(p[0], p[1], p[2]))
                }));
            }
        });
        ui.horizontal(|ui| {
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
                ui.add(egui::TextEdit::singleline(&mut t.angle).desired_width(40.0));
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
        if let Tool::Measure { pts } = &t.tool {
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
    if !w.selection.is_empty() {
        egui::CollapsingHeader::new(i.tr("Pattern")).show(ui, |ui| {
            let p = &mut w.tools.pattern;
            egui::Grid::new("w3d_pattern").show(ui, |ui| {
                ui.label("");
                for a in ["X", "Y", "Z"] {
                    ui.label(a);
                }
                ui.end_row();
                ui.label(i.tr("Copies"));
                for c in &mut p.counts {
                    ui.add(egui::DragValue::new(c).range(1..=100));
                }
                ui.end_row();
                ui.label(i.tr("Distance"));
                for o in &mut p.offsets {
                    ui.add(egui::DragValue::new(o));
                }
                ui.end_row();
                ui.label(i.tr("Odd row offset"));
                ui.add(egui::DragValue::new(&mut p.odd_offset));
                ui.end_row();
                ui.label(i.tr("Name prefix"));
                ui.add(egui::TextEdit::singleline(&mut p.prefix).desired_width(60.0));
                ui.end_row();
                ui.label(i.tr("Separator"));
                ui.add(egui::TextEdit::singleline(&mut p.separator).desired_width(30.0));
                ui.end_row();
                ui.label(i.tr("Starting index"));
                ui.add(egui::DragValue::new(&mut p.start));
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
