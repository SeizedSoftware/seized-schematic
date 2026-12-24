//! Routing with the mouse in the 3D view (T14.10, ADR-0243; spec RTE-007, RTE-014…017,
//! RTE-020, RTE-022…024, RTE-026, MFG-046): the commands that change routes, place and edit
//! routing aids and bend pipes, what they pick, and the dialogs that follow a pick.

use eframe::egui;
use seized_core::command::Change;
use seized_core::free_route3d as fr;
use seized_core::object::{Document, Object, ObjectId};
use seized_core::route_control3d as rc;
use seized_core::route3d;
use seized_core::routing_aids3d::{self as ra, Cuboid, CurvePoint};
use seized_core::routing3d as r3;
use seized_geom::model3d::Rigid;
use seized_geom::pick3d::{Ray, SnapKind};
use seized_geom::view3d::{Mesh, Vec3, v3};

use crate::i18n::I18n;
use crate::pick3d_ui::{
    HOVER_COLOR, LINE_COLOR, Limits, PREVIEW_COLOR, Pick, SNAP_COLOR, Want, box_marks, line, nearer,
};
use crate::routing3d_ui::bar;
use crate::state::AppState;
use crate::tools3d_ui::{Command, Running};
use crate::viewport3d::{Click, Mark3d};

/// A command of the routing menu that picks in the 3D view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wiring {
    ChangeRoute,
    EntryPoint,
    /// A routing connection between two connection points (RTE-022).
    Connection,
    Track,
    Curve,
    Range,
    Cutout,
    Clamp,
    Tie,
    Protection,
    ControlPoint,
    CurveRun,
    AlignCurve,
    AidSize,
    MoveBend,
    NewBend,
    DeleteBend,
    BendRadius,
    BendAngle,
    /// Daisy chains from placement to placement (RTE-030, `net3d_ui.rs`).
    ManualNet,
}

const CARRIER: Want = Want::Wiring(Target::Carrier);
const HOST: Want = Want::Wiring(Target::Line);
const GRIP: Want = Want::Wiring(Target::Grip);
const ARROW: (Want, &str) = (Want::Wiring(Target::Arrow), "Pick an arrow");
const ALONG: (Want, &str) = (
    Want::Wiring(Target::Along),
    "Pick the new place, or type a distance",
);

/// What a step of these commands picks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// Something wires run along: its middle, else the nearest point of it.
    Carrier,
    /// A point of a line: of a routing path or curve.
    Line,
    /// A point to move: a control point, a corner, a segment or an elbow.
    Grip,
    /// One of the arrows at the grip picked.
    Arrow,
    /// A place along the arrow picked.
    Along,
}

impl Wiring {
    /// What it picks, in order, with the prompt of each step.
    pub fn steps(self) -> &'static [(Want, &'static str)] {
        match self {
            Wiring::ChangeRoute => &[
                (CARRIER, "Pick the source routing path"),
                (CARRIER, "Pick the target routing path"),
            ],
            Wiring::EntryPoint => &[(CARRIER, "Pick the wire duct or routing aid to enter at")],
            Wiring::Connection => &[
                (
                    Want::ConnectionPoint,
                    "Pick the source: a connection point, or an item to choose one of its points",
                ),
                (
                    Want::ConnectionPoint,
                    "Pick the target: a connection point, or an item to choose one of its points",
                ),
            ],
            Wiring::Track => &[(CARRIER, "Pick a wire duct, routing path or curve")],
            Wiring::Curve => &[
                (Want::PathPoint, "Pick the start point"),
                (
                    Want::PathPoint,
                    "Pick the next control point; the space bar ends the curve",
                ),
            ],
            Wiring::Range | Wiring::Cutout => &[
                (Want::Surface, "Pick a corner"),
                (Want::Surface, "Pick the opposite corner"),
            ],
            Wiring::Clamp => &[(Want::Surface, "Pick where the clamp goes")],
            Wiring::Tie => &[(HOST, "Pick a routing path or curve")],
            Wiring::Protection => &[
                (HOST, "Pick the start on a routing path or curve"),
                (HOST, "Pick the end on a routing path or curve"),
            ],
            Wiring::ControlPoint => &[(HOST, "Pick the place on a curve")],
            Wiring::CurveRun => &[(GRIP, "Pick a control point"), ARROW, ALONG],
            Wiring::AlignCurve => &[
                (GRIP, "Pick an end of a curve"),
                (
                    Want::Edge,
                    "Pick an edge; with Shift the curve runs against it",
                ),
            ],
            Wiring::AidSize => &[(GRIP, "Pick a corner"), ARROW, ALONG],
            Wiring::MoveBend => &[(GRIP, "Pick a pipe segment or an elbow"), ARROW, ALONG],
            Wiring::NewBend => &[(GRIP, "Pick a pipe segment"), ARROW, ALONG],
            // Its one arrow, inwards, needs no pick.
            Wiring::BendRadius => &[
                (GRIP, "Pick an elbow"),
                (ALONG.0, "Pick or type the bend radius"),
            ],
            Wiring::DeleteBend | Wiring::BendAngle => &[(GRIP, "Pick an elbow")],
            Wiring::ManualNet => &[(
                Want::ConnectionPoint,
                "Pick the placements in the order of the wires; N starts a new daisy chain",
            )],
        }
    }

    /// Whether it starts again when it is done, until it is cancelled.
    pub fn repeats(self) -> bool {
        !matches!(self, Wiring::ChangeRoute | Wiring::EntryPoint)
    }

    pub fn edits(self) -> bool {
        self != Wiring::Track
    }

    pub fn needs_selection(self) -> bool {
        self == Wiring::EntryPoint
    }

    /// Whether every step is on the surface of the first.
    pub fn stays_on_surface(self) -> bool {
        matches!(self, Wiring::Range | Wiring::Cutout)
    }

    pub fn has_options(self) -> bool {
        !matches!(
            self,
            Wiring::EntryPoint
                | Wiring::Track
                | Wiring::AlignCurve
                | Wiring::AidSize
                | Wiring::MoveBend
                | Wiring::NewBend
                | Wiring::DeleteBend
                | Wiring::BendRadius
                | Wiring::ManualNet
        )
    }

    /// Whether the offset of the options counts for its points.
    pub fn has_offset(self) -> bool {
        self == Wiring::Curve
    }

    fn places_accessory(self) -> bool {
        matches!(self, Wiring::Clamp | Wiring::Tie | Wiring::Protection)
    }
}

/// What the orthogonal mode of curves leaves free (RTE-014).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Free {
    #[default]
    All,
    Axis(usize),
    /// The plane at right angles to an axis.
    Plane(usize),
}

