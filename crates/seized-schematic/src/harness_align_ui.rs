//! Alignment in harness 3D documents by clicks (T14.23; spec HPRJ-070, HPRJ-072, HWS-020):
//! what is moved is picked on one object, a coordinate system, an edge, a surface or a point,
//! where it goes on another; N turns the direction round, an axis may be locked, the space
//! bar starts the last command again. And Copy shape and Paste shape between two paths.

use eframe::egui;
use seized_core::harness_align as al;
use seized_core::harness_doc as hd;
use seized_core::harness_manipulate as hm;
use seized_core::harness_measure as ms;
use seized_core::harness_part_logic as lg;
use seized_core::harness_paths as hpa;
use seized_core::object::ObjectId;
use seized_geom::design::{self, Picked};
use seized_geom::primitives::Placement;
use seized_geom::view3d::v3;

use crate::handles3d::{self, PREVIEW, moved};
use crate::harness_scene_ui::Shapes;
use crate::i18n::I18n;
use crate::state::AppState;
use crate::viewport3d::{Click, Mark3d};

/// What an alignment picks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Handles, mounting points and coordinate systems.
    Auxiliary,
    Edges,
    Surfaces,
    Points,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Auxiliary, Kind::Edges, Kind::Surfaces, Kind::Points];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Auxiliary => "Align auxiliary objects",
            Kind::Edges => "Place edge on edge",
            Kind::Surfaces => "Place surface on surface",
            Kind::Points => "Place point on point",
        }
    }

    /// What a click that picks nothing is told.
    fn missing(self) -> &'static str {
        match self {
            Kind::Auxiliary => "Click a handle, a mounting point or a coordinate system",
            Kind::Edges => "Click an edge",
            Kind::Surfaces => "Click a surface",
            Kind::Points => "Click a key point",
        }
    }
}

/// An alignment waiting for its clicks.
#[derive(Debug, Clone)]
pub struct Align {
    kind: Kind,
    source: Option<(ObjectId, Picked)>,
    flip: bool,
    locked: [bool; 3],
    message: Option<String>,
}

/// A path whose shape was copied, and whether it is read from its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shape {
    path: ObjectId,
    reversed: bool,
}

impl AppState {
    /// Starts alignment `kind`.
    pub fn start_harness_align(&mut self, kind: Kind) -> Result<(), String> {
        self.required_harness_document()?;
        self.harness_clicks_anew();
        self.harness_mouse.repeat = Some(kind);
        self.harness_align = Some(Align {
            kind,
            source: None,
            flip: false,
            locked: [false; 3],
            message: None,
        });
        Ok(())
    }

    /// The space bar: the last alignment once more.
    pub(crate) fn repeat_harness_align(&mut self) -> Result<(), String> {
        match self.harness_mouse.repeat {
            Some(kind) => self.start_harness_align(kind),
            None => Ok(()),
        }
    }

    /// N: the direction turned round.
    pub(crate) fn flip_harness_align(&mut self) {
        if let Some(a) = &mut self.harness_align {
            a.flip = !a.flip;
        }
    }