impl Free {
    fn next(self) -> Free {
        match self {
            Free::All => Free::Axis(0),
            Free::Axis(k) if k < 2 => Free::Axis(k + 1),
            Free::Axis(_) => Free::Plane(2),
            Free::Plane(2) => Free::Plane(1),
            Free::Plane(1) => Free::Plane(0),
            Free::Plane(_) => Free::All,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Free::All => "Any direction",
            Free::Axis(k) => ["X", "Y", "Z"][k.min(2)],
            Free::Plane(k) => ["YZ", "XZ", "XY"][k.min(2)],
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

/// The number of the arrow to the inside of a bend, beside the three axes.
const INWARD: usize = 3;

/// The axes elbow `e` of `run` can move along (MFG-046): those of the segments before and
/// after it, as far as the segment on its other side can go with it.
fn elbow_axes(run: &fr::Run, e: usize) -> Vec<(usize, Vec3)> {
    let moves = |(_, a): &(usize, Vec3)| run.move_elbow(e, *a).is_ok();
    AXES.into_iter().enumerate().filter(moves).collect()
}

/// `run` with its part `k`, a segment or counted on from there an elbow, moved by `by`, or
/// with a new bend there.
fn bent(run: &fr::Run, w: Wiring, k: usize, by: Vec3) -> Result<fr::Run, String> {
    let segments = run.points.len().saturating_sub(1);
    match w {
        Wiring::NewBend => run.insert_bend(k, by),
        _ if k < segments => run.move_segment(k, by),
        _ => run.move_elbow(k - segments, by),
    }
}

/// A point a command takes hold of.
#[derive(Debug, Clone, PartialEq)]
struct Grip {
    owner: ObjectId,
    /// Which control point, corner, segment or elbow of it.
    part: usize,
    at: Vec3,
    /// The directions it can move in, by axis.
    axes: Vec<(usize, Vec3)>,
}

/// What the running command can pick in the layout space, worked out once per change.
#[derive(Debug, Default)]
struct Targets {
    of: Option<(u64, Wiring, ObjectId)>,
    grips: Vec<Grip>,
    lines: Vec<(ObjectId, Vec<Vec3>)>,
    boxes: Vec<(ObjectId, Cuboid)>,
}

/// The wires and routing aids of the open layout space as the mouse selects them.
#[derive(Debug, Default)]
struct Shown {
    of: Option<(u64, ObjectId)>,
    wires: Vec<(ObjectId, Vec<Vec3>)>,
    aids: Targets,
}

/// The connections a picked path is for (RTE-023, RTE-024), to be ticked in the dialog.
#[derive(Debug, Clone, PartialEq)]
pub struct WireChoice {
    pub purpose: Purpose,
    pub rows: Vec<(ObjectId, bool)>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Purpose {
    /// From these paths to those.
    ChangeRoute(Vec<ObjectId>, Vec<ObjectId>),
    /// The ends of connections, at their source and target, that enter there.
    Entry(ObjectId, Vec<(ObjectId, [bool; 2])>),
}

/// The connection points of an item to choose one of (RTE-022).
#[derive(Debug, Clone)]
struct PointList {
    pick: Pick,
    points: Vec<r3::Point>,
    at: egui::Pos2,
}

/// The options and dialogs of these commands.
#[derive(Debug)]
pub struct WiringTools {
    /// Change route from several paths to several, each choice ended with the space bar.
    pub several: bool,
    /// How many of the picks are source paths, once those are chosen.
    sources: usize,
    /// A new routing connection runs freely instead of through the network.
    pub freely: bool,
    /// How deep a new range is, and a new cut-out.
    pub depths: (f64, f64),
    /// A new cut-out's extra length; negative: the project's.
    pub extra: f64,
    /// A new clamp's width, height and depth.
    pub clamp: (f64, f64, f64),
    /// The bundle diameters a new tie or protection takes.
    pub limits: (f64, f64),
    /// The part of the next accessory (RTE-007).
    pub part: Option<(String, String)>,
    /// What the 3D macro of that part draws: a clamp looks like it.
    body: Option<crate::macro3d_ui::DeviceBody>,
    pub part_chooser: Option<Box<crate::parts_editor::PartsEditor>>,
    /// The angle an elbow gets, degrees.
    pub angle: f64,
    free: Free,
    /// Gradient and bending factor of the control points picked for a new curve.
    shape: Vec<(Vec3, f64)>,
    /// The control point placed or moved last: the keys change it.
    control: Option<(ObjectId, usize)>,
    targets: Targets,
    shown: Shown,
    pub wires: Option<WireChoice>,
    points: Option<PointList>,
    /// The command that waits for items to be framed in the view.
    framing: Option<Framed>,
}

/// A command that takes the items selected before it, else those framed after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Framed {
    /// Generate phase busbar connections (RTE-008).
    Busbars,
    /// Free routing (RTE-021, MFG-046).
    FreeRouting,
}

impl Framed {
    fn prompt(self) -> &'static str {
        match self {
            Framed::Busbars => "Drag a frame around the devices the busbar joins",
            Framed::FreeRouting => "Drag a frame around the devices to route",
        }
    }
}

impl WiringTools {
    /// What the command waiting for a frame asks for.
    pub(crate) fn frame_prompt(&self) -> Option<&'static str> {
        self.framing.map(Framed::prompt)
    }
}

impl Default for WiringTools {
    fn default() -> Self {
        WiringTools {
            several: false,
            sources: 0,
            freely: false,
            depths: (50.0, 5.0),
            extra: -1.0,
            clamp: (20.0, 20.0, 20.0),
            limits: (0.0, 20.0),
            part: None,
            body: None,
            part_chooser: None,
            angle: 45.0,
            free: Free::All,
            shape: Vec::new(),
            control: None,
            targets: Targets::default(),
            shown: Shown::default(),
            wires: None,
            points: None,
            framing: None,
        }
    }
}

/// How long the arrows at a grip are, in reaches of the pointer.
const ARROW_REACH: f64 = 8.0;
/// How far a grip can be moved at once, mm.
const FAR: f64 = 1e5;
/// What one press of the key changes the bending factor by.
const BENDING_STEP: f64 = 0.1;
/// Rings of a protection are this far apart, mm.
const RING_DISTANCE: f64 = 10.0;
const MAX_RINGS: usize = 200;

/// The middle of `line` by its length.
fn middle(line: &[Vec3]) -> Vec3 {
    let total: f64 = line.windows(2).map(|w| (w[1] - w[0]).length()).sum();
    let mut left = total / 2.0;
    for w in line.windows(2) {
        let l = (w[1] - w[0]).length();
        if l >= left && l > 0.0 {
            return w[0] + (w[1] - w[0]) * (left / l);
        }
        left -= l;
    }
    line.first().copied().unwrap_or_default()
}

/// What of `targets` lies under `ray` within `reach`: the nearest point of a line.
fn on_lines(lines: &[(ObjectId, Vec<Vec3>)], ray: &Ray, reach: f64) -> Option<(ObjectId, Vec3)> {
    lines
        .iter()
        .flat_map(|(id, l)| l.windows(2).map(move |w| (*id, ray.nearest_on(w[0], w[1]))))
        .map(|(id, at)| (ray.beside(at), id, at))
        .filter(|((_, beside), ..)| *beside <= reach)
        .min_by(|(a, ..), (b, ..)| nearer(*a, *b))
        .map(|(_, id, at)| (id, at))
}

/// The four corners of a cuboid's front face: right, top.
const CORNERS: [(bool, bool); 4] = [(false, false), (true, false), (true, true), (false, true)];

impl Targets {
    /// The ducts, paths and aids wires run along; ranges as boxes.
    fn carriers(doc: &Document, space: ObjectId, tolerance: f64) -> Targets {
        let mut t = Targets::default();
        for p in r3::all_paths(doc, space, tolerance) {
            t.lines.push((p.source, vec![p.a, p.b]));
        }
        t.boxes = ra::ranges(doc, space);
        for (id, l) in &t.lines {
            t.grips.push(Grip::at(*id, middle(l)));
        }
        for (id, c) in &t.boxes {
            t.grips.push(Grip::at(*id, c.frame.apply(c.size * 0.5)));
        }
        t
    }

    fn of(doc: &Document, space: ObjectId, w: Wiring, tolerance: f64) -> Targets {
        let shapes = |class: &'static str| doc.children(space).filter(move |o| o.class == class);
        match w {
            Wiring::ChangeRoute | Wiring::EntryPoint | Wiring::Track => {
                Targets::carriers(doc, space, tolerance)
            }
            Wiring::Tie | Wiring::Protection => Targets {
                lines: ra::host_lines(doc, space),
                ..Targets::default()
            },
            Wiring::ControlPoint => Targets {
                lines: shapes(ra::CURVE_CLASS)
                    .filter_map(|o| Some((o.id, fr::shape_line(o)?)))
                    .collect(),
                ..Targets::default()
            },
            Wiring::CurveRun | Wiring::AlignCurve => {
                let mut grips = Vec::new();
                for o in shapes(ra::CURVE_CLASS) {
                    let points = ra::curve_points(o);
                    let last = points.len().saturating_sub(1);
                    for (k, p) in points.iter().enumerate() {
                        let end = k == 0 || k == last;
                        // The ends of a freely routed connection are its connection points.
                        let fits = match w {
                            Wiring::AlignCurve => end,
                            _ => !(end && fr::is_free(o)),
                        };
                        if fits {
                            grips.push(Grip {
                                part: k,
                                axes: AXES.into_iter().enumerate().collect(),
                                ..Grip::at(o.id, p.at)
                            });
                        }
                    }
                }
                Targets {
                    grips,
                    ..Targets::default()
                }
            }
            Wiring::AidSize => {
                let mut grips = Vec::new();
                for (o, c) in doc
                    .children(space)
                    .filter(|o| [ra::RANGE_CLASS, ra::CUTOUT_CLASS].contains(&o.class.as_str()))
                    .filter_map(|o| Some((o, Cuboid::of(o)?)))
                {
                    for (part, (right, top)) in CORNERS.into_iter().enumerate() {
                        // A cut-out is as deep as what it leads through.
                        let axes = if o.class == ra::RANGE_CLASS { 3 } else { 2 };
                        grips.push(Grip {
                            part,
                            axes: (0..axes)
                                .map(|k| (k, c.frame.apply_direction(AXES[k])))
                                .collect(),
                            ..Grip::at(o.id, c.corner(right, top))
                        });
                    }
                }
                Targets {
                    grips,
                    ..Targets::default()
                }
            }
            Wiring::MoveBend
            | Wiring::NewBend
            | Wiring::DeleteBend
            | Wiring::BendRadius
            | Wiring::BendAngle => {
                let mut grips = Vec::new();
                for o in shapes(fr::RUN_CLASS) {
                    let run = fr::Run::of(o);
                    let points = &run.points;
                    let segments = points.len().saturating_sub(1);
                    for e in (0..run.elbows()).filter(|_| w != Wiring::NewBend) {
                        let axes = match w {
                            Wiring::MoveBend => elbow_axes(&run, e),
                            Wiring::BendRadius => {
                                run.inward(e).map(|a| (INWARD, a)).into_iter().collect()
                            }
                            _ => Vec::new(),
                        };
                        if axes.is_empty() && matches!(w, Wiring::MoveBend | Wiring::BendRadius) {
                            continue;
                        }
                        // Elbows count on after the segments.
                        let before = if w == Wiring::MoveBend { segments } else { 0 };
                        grips.push(Grip {
                            part: before + e,
                            axes,
                            ..Grip::at(o.id, points[e + 1])
                        });
                    }
                    if !matches!(w, Wiring::MoveBend | Wiring::NewBend) {
                        continue;
                    }
                    for (k, s) in points.windows(2).enumerate() {
                        // The first and last segments end in connection points.
                        if w == Wiring::MoveBend && (k == 0 || k + 2 == points.len()) {
                            continue;
                        }
                        let along = (s[1] - s[0]).normalized();
                        let across = |(_, a): &(usize, Vec3)| along.dot(*a).abs() < 1e-6;
                        grips.push(Grip {
                            part: k,
                            axes: AXES.into_iter().enumerate().filter(across).collect(),
                            ..Grip::at(o.id, (s[0] + s[1]) * 0.5)
                        });
                    }
                }
                Targets {
                    grips,
                    ..Targets::default()
                }
            }
            Wiring::Connection
            | Wiring::Curve
            | Wiring::Range
            | Wiring::Cutout
            | Wiring::Clamp
            | Wiring::ManualNet => Targets::default(),
        }
    }
}

impl Grip {
    fn at(owner: ObjectId, at: Vec3) -> Grip {
        Grip {
            owner,
            part: 0,
            at,
            axes: Vec::new(),
        }
    }
}

/// `at` on the grip's axis through `from`.
fn along(from: Vec3, axis: Vec3, at: Vec3) -> Vec3 {
    from + axis * (at - from).dot(axis)
}

impl AppState {
    /// Works out what the running command can pick and what the mouse selects, when the
    /// project changed since.
    pub(crate) fn refresh_wiring(&mut self) {
        let (Some(space), Some(s)) = (self.mouse_space(), self.session()) else {
            return;
        };
        let revision = s.doc.revision();
        if self.tools3d.wiring.shown.of != Some((revision, space)) {
            self.tools3d.wiring.shown = Shown::of(&s.doc, space);
        }
        let Some(Command::Wiring(w)) = self.tools3d.running.as_ref().map(|r| r.command) else {
            return;
        };
        if self.tools3d.wiring.targets.of == Some((revision, w, space)) {
            return;
        }
        let listed: Vec<ObjectId> = if w == Wiring::ChangeRoute {
            // Those the wiring manager lists: what the user looks at.
            let rows = self.wiring_rows();
            rows.iter().map(|r| r.connection).collect()
        } else {
            Vec::new()
        };
        let Some(s) = self.session() else { return };
        let mut t = Targets::of(&s.doc, space, w, self.routing_tolerance());
        for (id, a, b) in fr::unrouted(&s.doc, space, &listed, &self.completion()) {
            t.grips.push(Grip::at(id, (a + b) * 0.5));
            t.lines.push((id, vec![a, b]));
        }
        t.of = Some((revision, w, space));
        self.tools3d.wiring.targets = t;
    }

    /// The step the running command `r` is at.
    pub(crate) fn wiring_step(&self, w: Wiring, r: &Running) -> Option<(Want, &'static str)> {
        let n = r.picks.len();
        let t = &self.tools3d.wiring;
        let n = match w {
            Wiring::Curve => n.min(1),
            Wiring::ChangeRoute if t.several => usize::from(t.sources > 0),
            _ => n,
        };
        w.steps().get(n).copied()
    }

    /// Whether the next pick of `r` is a place along an arrow.
    fn on_arrow(&self, w: Wiring, r: &Running) -> bool {
        self.wiring_step(w, r).map(|(want, _)| want) == Some(ALONG.0)
    }

    /// Whether the picks of `r` are all it needs.
    pub(crate) fn wiring_complete(&self, w: Wiring, r: &Running) -> bool {
        let open = w == Wiring::Curve || (w == Wiring::ChangeRoute && self.tools3d.wiring.several);
        !open && r.picks.len() >= w.steps().len()
    }

    /// Starts afresh for command `w`.
    pub(crate) fn wiring_started(&mut self, w: Wiring) {
        let t = &mut self.tools3d.wiring;
        t.sources = 0;
        t.shape.clear();
        t.control = None;
        t.free = Free::All;
        t.points = None;
        match w {
            Wiring::Connection => {
                self.view3d.show_points = true;
                self.view3d.show_directions = true;
            }
            Wiring::EntryPoint => self.view3d.show_paths = true,
            Wiring::ManualNet => self.manual_net_started(),
            _ => {}
        }
    }

    /// The running command was given up.
    pub(crate) fn wiring_cancelled(&mut self) {
        self.view3d.tracking = None;
        self.tools3d.wiring.points = None;
        self.manual_net_cancelled();
    }

    /// The grip that pick `p` took hold of.
    fn grip_of(&self, p: &Pick) -> Option<&Grip> {
        let grips = &self.tools3d.wiring.targets.grips;
        grips
            .iter()
            .find(|g| Some(g.owner) == p.item && Some(g.part) == p.part)
    }

    /// The arrow picked at the grip of `r`: where it starts, its axis and the axis' number.
    fn arrow_of(&self, r: &Running) -> Option<(Vec3, Vec3, usize)> {
        let g = self.grip_of(r.picks.first()?)?;
        let k = match r.picks.get(1) {
            Some(arrow) => arrow.part?,
            None => g.axes.first()?.0,
        };
        let (_, axis) = g.axes.iter().find(|(n, _)| *n == k)?;
        Some((g.at, *axis, k))
    }

    /// What the mouse at `c` picks for `target`, the next step of `r`.
    pub(crate) fn wiring_pick(&self, r: &Running, target: Target, c: &Click) -> Option<Pick> {
        let t = &self.tools3d.wiring.targets;
        let ray = c.ray();
        let reach = self.view3d.reach();
        let on = |(id, at): (ObjectId, Vec3)| Pick {
            item: Some(id),
            ..Pick::at(at)
        };
        let on_line = || on_lines(&t.lines, &ray, reach).map(on);
        match target {
            Target::Grip => grip_under(&t.grips, &ray, reach),
            Target::Line => on_line(),
            Target::Carrier => grip_under(&t.grips, &ray, reach)
                .or_else(on_line)
                .or_else(|| {
                    // A duct wherever it is hit.
                    let carries = |id: ObjectId| t.lines.iter().any(|(x, _)| *x == id);
                    let faces = self.view3d.picker.faces(&ray);
                    let duct = faces.iter().find(|h| carries(h.id))?;
                    Some(on((duct.id, duct.point)))
                })
                .or_else(|| {
                    let mut boxes = t.boxes.iter();
                    boxes.find_map(|(id, c)| Some(on((*id, c.hit(ray.origin, ray.dir)?))))
                }),
            Target::Arrow => {
                let g = self.grip_of(r.picks.first()?)?;
                let length = reach * ARROW_REACH;
                g.axes
                    .iter()
                    // Either way along the axis.
                    .flat_map(|(k, a)| {
                        [length, -length].map(|l| (*k, ray.nearest_on(g.at, g.at + *a * l)))
                    })
                    // Not where all of them start.
                    .filter(|(_, at)| (*at - g.at).length() > reach)
                    .map(|(k, at)| (ray.beside(at), k, at))
                    .filter(|((_, beside), ..)| *beside <= reach)
                    .min_by(|(a, ..), (b, ..)| nearer(*a, *b))
                    .map(|(_, k, at)| Pick {
                        item: Some(g.owner),
                        part: Some(k),
                        ..Pick::at(at)
                    })
            }
            Target::Along => {
                let (from, axis, k) = self.arrow_of(r)?;
                let snapped = self
                    .pick_3d(Want::Point, c, &Limits::default())
                    .filter(|p| p.snap.is_some());
                let at = match (&snapped, self.grid_3d()) {
                    // The projection of the snap point.
                    (Some(p), _) => along(from, axis, p.at),
                    (None, grid) => {
                        let at = ray.nearest_on(from - axis * FAR, from + axis * FAR);
                        let by = (at - from).dot(axis);
                        from + axis * grid.map_or(by, |step| (by / step).round() * step)
                    }
                };
                Some(Pick {
                    item: r.picks.first()?.item,
                    part: Some(k),
                    snap: snapped.and_then(|p| p.snap),
                    ..Pick::at(at)
                })
            }
        }
    }

    /// `p`, picked for the next step of `r`, as the command's modes have it.
    pub(crate) fn wiring_adjust(&self, w: Wiring, r: &Running, mut p: Pick, c: &Click) -> Pick {
        let from = r.picks.last().map(|q| q.at);
        match (w, from) {
            (Wiring::Curve, Some(from)) => match self.tools3d.wiring.free {
                Free::All => {}
                Free::Axis(k) if p.snap.is_some() => p.at = along(from, AXES[k], p.at),
                Free::Axis(k) => {
                    let far = AXES[k] * FAR;
                    p.at = c.ray().nearest_on(from - far, from + far);
                }
                Free::Plane(k) => {
                    let n = AXES[k];
                    let seen = c.ray().on_plane(from, n).filter(|_| p.snap.is_none());
                    p.at = seen.unwrap_or(p.at - n * (p.at - from).dot(n));
                }
            },
            // RTE-015: Shift turns the end round.
            (Wiring::AlignCurve, _) if c.shift => p.edge = p.edge.map(|(a, b)| (b, a)),
            _ => {}
        }
        p
    }

    /// Whether the running command uses `key` for something of its own.
    pub(crate) fn wiring_uses(&self, key: egui::Key) -> bool {
        use egui::Key;
        let Some((w, r)) = self.running_wiring() else {
            return false;
        };
        match key {
            Key::Space | Key::Enter => true,
            Key::N => w == Wiring::ManualNet,
            Key::O => w == Wiring::Curve,
            Key::G | Key::B => {
                matches!(w, Wiring::Curve | Wiring::ControlPoint | Wiring::CurveRun)
            }
            Key::X | Key::Y | Key::Z => self.on_arrow(w, r),
            _ => false,
        }
    }

    fn running_wiring(&self) -> Option<(Wiring, &Running)> {
        let r = self.tools3d.running.as_ref()?;
        match r.command {
            Command::Wiring(w) => Some((w, r)),
            _ => None,
        }
    }

    /// Takes the keys pressed over the view while nothing is typed.
    pub(crate) fn wiring_keys(&mut self, ui: &egui::Ui) {
        use egui::{Key, Modifiers};
        const KEYS: [Key; 9] = [
            Key::N,
            Key::Space,
            Key::Enter,
            Key::O,
            Key::G,
            Key::B,
            Key::X,
            Key::Y,
            Key::Z,
        ];
        for key in KEYS {
            if !self.wiring_uses(key) {
                continue;
            }
            let pressed = |m: Modifiers| ui.input_mut(|i| i.consume_key(m, key));
            // Shift first: a key without modifiers asked for is found with Shift held too.
            let shift = pressed(Modifiers::SHIFT);
            if !shift && !pressed(Modifiers::NONE) {
                continue;
            }
            let done = match key {
                Key::Space | Key::Enter => self.wiring_confirm(),
                Key::N => {
                    self.manual_net_new_chain();
                    Ok(())
                }
                Key::O => {
                    let t = &mut self.tools3d.wiring;
                    t.free = t.free.next();
                    Ok(())
                }
                Key::G => self.change_control(|p, k| p[k].gradient = ra::next_gradient(p, k)),
                Key::B => {
                    let by = if shift { -BENDING_STEP } else { BENDING_STEP };
                    self.change_control(|p, k| p[k].bending = (p[k].bending + by).max(0.0))
                }
                key => {
                    let axis = [Key::X, Key::Y, Key::Z].iter().position(|k| *k == key);
                    self.turn_to_axis(axis.unwrap_or(0));
                    Ok(())
                }
            };
            if let Err(e) = done {
                self.status = self.i18n.tr(&e).to_string();
            }
        }
    }