    /// What `kind` picks under `c`: the object it moves or goes to, and the element.
    fn harness_picked(
        &mut self,
        shapes: &Shapes,
        kind: Kind,
        c: &Click,
    ) -> Option<(ObjectId, Picked)> {
        let reach = self.view3d.reach();
        let under = self.harness_objects_under(c);
        let document = self.open_harness_document_id()?;
        let doc = self.project_doc().ok()?;
        // An edge or a corner is still taken a little beside the object; what lies behind the
        // object under the pointer is not.
        let first = under
            .iter()
            .find(|id| doc.get(**id).is_some_and(|o| o.class != hd::PATH_CLASS));
        let mine = |id: ObjectId| first.is_none_or(|f| *f == id);
        let nearest = |points: Vec<(ObjectId, Picked)>| {
            points
                .into_iter()
                .map(|(id, p)| (design::ray_point_distance(c.origin, c.dir, p.at()), id, p))
                .filter(|(d, ..)| *d <= reach)
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, id, p)| (id, p))
        };
        let shown = || {
            doc.children(document)
                .filter(|o| !hd::hidden(o) && hd::selectable(o))
        };
        match kind {
            Kind::Auxiliary => {
                let mut all: Vec<(ObjectId, Picked)> = shown()
                    .filter(|o| o.class == hd::PLACEMENT_CLASS)
                    .flat_map(|o| {
                        let frames = lg::placed_frames(doc, o).into_iter();
                        frames.map(|f| (o.id, Picked::Frame(f)))
                    })
                    .collect();
                all.extend(
                    shown()
                        .filter(|o| seized_core::harness_auxiliary::is_system(o))
                        .map(|o| {
                            let [x, y, z] = hm::origin(doc, o);
                            let frame = Placement {
                                t: v3(x, y, z),
                                ..Placement::default()
                            };
                            (o.id, Picked::Frame(frame))
                        }),
                );
                nearest(all)
            }
            Kind::Points => {
                let own = shapes
                    .all
                    .iter()
                    .filter(|s| mine(s.id) && doc.get(s.id).is_some_and(hd::selectable))
                    .flat_map(|s| s.key_points().iter().map(|p| (s.id, Picked::Point(*p))));
                let mut all: Vec<(ObjectId, Picked)> = ms::owned_key_points(doc, document)
                    .into_iter()
                    .map(|(id, p)| (id, Picked::Point(p)))
                    .collect();
                // A pin, a handle or a point of a path before a corner in the same place.
                for o in shown().filter(|o| o.class == hd::PLACEMENT_CLASS) {
                    let pins = seized_core::harness_navigator::electrical_pins(doc, o);
                    all.extend(pins.into_iter().map(|p| {
                        let [x, y, z] = hpa::pin_position(doc, o, p);
                        (o.id, Picked::Point(v3(x, y, z)))
                    }));
                    let frames = lg::placed_frames(doc, o).into_iter();
                    all.extend(frames.map(|f| (o.id, Picked::Point(f.t))));
                }
                all.extend(own);
                nearest(all)
            }
            Kind::Edges => shapes
                .all
                .iter()
                .filter(|s| mine(s.id) && doc.get(s.id).is_some_and(hd::selectable))
                .filter_map(|s| {
                    let (a, b) = design::nearest_edge(c.origin, c.dir, s.edges(), reach)?;
                    let on = design::ray_line(c.origin, c.dir, a, b - a);
                    let d = design::ray_point_distance(c.origin, c.dir, on);
                    Some((d, s.id, Picked::Edge(a, b)))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, id, p)| (id, p)),
            Kind::Surfaces => {
                let id = *first?;
                shapes
                    .all
                    .iter()
                    .filter(|s| s.id == id)
                    .filter_map(|s| {
                        design::surface(c.origin, c.dir, std::slice::from_ref(&s.mesh))
                            .map(|(_, f)| ((f.point - c.origin).dot(c.dir), f))
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .map(|(_, f)| (id, Picked::Face(f)))
            }
        }
    }

    /// Takes the 3D view's click while an alignment waits for it. `true` when taken.
    pub(crate) fn take_harness_align_click(&mut self) -> bool {
        if self.open_harness_document_id().is_none() {
            return false;
        }
        let Some(kind) = self.harness_align.as_ref().map(|a| a.kind) else {
            return false;
        };
        let Some(c) = self.view3d.clicked.take() else {
            return false;
        };
        let r = self.harness_align_click(kind, &c);
        if let Some(a) = &mut self.harness_align {
            a.message = r.err();
        }
        true
    }

    fn harness_align_click(&mut self, kind: Kind, c: &Click) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let shapes = self.harness_shapes().ok_or("Open a 3D document")?;
        let picked = self
            .harness_picked(&shapes, kind, c)
            .ok_or(kind.missing())?;
        let a = self.harness_align.as_mut().ok_or("No command is waiting")?;
        let Some((source, from)) = a.source else {
            a.source = Some(picked);
            return Ok(());
        };
        if source == picked.0 {
            return Err("Pick the target on another object".into());
        }
        let m = al::motion(from, picked.1, a.flip, a.locked)?;
        let cs = al::align(self.project_doc()?, document, source, &m, Some(picked))?;
        self.harness_project_commit(kind.label(), cs)?;
        self.harness_align = None;
        Ok(())
    }

    /// What was picked, what the next click would pick, and the source where it would go.
    pub(crate) fn harness_align_marks(
        &mut self,
        out: &mut Vec<Mark3d>,
        shapes: &Shapes,
        hover: Option<&Click>,
    ) {
        let Some(a) = self.harness_align.clone() else {
            return;
        };
        let shape = |id: ObjectId, p: &Picked| {
            let Picked::Face(f) = p else { return None };
            // Of an object of several bodies, the one the face is on.
            shapes.all.iter().filter(|s| s.id == id).find(|s| {
                let n = f.normal.normalized();
                s.mesh.triangles.iter().any(|t| {
                    let on = s.mesh.positions[t[0] as usize] - f.point;
                    s.mesh.normal(*t).dot(n) > 1.0 - 1e-6 && on.dot(n).abs() < 1e-6
                })
            })
        };
        if let Some((id, p)) = &a.source {
            handles3d::picked_marks(out, shape(*id, p), p);
        }
        let Some((id, p)) = hover.and_then(|c| self.harness_picked(shapes, a.kind, c)) else {
            return;
        };
        handles3d::picked_marks(out, shape(id, &p), &p);
        let (Some((source, from)), Some(document)) = (a.source, self.open_harness_document_id())
        else {
            return;
        };
        let (Ok(m), Ok(doc)) = (al::motion(from, p, a.flip, a.locked), self.project_doc()) else {
            return;
        };
        if source == id {
            return;
        }
        let with = hm::moving(doc, document, &[source]);
        let edges = shapes.of(&with).flat_map(|s| s.edges());
        handles3d::lines(out, edges.map(|e| moved(e, &m)), PREVIEW);
        let at = from.at();
        if (m.apply(at) - at).length() > 1e-6 {
            handles3d::measured(out, &[at, m.apply(at)]);
        }
    }

    /// Copy shape (HPRJ-072): the selected path's, read from the end marked with Ctrl+click,
    /// else from its start.
    pub fn copy_harness_shape(&mut self) -> Result<(), String> {
        let shape = self.harness_shape_end()?;
        let points = hpa::control_points(self.project_doc()?, shape.path).len();
        if points == 0 {
            return Err("The source needs at least three points".into());
        }
        self.harness_shape = Some(shape);
        Ok(())
    }

    /// Paste shape (HPRJ-072) onto the selected path, from its marked end or its start.
    pub fn paste_harness_shape(&mut self) -> Result<(), String> {
        let from = self.harness_shape.ok_or("Copy the shape of a path first")?;
        let to = self.harness_shape_end()?;
        if from.path == to.path {
            return Err("Select another path than the one copied".into());
        }
        let doc = self.project_doc()?;
        let cs = al::copy_shape(doc, from.path, from.reversed, to.path, to.reversed)?;
        self.harness_project_commit("Paste shape", cs)
    }

    fn harness_shape_end(&self) -> Result<Shape, String> {
        let doc = self.project_doc()?;
        let [path] = self.selection3d[..] else {
            return Err("Select one path".into());
        };
        let o = doc
            .get(path)
            .filter(|o| o.class == hd::PATH_CLASS)
            .ok_or("Select one path")?;
        let last = hpa::points(doc, o).len() - 1;
        let marked = self.harness_mouse.from_end.filter(|p| p.path == path);
        Ok(Shape {
            path,
            reversed: marked.is_some_and(|p| p.k == last),
        })
    }
}