    /// The grip picked moves along axis `k` instead, if it can.
    fn turn_to_axis(&mut self, k: usize) {
        let grip = self
            .running_wiring()
            .and_then(|(_, r)| self.grip_of(r.picks.first()?));
        if !grip.is_some_and(|g| g.axes.iter().any(|(n, _)| *n == k)) {
            return;
        }
        let running = self.tools3d.running.as_mut();
        if let Some(p) = running.and_then(|r| r.picks.get_mut(1)) {
            p.part = Some(k);
        }
    }

    /// The control points of the curve being drawn, picked at `picks`.
    fn drawn_curve(&self, picks: &[Pick]) -> Vec<CurvePoint> {
        let shape = &self.tools3d.wiring.shape;
        let point = |(k, p): (usize, &Pick)| match shape.get(k) {
            Some((gradient, bending)) => CurvePoint {
                at: p.at,
                gradient: *gradient,
                bending: *bending,
            },
            None => CurvePoint::at(p.at),
        };
        picks.iter().enumerate().map(point).collect()
    }

    /// Changes the control point placed last with `f` (RTE-014, RTE-015).
    fn change_control(
        &mut self,
        f: impl FnOnce(&mut Vec<CurvePoint>, usize),
    ) -> Result<(), String> {
        if let Some((Wiring::Curve, r)) = self.running_wiring() {
            let mut points = self.drawn_curve(&r.picks);
            let k = points.len().checked_sub(1).ok_or("Pick a point first")?;
            f(&mut points, k);
            let shape = points.iter().map(|p| (p.gradient, p.bending)).collect();
            self.tools3d.wiring.shape = shape;
            return Ok(());
        }
        let control = self.tools3d.wiring.control;
        let (id, k) = control.ok_or("Place or move a control point first")?;
        self.edit_curve(id, |p| {
            let mut p = p.to_vec();
            if k < p.len() {
                f(&mut p, k);
            }
            Ok(p)
        })
    }

    /// The space bar: what was picked so far is all.
    pub(crate) fn wiring_confirm(&mut self) -> Result<(), String> {
        let Some((w, r)) = self.running_wiring() else {
            return Ok(());
        };
        let r = r.clone();
        match w {
            Wiring::Curve => {
                let space = self.mouse_space().ok_or("Open a layout space")?;
                let points = self.drawn_curve(&r.picks);
                self.insert_aid("Curve", ra::curve(space, &points)?)?;
                self.tools3d.wiring.shape.clear();
                if let Some(r) = &mut self.tools3d.running {
                    r.picks.clear();
                }
            }
            Wiring::ChangeRoute if self.tools3d.wiring.several => {
                let n = self.tools3d.wiring.sources;
                if r.picks.len() == n {
                    let missing = self.wiring_step(w, &r).map_or("", |(_, prompt)| prompt);
                    return Err(missing.into());
                }
                if n == 0 {
                    self.tools3d.wiring.sources = r.picks.len();
                } else {
                    self.finish_wiring(w, &r)?;
                    self.cancel_tool3d();
                }
            }
            _ => self.cancel_tool3d(),
        }
        Ok(())
    }

    /// Distance `text` typed for the next step of `r` along its arrow; false when the step is
    /// not one along an arrow.
    pub(crate) fn wiring_type(&mut self, r: &Running, text: &str) -> Result<bool, String> {
        let Command::Wiring(w) = r.command else {
            return Ok(false);
        };
        if !self.on_arrow(w, r) {
            return Ok(false);
        }
        let by = text.trim().replace(',', ".").parse::<f64>();
        let by = by.map_err(|_| "Enter a distance")?;
        let (from, axis, k) = self.arrow_of(r).ok_or("Pick an arrow")?;
        self.tool3d_pick(Pick {
            item: r.picks[0].item,
            part: Some(k),
            ..Pick::at(from + axis * by)
        });
        Ok(true)
    }

    /// Carries out command `w` with the picks of `r`.
    pub(crate) fn finish_wiring(&mut self, w: Wiring, r: &Running) -> Result<(), String> {
        let space = self.view3d.layout_space.ok_or("Open a layout space")?;
        let first = r.picks[0];
        let last = r.picks[r.picks.len() - 1];
        let item = |p: &Pick| p.item.ok_or("Pick a routing path");
        let limits = self.tools3d.wiring.limits;
        match w {
            Wiring::ChangeRoute => {
                let n = self.tools3d.wiring.sources.max(1);
                let ids = |p: &[Pick]| p.iter().filter_map(|p| p.item).collect::<Vec<_>>();
                self.choose_wires_to_move(ids(&r.picks[..n]), ids(&r.picks[n..]))?;
            }
            Wiring::EntryPoint => self.choose_wires_to_enter(&r.items, item(&first)?)?,
            Wiring::Connection => self.insert_routing_connection(&first, &last)?,
            Wiring::Track => self.view3d.tracking = Some(item(&first)?),
            // Ended with the space bar, and with the last point joined.
            Wiring::Curve | Wiring::ManualNet => {}
            Wiring::Range => {
                let c = self.box_between(w, &first, &last).ok_or("Pick a corner")?;
                self.insert_aid("Routing range", ra::range(space, &c)?)?;
            }
            Wiring::Cutout => {
                let c = self.box_between(w, &first, &last).ok_or("Pick a corner")?;
                let extra = self.tools3d.wiring.extra;
                let extra = (extra >= 0.0).then_some(extra);
                self.insert_aid("Wiring cut-out", ra::cutout(space, &c, extra)?)?;
            }
            Wiring::Clamp if self.tools3d.wiring.body.is_some() => {
                let (surface, at) = last.surface.ok_or("Pick a mounting surface")?;
                self.place_clamp(surface, at)?;
            }
            Wiring::Clamp => {
                let c = self.clamp_at(&last).ok_or("Pick a mounting surface")?;
                self.insert_accessory("Clamp", ra::clamp(space, &c)?)?;
            }
            Wiring::Tie => {
                let o = ra::binding(space, "tie", &[item(&first)?], &[first.at], limits)?;
                self.insert_accessory("Tie", o)?;
            }
            Wiring::Protection => {
                let doc = &self.session().ok_or("no project is open")?.doc;
                let lines = ra::host_lines(doc, space);
                let touching = self.routing_tolerance();
                let hosts = ra::contiguous(&lines, item(&first)?, item(&last)?, touching)?;
                let at = [first.at, last.at];
                let o = ra::binding(space, "protection", &hosts, &at, limits)?;
                self.insert_accessory("Protection", o)?;
            }
            Wiring::ControlPoint => {
                let id = item(&first)?;
                let mut placed = 0;
                self.edit_curve(id, |points| {
                    let out = ra::add_point(points, first.at);
                    placed = points.iter().zip(&out).take_while(|(a, b)| a == b).count();
                    Ok(out)
                })?;
                self.tools3d.wiring.control = Some((id, placed));
            }
            Wiring::CurveRun => {
                let (id, k) = (item(&first)?, first.part.ok_or("Pick a control point")?);
                self.edit_curve(id, |points| {
                    let mut out = points.to_vec();
                    out.get_mut(k).ok_or("Pick a control point")?.at = last.at;
                    Ok(out)
                })?;
                self.tools3d.wiring.control = Some((id, k));
            }
            Wiring::AlignCurve => {
                let (a, b) = last.edge.ok_or("Pick an edge")?;
                let at_end = first.part.is_some_and(|k| k > 0);
                self.edit_curve(item(&first)?, |points| {
                    Ok(ra::align_end(points, at_end, b - a, false))
                })?;
            }
            Wiring::AidSize => {
                let c = self.resized(r, &last).ok_or("Pick a corner")??;
                self.commit_routing("Change length", c.set(item(&first)?))?;
            }
            Wiring::MoveBend | Wiring::NewBend => {
                let k = first.part.ok_or("Pick a pipe segment")?;
                let by = last.at - first.at;
                self.edit_run(item(&first)?, |run| bent(run, w, k, by))?;
            }
            Wiring::DeleteBend => {
                let e = first.part.ok_or("Pick an elbow")?;
                self.edit_run(item(&first)?, |run| run.delete_bend(e))?;
            }
            Wiring::BendRadius => {
                let e = first.part.ok_or("Pick an elbow")?;
                // To the micrometre: a typed 15 is not below a least radius of 15.
                let radius = ((last.at - first.at).length() * 1e3).round() / 1e3;
                self.edit_run(item(&first)?, |run| {
                    let mut out = run.clone();
                    *out.radii.get_mut(e).ok_or("No such elbow")? = radius;
                    Ok(out)
                })?;
            }
            Wiring::BendAngle => {
                let e = first.part.ok_or("Pick an elbow")?;
                let angle = self.tools3d.wiring.angle;
                self.edit_run(item(&first)?, |run| run.set_angle(e, angle))?;
            }
        }
        Ok(())
    }

    /// The frame of the mounting surface `p` lies on.
    fn surface_frame(&self, p: &Pick) -> Option<Rigid> {
        let doc = &self.session()?.doc;
        Some(seized_core::logic3d::world(doc, doc.get(p.surface?.0)?))
    }

    /// The cuboid over the rectangle between two picks: a range in front of the surface, a
    /// cut-out in what the surface is on.
    fn box_between(&self, w: Wiring, a: &Pick, b: &Pick) -> Option<Cuboid> {
        let frame = self.surface_frame(a)?;
        let ((_, a), (_, b)) = (a.surface?, b.surface?);
        let (range, cutout) = self.tools3d.wiring.depths;
        let (z, depth) = if w == Wiring::Range {
            (0.0, range)
        } else {
            (-cutout, cutout)
        };
        Some(Cuboid {
            frame: Rigid {
                translation: frame.apply(v3(a.0.min(b.0), a.1.min(b.1), z)),
                rotation: frame.rotation,
            },
            size: v3((a.0 - b.0).abs(), (a.1 - b.1).abs(), depth),
        })
    }

    /// A new clamp with its middle at `p` of a mounting surface.
    fn clamp_at(&self, p: &Pick) -> Option<Cuboid> {
        let frame = self.surface_frame(p)?;
        let (_, (x, y)) = p.surface?;
        let (w, h, d) = self.tools3d.wiring.clamp;
        Some(Cuboid {
            frame: Rigid {
                translation: frame.apply(v3(x - w / 2.0, y - h / 2.0, 0.0)),
                rotation: frame.rotation,
            },
            size: v3(w, h, d),
        })
    }

    /// The range or cut-out whose corner `r` holds, with the corner moved to `to`.
    fn resized(&self, r: &Running, to: &Pick) -> Option<Result<Cuboid, String>> {
        let p = r.picks.first()?;
        let c = Cuboid::of(self.session()?.doc.get(p.item?)?)?;
        let (from, axis, k) = self.arrow_of(r)?;
        let corner = *CORNERS.get(p.part?)?;
        Some(c.resized(corner, k, (to.at - from).dot(axis)))
    }

    /// Stores routing accessory `o`, with a device for the part chosen (RTE-007).
    fn insert_accessory(&mut self, label: &str, o: Object) -> Result<(), String> {
        let mut changes = Vec::new();
        if let Some(part) = &self.tools3d.wiring.part {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let kind = o.text(ra::ACCESSORY_KIND_KEY);
            changes = self.accessory_device(doc, o.id, kind, part)?.1;
        }
        changes.insert(0, Change::Insert(o));
        self.commit_routing(label, changes)
    }

    /// A device for part `part` of a routing accessory of kind `kind`, below `parent`, and the
    /// changes that make it and bring the part into the project.
    fn accessory_device(
        &self,
        doc: &Document,
        parent: ObjectId,
        kind: &str,
        part: &(String, String),
    ) -> Result<(ObjectId, Vec<Change>), String> {
        let (id, mut out) = ra::device_of(doc, parent, kind, part, &self.completion())?;
        if let Some(central) = self.parts.as_ref().map(|p| &p.session.doc) {
            let part = std::slice::from_ref(part);
            out.extend(seized_core::part_reference::store_parts(
                doc, central, part,
            )?);
        }
        Ok((id, out))
    }

    /// A clamp drawn by the 3D macro of its part, its middle at `at` of `surface` (RTE-007):
    /// an item with a device; wires take the routing path in the macro.
    fn place_clamp(&mut self, surface: ObjectId, at: (f64, f64)) -> Result<(), String> {
        use seized_core::{arrange3d as ar, devices3d as d3};
        let t = &self.tools3d.wiring;
        let (Some(part), Some(body)) = (t.part.clone(), t.body.clone()) else {
            return Err("Choose a part with a 3D macro".into());
        };
        self.store_body(&body)?;
        let root = self.project.as_ref().ok_or("no project is open")?.root;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (function, mut changes) = self.accessory_device(doc, root, "clamp", &part)?;
        let held = ar::Arrangement {
            handle: ar::Handle { column: 1, row: 1 },
            ..Default::default()
        };
        self.place_built("Clamp", |doc, store| {
            let mut with_device = doc.clone();
            seized_core::compress::apply_all(&mut with_device, &changes);
            let on = doc.get(surface).ok_or("Pick a mounting surface")?;
            let clamp = d3::ToPlace {
                function,
                size: body.size,
                body: Some(body.body.clone()),
                pattern: None,
            };
            let frames = ar::row(&[clamp.footprint(&with_device)], at, &held);
            let (_, placed) = d3::place_devices_at(&with_device, on, &[clamp], &frames, store)?;
            changes.extend(placed);
            Ok(((), changes))
        })
    }

    /// The Connections dialog of Change route (RTE-024): the connections through `from`, those
    /// selected or marked ticked. An unrouted one picked itself is moved.
    fn choose_wires_to_move(
        &mut self,
        from: Vec<ObjectId>,
        to: Vec<ObjectId>,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let is_wire = |id: &ObjectId| {
            let o = doc.get(*id);
            o.is_some_and(|o| o.class == seized_core::connection::CLASS)
        };
        if to.iter().any(is_wire) {
            return Err("Pick a routing path as the target".into());
        }
        let (own, from): (Vec<ObjectId>, Vec<ObjectId>) = from.into_iter().partition(is_wire);
        let marked = self.marked_wires();
        let through = route3d::connections_through(doc, &from).into_iter();
        let rows: Vec<(ObjectId, bool)> = own
            .iter()
            .map(|id| (*id, true))
            .chain(through.map(|id| (id, marked.contains(&id))))
            .collect();
        if rows.is_empty() {
            return Err("No connection runs through the source routing path".into());
        }
        self.tools3d.wiring.wires = Some(WireChoice {
            purpose: Purpose::ChangeRoute(from, to),
            rows,
        });
        Ok(())
    }

    /// The Connections dialog of the entry point (RTE-023): the connections at the devices of
    /// items `items`, the selected ones ticked, or all when none of them is.
    fn choose_wires_to_enter(&mut self, items: &[ObjectId], entry: ObjectId) -> Result<(), String> {
        use seized_core::connection::End;
        use seized_core::function::Function;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let c = self.completion();
        let devices: std::collections::HashSet<String> = items
            .iter()
            .filter_map(|id| Some(Function(doc.get(*id)?).device_key(&c)))
            .filter(|k| !k.is_empty())
            .collect();
        let at = |e: Option<End>| {
            let f = e.and_then(|e| doc.get(e.function));
            f.is_some_and(|f| devices.contains(&Function(f).device_key(&c)))
        };
        let ends: Vec<(ObjectId, [bool; 2])> = seized_core::connection::connections(doc)
            .filter(route3d::routable)
            .map(|k| (k.0.id, [at(k.source()), at(k.target())]))
            .filter(|(_, e)| e[0] || e[1])
            .collect();
        if ends.is_empty() {
            return Err("The selected items have no connections".into());
        }
        let marked = self.marked_wires();
        let any = ends.iter().any(|(id, _)| marked.contains(id));
        let ticked = |(id, _): &(ObjectId, _)| (*id, !any || marked.contains(id));
        self.tools3d.wiring.wires = Some(WireChoice {
            rows: ends.iter().map(ticked).collect(),
            purpose: Purpose::Entry(entry, ends),
        });
        Ok(())
    }

    /// The connections selected in a list or marked in the view.
    pub(crate) fn marked_wires(&self) -> Vec<ObjectId> {
        let lists = [
            &self.wiring_ui.marked,
            &self.wiring_ui.selected,
            &self.connection_nav.selected,
        ];
        lists.into_iter().flatten().copied().collect()
    }

    /// OK of the Connections dialog: the ticked connections are routed the new way.
    pub fn apply_wire_choice(&mut self) -> Result<(), String> {
        let choice = self.tools3d.wiring.wires.clone();
        let d = choice.ok_or("The dialog is not open")?;
        let ids: Vec<ObjectId> = d.rows.iter().filter(|r| r.1).map(|r| r.0).collect();
        if ids.is_empty() {
            return Err("Tick at least one connection".into());
        }
        let p = self.project.as_ref().ok_or("no project is open")?;
        let (label, changes) = match &d.purpose {
            Purpose::ChangeRoute(from, to) => {
                let moved = route3d::move_route(&p.session.doc, p.root, &ids, from, to);
                ("Change route", moved)
            }
            Purpose::Entry(entry, ends) => {
                let chosen = ends.iter().filter(|(id, _)| ids.contains(id));
                let entries = chosen.flat_map(|(id, at)| {
                    let ends = [(false, at[0]), (true, at[1])];
                    let here = ends.into_iter().filter(|(_, here)| *here);
                    here.map(|(target, _)| rc::set_entry(*id, target, Some(*entry)))
                });
                ("Entry point into routing path network", entries.collect())
            }
        };
        self.commit_routing(label, changes)?;
        self.route_3d(Some(&ids))?;
        self.tools3d.wiring.wires = None;
        Ok(())
    }

    /// Routing connection (RTE-022): from point to point, routed at once.
    fn insert_routing_connection(&mut self, a: &Pick, b: &Pick) -> Result<(), String> {
        let c = self.completion();
        let s = self.session().ok_or("no project is open")?;
        let mut changes = Vec::new();
        let mut end = |p: &Pick| -> Result<_, String> {
            const NONE: &str = "Pick a connection point";
            let item = p.item.and_then(|id| s.doc.get(id)).ok_or(NONE)?;
            let points = r3::points(&s.doc, item, &c);
            let point = points.iter().find(|x| Some(x.id) == p.point).ok_or(NONE)?;
            let (end, named) = rc::end_at(&s.doc, item, point, &c)?;
            changes.extend(named);
            Ok(end)
        };
        let (a, b) = (end(a)?, end(b)?);
        if a == b {
            return Err("Pick two different connection points".into());
        }
        let o = rc::insert_connection(&s.doc, a, b, &s.connections)?;
        let id = o.id;
        changes.push(Change::Insert(o));
        self.commit_routing("Routing connection", changes)?;
        if self.tools3d.wiring.freely {
            self.free_route_connections_3d(&[id])?;
        } else {
            self.route_3d(Some(&[id]))?;
        }
        Ok(())
    }

    /// An item picked instead of one of its connection points: they are listed to choose from
    /// (RTE-022). Whether that is so for `p`, picked at `at` on the screen.
    pub(crate) fn list_points(&mut self, p: &Pick, at: egui::Pos2) -> bool {
        let w = self.running_wiring().map(|(w, _)| w);
        if w == Some(Wiring::ManualNet) {
            if let Err(e) = self.manual_net_click(p, at) {
                self.status = self.i18n.tr(&e).to_string();
            }
            return true;
        }
        if w != Some(Wiring::Connection) || p.point.is_some() {
            return false;
        }
        let c = self.completion();
        let points = self
            .session()
            .zip(p.item)
            .and_then(|(s, id)| Some(r3::points(&s.doc, s.doc.get(id)?, &c)))
            .unwrap_or_default();
        if points.is_empty() {
            let none = self.i18n.tr("The item has no connection points");
            self.status = none.to_string();
        } else {
            let pick = *p;
            self.tools3d.wiring.points = Some(PointList { pick, points, at });
        }
        true
    }