/// The command bar of the waiting alignment.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut a) = state.harness_align.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    egui::Window::new(i.tr(a.kind.label()))
        .id(egui::Id::unique("harness_align"))
        .open(&mut open)
        .resizable(false)
        .anchor(egui::Align2::LEFT_BOTTOM, [12.0, -40.0])
        .show(ctx, |ui| {
            ui.label(i.tr(match a.source {
                None => "Pick on the source",
                Some(_) => "Pick on the target",
            }));
            if a.kind != Kind::Points {
                ui.checkbox(&mut a.flip, i.tr("Flip (N)"));
            }
            ui.horizontal(|ui| {
                ui.label(i.tr("Locked axes"));
                for (on, name) in a.locked.iter_mut().zip(["X", "Y", "Z"]) {
                    ui.checkbox(on, name);
                }
            });
            if let Some(m) = &a.message {
                ui.colored_label(ui.visuals().warn_fg_color, m);
            }
        });
    if open {
        state.harness_align = Some(a);
    }
}

/// The alignment commands and Copy shape in the document panel.
pub fn section(
    ui: &mut egui::Ui,
    i: &I18n,
    document: ObjectId,
    asks: &mut Vec<crate::harness_library_ui::Ask>,
) {
    egui::CollapsingHeader::new(i.tr("Alignment"))
        .id_salt(("harness_alignment", document))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for kind in Kind::ALL {
                    if ui.button(i.tr(kind.label())).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.start_harness_align(kind)
                        }));
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                if ui.button(i.tr("Copy shape")).clicked() {
                    asks.push(Box::new(|s: &mut AppState| s.copy_harness_shape()));
                }
                if ui.button(i.tr("Paste shape")).clicked() {
                    asks.push(Box::new(|s: &mut AppState| s.paste_harness_shape()));
                }
            });
        });
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError, KeyScope};
    for (id, desc, kind) in [
        (
            "harness.align_auxiliary",
            "Bring a handle, a mounting point or a coordinate system of a part onto another's",
            Kind::Auxiliary,
        ),
        (
            "harness.align_edges",
            "Bring an edge of an object onto an edge of another",
            Kind::Edges,
        ),
        (
            "harness.align_surfaces",
            "Bring a surface of an object against a surface of another",
            Kind::Surfaces,
        ),
        (
            "harness.align_points",
            "Bring a key point, pin or control point onto another",
            Kind::Points,
        ),
    ] {
        r.register(
            ActionDef::new(id, kind.label(), desc)
                .scope(KeyScope::View3d)
                .ui_only(),
            move |s: &mut AppState, _| s.start_harness_align(kind).map_err(ActionError::Failed),
        );
    }
    type Command = fn(&mut AppState) -> Result<(), String>;
    let shapes: [(&str, &str, &str, Command); 2] = [
        (
            "harness.copy_shape",
            "Copy shape",
            "Take the shape of the selected path, for Paste shape",
            |s| s.copy_harness_shape(),
        ),
        (
            "harness.paste_shape",
            "Paste shape",
            "Give the selected path the shape that was copied",
            |s| s.paste_harness_shape(),
        ),
    ];
    for (id, name, desc, f) in shapes {
        r.register(
            ActionDef::new(id, name, desc)
                .scope(KeyScope::View3d)
                .ui_only(),
            move |s: &mut AppState, _| f(s).map_err(ActionError::Failed),
        );
    }
}