    /// The wire or routing aid under the mouse, which a click selects before the item behind.
    pub(crate) fn routing_under(&self, ray: &Ray) -> Option<Hit> {
        let shown = &self.tools3d.wiring.shown;
        let reach = self.view3d.reach();
        let item = self.view3d.picker.face(ray).map(|h| ray.beside(h.point).0);
        // Not what an item hides.
        let seen = |at: Vec3| item.is_none_or(|front| ray.beside(at).0 <= front + reach);
        on_lines(&shown.wires, ray, reach)
            .filter(|(_, at)| seen(*at))
            .map(|(id, _)| Hit::Wire(id))
            .or_else(|| {
                on_lines(&shown.aids.lines, ray, reach)
                    .filter(|(_, at)| seen(*at))
                    .map(|(id, _)| Hit::Aid(id))
            })
            .or_else(|| {
                let mut boxes = shown.aids.boxes.iter();
                boxes.find_map(|(id, c)| {
                    let at = c.hit(ray.origin, ray.dir)?;
                    seen(at).then_some(Hit::Aid(*id))
                })
            })
    }

    /// The selected routing aids.
    pub(crate) fn selected_routing_aids_3d(&self) -> Vec<ObjectId> {
        let is_aid = |id: &ObjectId| {
            let o = self.session().and_then(|s| s.doc.get(*id));
            o.is_some_and(ra::is_aid)
        };
        self.selection3d.iter().copied().filter(is_aid).collect()
    }

    /// The selected aids, and what the running command `r` shows with the mouse at `p`.
    pub(crate) fn wiring_marks(&self, r: Option<&Running>, p: Option<&Pick>) -> Vec<Mark3d> {
        let mut out = Vec::new();
        let shown = &self.tools3d.wiring.shown.aids;
        for (id, l) in &shown.lines {
            if self.selection3d.contains(id) {
                out.push(line(l.clone(), SNAP_COLOR, 4.0));
            }
        }
        for (id, c) in &shown.boxes {
            if self.selection3d.contains(id) {
                out.extend(box_marks(&c.frame, Vec3::default(), c.size, SNAP_COLOR));
            }
        }
        let Some((r, w)) = r.and_then(|r| match r.command {
            Command::Wiring(w) => Some((r, w)),
            _ => None,
        }) else {
            return out;
        };
        let t = &self.tools3d.wiring;
        let step = self.wiring_step(w, r).map(|(want, _)| want);
        if matches!(step, Some(CARRIER | GRIP)) {
            out.extend(t.targets.grips.iter().map(|g| Mark3d::Point {
                at: g.at,
                color: LINE_COLOR,
                filled: false,
            }));
        }
        if matches!(step, Some(CARRIER | HOST)) {
            let lines = t.targets.lines.iter();
            out.extend(lines.map(|(_, l)| line(l.clone(), LINE_COLOR, 1.5)));
        }
        if let Some(g) = r.picks.first().and_then(|p| self.grip_of(p)) {
            // The arrows; the one picked, or under the mouse, green.
            let chosen = r.picks.get(1).or(p).and_then(|p| p.part);
            let length = self.view3d.reach() * ARROW_REACH;
            for (k, a) in g.axes.iter().filter(|_| r.picks.len() < 3) {
                let on = chosen == Some(*k);
                let (color, width) = if on {
                    (PREVIEW_COLOR, 5.0)
                } else {
                    (LINE_COLOR, 2.5)
                };
                let start = if *k == INWARD {
                    g.at
                } else {
                    g.at - *a * length
                };
                out.push(line(vec![start, g.at + *a * length], color, width));
                out.push(Mark3d::Text {
                    at: g.at + *a * length,
                    text: ["X", "Y", "Z", "R"][(*k).min(INWARD)].into(),
                });
            }
        }
        if w == Wiring::ManualNet {
            out.extend(self.net_marks(p));
        }
        if let Some(p) = p {
            out.extend(self.wiring_preview(w, r, p));
        }
        out
    }

    /// How far cuboid `c` is from the items beside it (RTE-017).
    fn gap_marks(&self, c: &Cuboid) -> Vec<Mark3d> {
        let corners = self.view3d.picker.bodies.iter().filter_map(|b| {
            let (lo, hi) = b.bounds()?;
            Some(std::array::from_fn(|k| {
                let of = |bit: usize, lo: f64, hi: f64| if k & bit == 0 { lo } else { hi };
                b.at.apply(v3(of(1, lo.x, hi.x), of(2, lo.y, hi.y), of(4, lo.z, hi.z)))
            }))
        });
        let corners: Vec<[Vec3; 8]> = corners.collect();
        ra::gaps(c, &corners)
            .into_iter()
            .flat_map(|g| {
                [
                    line(vec![g.from, g.to], LINE_COLOR, 1.5),
                    Mark3d::Text {
                        at: (g.from + g.to) * 0.5,
                        text: format!("{:.1} mm", g.length()),
                    },
                ]
            })
            .collect()
    }

    /// What command `w` would make with the mouse at `p`.
    fn wiring_preview(&self, w: Wiring, r: &Running, p: &Pick) -> Vec<Mark3d> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        let cuboid = |c: &Cuboid| {
            let mut out = box_marks(&c.frame, Vec3::default(), c.size, PREVIEW_COLOR);
            out.push(Mark3d::Text {
                at: p.at,
                text: format!("{:.1} × {:.1} × {:.1} mm", c.size.x, c.size.y, c.size.z),
            });
            out
        };
        let first = r.picks.first();
        let owner = first.and_then(|q| doc.get(q.item?));
        let along_arrow = self.on_arrow(w, r);
        let moved = |by: f64| Mark3d::Text {
            at: p.at,
            text: format!("{by:.1} mm"),
        };
        match (w, first) {
            (Wiring::ChangeRoute, Some(q)) => vec![line(vec![q.at, p.at], HOVER_COLOR, 2.0)],
            (Wiring::Connection, Some(q)) => vec![line(vec![q.at, p.at], LINE_COLOR, 2.0)],
            (Wiring::Curve, Some(q)) => {
                let mut picks = r.picks.clone();
                picks.push(*p);
                let points = self.drawn_curve(&picks);
                let mut out = vec![line(ra::polyline(&points), PREVIEW_COLOR, 3.0)];
                // RTE-014: the box around the curve, seen where it lies in space.
                let (lo, hi) = picks.iter().fold((q.at, q.at), |(lo, hi), p| {
                    let (a, b) = (p.at, p.at);
                    (
                        v3(lo.x.min(a.x), lo.y.min(a.y), lo.z.min(a.z)),
                        v3(hi.x.max(b.x), hi.y.max(b.y), hi.z.max(b.z)),
                    )
                });
                out.extend(box_marks(&Rigid::IDENTITY, lo, hi, LINE_COLOR));
                out
            }
            (Wiring::Range | Wiring::Cutout, Some(q)) => self
                .box_between(w, q, p)
                .as_ref()
                .map_or(Vec::new(), cuboid),
            (Wiring::Clamp, _) => self.clamp_at(p).as_ref().map_or(Vec::new(), cuboid),
            (Wiring::AidSize, _) if along_arrow => match self.resized(r, p) {
                Some(Ok(c)) => {
                    let mut out = cuboid(&c);
                    out.extend(self.gap_marks(&c));
                    out
                }
                _ => Vec::new(),
            },
            (Wiring::CurveRun, Some(q)) if along_arrow => {
                let mut points = owner.map(ra::curve_points).unwrap_or_default();
                if let Some(c) = q.part.and_then(|k| points.get_mut(k)) {
                    c.at = p.at;
                }
                let run = line(ra::polyline(&points), PREVIEW_COLOR, 3.0);
                vec![run, moved((p.at - q.at).length())]
            }
            (Wiring::MoveBend | Wiring::NewBend, Some(q)) if along_arrow => {
                let run = owner.map(fr::Run::of);
                let k = q.part.unwrap_or(0);
                let by = p.at - q.at;
                let run = run.and_then(|run| bent(&run, w, k, by).ok());
                let mut out = vec![moved(by.length())];
                out.extend(run.map(|run| line(run.points, PREVIEW_COLOR, 3.0)));
                out
            }
            (Wiring::BendRadius, Some(q)) => {
                let radius = (p.at - q.at).length();
                let arc = owner
                    .map(fr::Run::of)
                    .zip(q.part)
                    .and_then(|(run, e)| run.arc(e, radius));
                let mut out = vec![moved(radius)];
                out.extend(arc.map(|l| line(l, PREVIEW_COLOR, 3.0)));
                out
            }
            (Wiring::BendAngle, None) => {
                let grip = self.grip_of(p);
                let run = grip.and_then(|g| Some((fr::Run::of(doc.get(g.owner)?), g.part)));
                let angle = self.tools3d.wiring.angle;
                run.and_then(|(run, e)| run.set_angle(e, angle).ok())
                    .map(|run| line(run.points, PREVIEW_COLOR, 3.0))
                    .into_iter()
                    .collect()
            }
            (Wiring::Protection, Some(q)) => {
                let lines = &self.tools3d.wiring.targets.lines;
                let hosts = q
                    .item
                    .zip(p.item)
                    .and_then(|(a, b)| ra::contiguous(lines, a, b, self.routing_tolerance()).ok());
                let space = self.view3d.layout_space;
                let around = hosts.zip(space).and_then(|(hosts, space)| {
                    let at = [q.at, p.at];
                    let o = ra::binding(space, "protection", &hosts, &at, (0.0, 0.0)).ok()?;
                    Some(ra::surrounded(&o, lines))
                });
                around
                    .map(|l| line(l, PREVIEW_COLOR, 5.0))
                    .into_iter()
                    .collect()
            }
            _ => Vec::new(),
        }
    }
}

/// What of the wires and aids the mouse is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hit {
    /// A connection, by its route.
    Wire(ObjectId),
    Aid(ObjectId),
}

impl Shown {
    fn of(doc: &Document, space: ObjectId) -> Shown {
        let text = space.to_string();
        let wires = doc
            .of_class(seized_core::routing::CLASS)
            .filter(|r| r.text(route3d::SPACE_KEY) == text && route3d::is_routed(r))
            .filter_map(|r| {
                let k = seized_core::routing::routed_connection(r)?;
                Some((k, route3d::route_points(r)))
            })
            .collect();
        let hosts = ra::host_lines(doc, space);
        let mut aids = Targets::default();
        for o in ra::aids_in(doc, space) {
            if let Some(c) = ra::cuboid_of(doc, o) {
                aids.boxes.push((o.id, c));
            } else if o.class == ra::ACCESSORY_CLASS {
                aids.lines.push((o.id, ra::surrounded(o, &hosts)));
            }
        }
        // After the ties and protections that sit on them.
        aids.lines.extend(hosts);
        Shown {
            of: Some((doc.revision(), space)),
            wires,
            aids,
        }
    }
}

/// The grip under the mouse.
fn grip_under(grips: &[Grip], ray: &Ray, reach: f64) -> Option<Pick> {
    grips
        .iter()
        .map(|g| (ray.beside(g.at), g))
        .filter(|((_, beside), _)| *beside <= reach)
        .min_by(|(a, _), (b, _)| nearer(*a, *b))
        .map(|(_, g)| Pick {
            item: Some(g.owner),
            part: Some(g.part),
            snap: Some(SnapKind::Aid),
            ..Pick::at(g.at)
        })
}

/// The options of command `w`.
pub(crate) fn options_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, w: Wiring) {
    let part = state.tools3d.wiring.part.clone();
    let t = &mut state.tools3d.wiring;
    match w {
        Wiring::ChangeRoute => {
            let several = ui.checkbox(&mut t.several, i.tr("Several paths"));
            if several
                .on_hover_text(i.tr("The space bar ends the source paths, then the target paths"))
                .changed()
                && let Some(r) = &mut state.tools3d.running
            {
                r.picks.clear();
                t.sources = 0;
            }
        }
        Wiring::Connection => {
            ui.radio_value(
                &mut t.freely,
                false,
                i.tr("Route connection in the routing path network"),
            );
            ui.radio_value(&mut t.freely, true, i.tr("Route connection freely"));
        }
        Wiring::Range => number(ui, i, "Depth", &mut t.depths.0, 1.0..=10_000.0, " mm"),
        Wiring::Cutout => {
            number(ui, i, "Depth", &mut t.depths.1, 0.5..=1000.0, " mm");
            number(ui, i, "Extra length", &mut t.extra, -1.0..=1000.0, " mm");
            ui.weak(i.tr("Negative: the project's default"));
        }
        Wiring::Clamp => {
            for (label, v) in [
                ("Width", &mut t.clamp.0),
                ("Height", &mut t.clamp.1),
                ("Depth", &mut t.clamp.2),
            ] {
                ui.add_enabled_ui(t.body.is_none(), |ui| {
                    number(ui, i, label, v, 1.0..=1000.0, " mm");
                });
            }
        }
        Wiring::Tie | Wiring::Protection => {
            let (min, max) = &mut t.limits;
            number(ui, i, "Minimum bundle diameter", min, 0.0..=1000.0, " mm");
            number(ui, i, "Maximum bundle diameter", max, 0.0..=1000.0, " mm");
        }
        Wiring::BendRadius => {
            ui.weak(i.tr("0 gives the elbow the default radius"));
        }
        Wiring::BendAngle => number(ui, i, "Angle", &mut t.angle, 1.0..=179.0, "°"),
        Wiring::Curve => {
            ui.label(format!(
                "{}: {}",
                i.tr("Orthogonal mode"),
                i.tr(t.free.label())
            ));
            ui.weak(i.tr("O: axes and planes, G: gradient, B and Shift+B: bending factor"));
        }
        Wiring::ControlPoint | Wiring::CurveRun => {
            ui.weak(i.tr("G: gradient, B and Shift+B: bending factor of the point placed last"));
        }
        _ => {}
    }
    if w.places_accessory() {
        let label = i.tr("Part");
        let named = part.as_ref().map_or(String::new(), |(n, _)| n.clone());
        ui.label(format!("{label}: {named}"));
        if ui.button(i.tr("Part selection…")).clicked() {
            state.open_accessory_chooser();
        }
        if part.is_some() && ui.button(i.tr("Without a part")).clicked() {
            state.tools3d.wiring.part = None;
            state.tools3d.wiring.body = None;
        }
    }
}

fn number(
    ui: &mut egui::Ui,
    i: &I18n,
    label: &str,
    v: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    unit: &str,
) {
    let l = ui.label(i.tr(label));
    ui.add(
        egui::DragValue::new(v)
            .range(range)
            .suffix(unit.to_string()),
    )
    .labelled_by(l.id);
}

/// The dialogs and lists these commands open over the view.
pub(crate) fn windows(state: &mut AppState, ctx: &egui::Context) {
    let i = state.i18n.clone();
    wires_window(state, ctx, &i);
    point_list(state, ctx, &i);
    let mut chooser = state.tools3d.wiring.part_chooser.take();
    let chosen =
        crate::parts_editor::choose_part(state, ctx, &i, "routing_accessory_part", &mut chooser);
    state.tools3d.wiring.part_chooser = chooser;
    if let Some(part) = chosen {
        state.take_accessory_part(part);
    }
}

/// The Connections dialog of Change route and of the entry point (RTE-023, RTE-024).
fn wires_window(state: &mut AppState, ctx: &egui::Context, i: &I18n) {
    let Some(mut d) = state.tools3d.wiring.wires.take() else {
        return;
    };
    let (title, column) = match d.purpose {
        Purpose::ChangeRoute(..) => ("Change route", "Change route"),
        Purpose::Entry(..) => ("Entry point into routing path network", "Selection"),
    };
    let rows: Vec<[String; 5]> = d.rows.iter().map(|(id, _)| state.wire_row(*id)).collect();
    let mut answer = None;
    egui::Window::new(i.tr("Connections"))
        .id(egui::Id::unique("wiring_connections"))
        .collapsible(false)
        .default_width(560.0)
        .show(ctx, |ui| {
            ui.strong(i.tr(title));
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .show(ui, |ui| {
                    egui::Grid::new("wiring_connections_rows")
                        .striped(true)
                        .show(ui, |ui| {
                            for h in [
                                column,
                                "Source",
                                "Target",
                                "Connection designation",
                                "Colour / number",
                                "Cross-section / diameter",
                            ] {
                                ui.strong(i.tr(h));
                            }
                            ui.end_row();
                            for ((_, on), row) in d.rows.iter_mut().zip(&rows) {
                                let tick = ui.checkbox(on, "");
                                tick.accessible_name(format!("{} – {}", row[0], row[1]));
                                for text in row {
                                    ui.label(text);
                                }
                                ui.end_row();
                            }
                        });
                });
            ui.horizontal(|ui| {
                if ui.button(i.tr("Select all")).clicked() {
                    d.rows.iter_mut().for_each(|r| r.1 = true);
                }
                if ui.button(i.tr("Select none")).clicked() {
                    d.rows.iter_mut().for_each(|r| r.1 = false);
                }
            });
            answer = crate::app::ok_cancel(ui, i, "OK");
        });
    if answer == Some(false) {
        return;
    }
    state.tools3d.wiring.wires = Some(d);
    if answer == Some(true)
        && let Err(e) = state.apply_wire_choice()
    {
        state.status = i.tr(&e).to_string();
    }
}

/// The list of an item's connection points, to choose one of (RTE-022).
fn point_list(state: &mut AppState, ctx: &egui::Context, i: &I18n) {
    let Some(list) = state.tools3d.wiring.points.take() else {
        return;
    };
    let mut chosen = None;
    let mut close = false;
    egui::Area::new(egui::Id::unique("view3d_point_list"))
        .fixed_pos(list.at)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.strong(i.tr("Connection points"));
                egui::ScrollArea::vertical()
                    .max_height(260.0)
                    .show(ui, |ui| {
                        for p in &list.points {
                            if ui.button(crate::tools3d_ui::designation_of(p)).clicked() {
                                chosen = Some(p.clone());
                            }
                        }
                    });
                close = ui.button(i.tr("Close")).clicked();
            });
        });
    match chosen {
        Some(p) => state.tool3d_pick(Pick {
            at: p.position,
            normal: p.direction,
            point: Some(p.id),
            ..list.pick
        }),
        None if !close => state.tools3d.wiring.points = Some(list),
        None => {}
    }
}

/// The connection filter of the routing path view (RTE-020): the values whose connections it
/// shows the way of; none ticked: all.
pub(crate) fn path_filter_menu(state: &mut AppState, ui: &mut egui::Ui, i: &I18n) {
    let values = seized_core::routing::offered_filter_values(&state.settings);
    if values.is_empty() {
        return;
    }
    let chosen = &mut state.view3d.path_filter;
    chosen.retain(|v| values.contains(v));
    let label = i.tr("Connection filter");
    let label = match chosen.as_slice() {
        [] => label.to_string(),
        chosen => format!("{label}: {}", chosen.join(", ")),
    };
    ui.menu_button(label, |ui| {
        for v in values {
            let mut on = chosen.contains(&v);
            if ui.checkbox(&mut on, &v).changed() {
                if on {
                    chosen.push(v);
                } else {
                    chosen.retain(|x| *x != v);
                }
            }
        }
    });
}

impl AppState {
    /// Whether what the running command `r` picks ends when the user says so, and something
    /// was picked.
    pub(crate) fn wiring_open_ended(&self, r: &Running) -> bool {
        match r.command {
            Command::Wiring(Wiring::Curve) => r.picks.len() > 1,
            Command::Wiring(Wiring::ChangeRoute) => {
                self.tools3d.wiring.several && !r.picks.is_empty()
            }
            _ => false,
        }
    }

    /// Selects connection `id` by its wire: in the navigators, and marked in the view.
    pub(crate) fn select_wire_3d(&mut self, id: ObjectId, toggle: bool) {
        let marked = &mut self.wiring_ui.marked;
        if !toggle {
            *marked = vec![id];
            self.selection3d.clear();
        } else if marked.contains(&id) {
            marked.retain(|x| *x != id);
        } else {
            marked.push(id);
        }
        self.connection_nav.selected = self.wiring_ui.marked.to_vec();
    }

    /// The part selection for the accessory of command `w`; the parts database could not be
    /// opened when there is none.
    fn open_accessory_chooser(&mut self) {
        match self.parts_database() {
            Ok(_) => {
                let chooser = crate::parts_editor::PartsEditor::chooser();
                self.tools3d.wiring.part_chooser = Some(Box::new(chooser));
            }
            Err(e) => self.status = e,
        }
    }

    /// Takes part `part` for the next accessories, with its size or bundle limits.
    pub(crate) fn take_accessory_part(&mut self, (number, variant): (String, String)) {
        use seized_core::part_data as pd;
        let parts = self.parts.as_ref().map(|p| &p.session.doc);
        let part = parts.and_then(|d| seized_core::parts::find(d, &number, &variant));
        let value = |key: &str| {
            let v = part.and_then(|p| p.get(key)?.as_dec());
            v.filter(|v| *v > 0.0)
        };
        let body = part.and_then(|p| self.part_body(p));
        let t = &mut self.tools3d.wiring;
        t.body = body;
        for (key, v) in [
            (pd::WIDTH_KEY, &mut t.clamp.0),
            (pd::HEIGHT_KEY, &mut t.clamp.1),
            ("part.depth", &mut t.clamp.2),
            (ra::PART_MIN_BUNDLE_KEY, &mut t.limits.0),
            (ra::PART_MAX_BUNDLE_KEY, &mut t.limits.1),
        ] {
            *v = value(key).unwrap_or(*v);
        }
        if let Some(body) = &t.body {
            t.clamp = body.size;
        }
        t.part = Some((number, variant));
    }

    /// Source, target, designation, colour and cross-section of connection `id`.
    fn wire_row(&self, id: ObjectId) -> [String; 5] {
        use seized_core::connection_data as cd;
        let Some(k) = self
            .session()
            .and_then(|s| seized_core::connection::ConnectionRef::of(s.doc.get(id)?))
        else {
            return Default::default();
        };
        let end = |e| crate::definition_point_ui::end_label(self, e);
        [
            end(k.source()),
            end(k.target()),
            k.0.text(cd::DESIGNATION_KEY).to_string(),
            k.0.text(cd::COLOR_KEY).to_string(),
            k.0.text(cd::CROSS_SECTION_KEY).to_string(),
        ]
    }
}

/// Curves (RTE-014).
const CURVE_COLOR: [f32; 4] = [0.1, 0.35, 0.95, 1.0];
const RANGE_COLOR: [f32; 4] = [0.35, 0.55, 0.95, 0.25];
const CUTOUT_COLOR: [f32; 4] = [0.95, 0.75, 0.25, 0.4];
const CLAMP_COLOR: [f32; 4] = [0.45, 0.45, 0.5, 1.0];
const RING_COLOR: [f32; 4] = [0.15, 0.15, 0.18, 1.0];
/// How thick curves and rings are drawn, mm.
const CURVE_THICKNESS: f64 = 2.0;
const RING_THICKNESS: f64 = 1.5;
/// A ring without a bundle is drawn as wide as this, mm.
const LEAST_RING: f64 = 4.0;
/// A ring has this many corners.
const RING_CORNERS: usize = 12;

/// The cuboid `c` in `color`.
fn box_mesh(c: &Cuboid, color: [f32; 4]) -> Mesh {
    let mut m = Mesh::cuboid(Vec3::default(), c.size, color);
    for p in &mut m.positions {
        *p = c.frame.apply(*p);
    }
    m
}

/// A ring of radius `r` about `at`, at right angles to `along`.
fn ring(at: Vec3, along: Vec3, r: f64) -> Vec<Mesh> {
    let z = along.normalized();
    let side = if z.z.abs() < 0.9 { AXES[2] } else { AXES[0] };
    let x = side.cross(z).normalized();
    let y = z.cross(x);
    let corner = |k: usize| {
        let a = std::f64::consts::TAU * k as f64 / RING_CORNERS as f64;
        at + x * (a.cos() * r) + y * (a.sin() * r)
    };
    (0..RING_CORNERS)
        .filter_map(|k| bar(corner(k), corner(k + 1), RING_THICKNESS, RING_COLOR))
        .collect()
}

/// The routing aids of `space` as the view draws them (RTE-007, RTE-014, RTE-016, RTE-017).
/// Freely routed connections are drawn as their wires.
///
/// Only the aids that `shown` accepts.
pub fn aid_meshes(doc: &Document, space: ObjectId, shown: &dyn Fn(&Object) -> bool) -> Vec<Mesh> {
    let mut out = Vec::new();
    for p in r3::manual_paths(doc, space) {
        if doc.get(p.source).is_some_and(shown) {
            out.extend(bar(p.a, p.b, CURVE_THICKNESS, CURVE_COLOR));
        }
    }
    let mut rings: Vec<&Object> = Vec::new();
    for o in ra::aids_in(doc, space).into_iter().filter(|o| shown(o)) {
        let cuboid = ra::cuboid_of(doc, o);
        match (o.class.as_str(), cuboid) {
            (ra::CURVE_CLASS, _) if !fr::is_free(o) => {
                let l = fr::shape_line(o).unwrap_or_default();
                let bars = l.windows(2);
                out.extend(bars.filter_map(|w| bar(w[0], w[1], CURVE_THICKNESS, CURVE_COLOR)));
            }
            (ra::RANGE_CLASS, Some(c)) => out.push(box_mesh(&c, RANGE_COLOR)),
            (ra::CUTOUT_CLASS, Some(c)) => out.push(box_mesh(&c, CUTOUT_COLOR)),
            (ra::ACCESSORY_CLASS, Some(c)) => out.push(box_mesh(&c, CLAMP_COLOR)),
            (ra::ACCESSORY_CLASS, None) => rings.push(o),
            _ => {}
        }
    }
    if rings.is_empty() {
        return out;
    }
    let lines = ra::host_lines(doc, space);
    let bundles = ra::bundles(doc, space);
    for o in rings {
        let l = ra::surrounded(o, &lines);
        let bundle = bundles.iter().find(|b| b.accessory == o.id);
        let r = bundle.map_or(0.0, |b| b.diameter).max(LEAST_RING) / 2.0 + RING_THICKNESS;
        let mut left = MAX_RINGS;
        for w in l.windows(2) {
            let d = w[1] - w[0];
            let n = ((d.length() / RING_DISTANCE).ceil() as usize).clamp(1, left.max(1));
            left = left.saturating_sub(n);
            for k in 0..=n {
                out.extend(ring(w[0] + d * (k as f64 / n as f64), d, r));
            }
        }
    }
    out
}

/// How thick the coloured floor of a duct is drawn, mm.
const FLOOR: f64 = 1.0;

/// The fill capacity (RTE-026): a coloured surface on each duct's floor, a see-through cuboid
/// of a manual path's cross-section around it.
pub fn fill_meshes(doc: &Document, space: ObjectId, fills: &[rc::Fill]) -> Vec<Mesh> {
    use seized_core::mechanics3d as m3;
    let paths = r3::manual_paths(doc, space);
    let mut out = Vec::new();
    for (f, state) in fills.iter().filter_map(|f| Some((f, f.state?))) {
        let mut color = crate::routing_aids_ui::fill_color(state);
        if let Some(p) = paths.iter().find(|p| p.source == f.source) {
            color[3] = 0.35;
            out.extend(bar(p.a, p.b, f.available.max(1.0).sqrt(), color));
        } else if let Some(o) = doc.get(f.source) {
            let (width, _) = m3::profile_of(o);
            let frame = seized_core::placement3d::world(doc, o);
            let size = v3(m3::length_of(o), width, FLOOR);
            out.push(box_mesh(&Cuboid { frame, size }, color));
        }
    }
    out
}

impl AppState {
    /// Starts `command` with what is selected, or has the user frame items first.
    pub(crate) fn start_framed(&mut self, command: Framed) -> Result<(), String> {
        self.mouse_space()
            .ok_or("Open a layout space in the layout space navigator")?;
        let selected = match command {
            Framed::Busbars => !self.selection3d.is_empty(),
            Framed::FreeRouting => !self.chosen_connections().is_empty(),
        };
        if selected {
            return self.run_framed(command);
        }
        self.cancel_tool3d();
        self.selection3d.clear();
        self.tools3d.wiring.framing = Some(command);
        Ok(())
    }

    fn run_framed(&mut self, command: Framed) -> Result<(), String> {
        match command {
            Framed::Busbars => self.list_busbars(),
            Framed::FreeRouting => {
                let ids = self.chosen_connections();
                if ids.is_empty() {
                    return Err("No connection ends at the selected items".into());
                }
                self.free_route_connections_3d(&ids)?;
            }
        }
        Ok(())
    }

    /// Runs the waiting command once something is framed; Escape or another command ends it.
    pub(crate) fn follow_frame(&mut self, ctx: &egui::Context) {
        let Some(command) = self.tools3d.wiring.framing else {
            return;
        };
        let framed = !self.selection3d.is_empty();
        let ended =
            self.tools3d.running.is_some() || ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if !framed && !ended {
            return;
        }
        self.tools3d.wiring.framing = None;
        if framed
            && !ended
            && let Err(e) = self.run_framed(command)
        {
            self.status = self.i18n.tr(&e).to_string();
        }
    }
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::ActionDef;
    const FREE: &str = "routing3d.free_route";
    r.register(
        ActionDef::new(
            FREE,
            "Free routing",
            "Route the selected or framed connections along curves of their own, pipes with elbows",
        )
        .ui_only()
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, _| {
            s.start_framed(Framed::FreeRouting)
                .map_err(crate::actions::fail)
        },
    );
    r.enabled_when(FREE, |s| s.can_edit() && s.mouse_space().is_some());
}
