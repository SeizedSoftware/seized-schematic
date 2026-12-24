//! Aiming in harness 3D documents (HWS-001, HPRJ-062, HPRJ-080, HPRJ-087, ADR-0280): where a
//! command that waits for a point puts it. The design aids (surface, free space, key point)
//! choose what the pointer takes, the axis locks hold it to a line or a plane through the
//! point before, and a workdesk's grid takes what was aimed at nothing else.

use std::sync::Arc;

use eframe::egui;
use seized_core::action::KeyScope;
use seized_core::harness_auxiliary as ax;
use seized_core::harness_doc as hd;
use seized_core::harness_navigator as hn;
use seized_core::harness_part_logic as lg;
use seized_core::harness_paths::{self as hpa, End, PathKind};
use seized_core::harness_pins as pn;
use seized_core::harness_project::Flavour;
use seized_core::harness_workdesk as wd;
use seized_core::object::{Document, ObjectId};
use seized_core::parts;
use seized_geom::design::{self, Constraint};
use seized_geom::harness_path::{self, ControlPoint};
use seized_geom::primitives::{Placement, ray_hit};
use seized_geom::view3d::{Vec3, v3};

use crate::handles3d::{self, AXES, HOVER, PREVIEW, Segment, axis_color};
use crate::harness_place_ui::Source;
use crate::state::AppState;
use crate::viewport3d::{Click, Mark3d};

/// A plane seen this flat (the sine of the angle to it) is no plane to draw on.
const FLAT: f64 = 0.05;

/// What a point is held to, through the point before it (HPRJ-003).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lock {
    /// Along an axis.
    Axis(usize),
    /// In the plane square to an axis.
    Plane(usize),
}

/// The design aids (HWS-001), combinable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Aids {
    pub surface: bool,
    pub free: bool,
    pub key_point: bool,
    pub lock: Option<Lock>,
}

impl Default for Aids {
    fn default() -> Self {
        Aids {
            surface: true,
            free: true,
            key_point: true,
            lock: None,
        }
    }
}

/// What was aimed at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum On {
    Free,
    KeyPoint,
    /// A face of a placed part, with its outward normal.
    Surface {
        on: ObjectId,
        normal: Vec3,
    },
    /// A snap point or the sheet of an auxiliary object: a part put here follows it (HWS-020).
    Auxiliary(ObjectId),
    /// A mounting point of a placed part, by its number.
    Mounting {
        target: ObjectId,
        index: usize,
    },
    /// A pin of a placed part or an auxiliary pin.
    Pin(End),
}

/// Where the pointer aims.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aim {
    pub at: Vec3,
    pub on: On,
}

impl Aim {
    pub fn point(&self) -> [f64; 3] {
        [self.at.x, self.at.y, self.at.z]
    }

    /// Where a part goes that is put here, `offset` above a face (HPRJ-037).
    pub fn placed(&self, offset: f64) -> hn::At {
        match self.on {
            On::Mounting { target, index } => hn::At::MountingPoint { target, index },
            On::Surface { on, normal } => hn::At::Surface {
                on,
                point: self.point(),
                normal: [normal.x, normal.y, normal.z],
                offset,
            },
            On::Auxiliary(on) => hn::At::Surface {
                on,
                point: self.point(),
                normal: [0.0, 0.0, 1.0],
                offset,
            },
            _ => hn::At::Free(self.point()),
        }
    }
}

/// The points of document `document` the pointer snaps to, those that mean most first:
/// where two coincide, the pin is taken, then the mounting point.
pub fn targets(doc: &Document, document: ObjectId) -> Vec<Aim> {
    let vec = |[x, y, z]: [f64; 3]| v3(x, y, z);
    let shown: Vec<_> = doc
        .children(document)
        .filter(|o| !hd::hidden(o) && hd::selectable(o))
        .collect();
    let mut out = Vec::new();
    for o in &shown {
        if o.class == hpa::AUX_PIN_CLASS {
            let end = End::Aux(o.id);
            out.extend(hpa::end_position(doc, end).map(|p| Aim {
                at: vec(p),
                on: On::Pin(end),
            }));
        }
        if o.class != hd::PLACEMENT_CLASS {
            continue;
        }
        let mut seen = Vec::new();
        for p in hn::electrical_pins(doc, o) {
            // HWS-002: the members of a grouped pin are virtual, at their group's place.
            let p = p
                .parent
                .and_then(|g| doc.get(g))
                .filter(|g| g.class == pn::PIN_CLASS)
                .unwrap_or(p);
            if !seen.contains(&p.id) {
                seen.push(p.id);
                out.push(Aim {
                    at: vec(hpa::pin_position(doc, o, p)),
                    on: On::Pin(End::Pin {
                        placement: o.id,
                        pin: p.id,
                    }),
                });
            }
        }
    }
    for o in shown.iter().filter(|o| o.class == hd::PLACEMENT_CLASS) {
        let points = lg::placed_mounting_points(doc, o);
        out.extend(points.into_iter().enumerate().map(|(index, (_, p))| Aim {
            at: vec(p),
            on: On::Mounting {
                target: o.id,
                index,
            },
        }));
    }
    let keys = seized_core::harness_measure::owned_key_points(doc, document);
    out.extend(keys.into_iter().map(|(id, at)| Aim {
        at,
        on: match doc.get(id) {
            Some(o) if o.class == ax::CLASS => On::Auxiliary(id),
            _ => On::KeyPoint,
        },
    }));
    out
}

/// The outline of the part being placed, in its own axes from its main handle.
#[derive(Debug, Clone, Default)]
pub struct Ghost {
    of: Option<(Source, String, String, u64)>,
    edges: Arc<Vec<Segment>>,
}

impl AppState {
    /// Where the pointer aims for the command that waits for a point, `last` being the point
    /// before it.
    pub(crate) fn harness_aim(&mut self, c: &Click, last: Option<Vec3>) -> Option<Aim> {
        let aids = self.harness_mouse.aids;
        self.harness_aim_with(c, last, aids)
    }

    pub(crate) fn harness_aim_with(
        &mut self,
        c: &Click,
        last: Option<Vec3>,
        aids: Aids,
    ) -> Option<Aim> {
        let document = self.open_harness_document_id()?;
        let shapes = self.harness_shapes()?;
        let doc = self.project_doc().ok()?;
        let origin = last.unwrap_or_default();
        let ray = c.ray();
        let free = |at| Aim { at, on: On::Free };
        let held = aids.lock.map(|l| match l {
            Lock::Axis(k) => Constraint::Axis {
                origin,
                dir: AXES[k],
            },
            Lock::Plane(k) => Constraint::Plane {
                origin,
                normal: AXES[k],
            },
        });
        let face = aids
            .surface
            .then(|| self.harness_face(&shapes, doc, c))
            .flatten();
        if aids.key_point {
            let reach = self.view3d.reach();
            // A part goes on mounting points, not on pins.
            let pins = self.harness_placing().is_none() && !self.hub_placing();
            let near = shapes
                .targets(doc, document)
                .iter()
                // The point before is no place for the next one.
                .filter(|t| last.is_none_or(|l| (t.at - l).length() > 1e-6))
                .map(|t| (ray.beside(t.at), t))
                .filter(|((t, d), _)| *t >= 0.0 && *d <= reach)
                // Pins and mounting points are taken through their part, others only seen.
                .filter(|((t, _), aim)| match aim.on {
                    On::Pin(_) => pins,
                    On::Mounting { .. } => true,
                    _ => face.is_none_or(|f| *t <= f.0 + reach),
                })
                .min_by(|a, b| (a.0).1.total_cmp(&(b.0).1))
                .map(|(_, t)| *t);
            if let Some(t) = near {
                // Held to an axis, a key point gives how far along it the point goes.
                return Some(match (t.on, aids.lock) {
                    (On::Pin(_), _) | (_, None) => t,
                    (_, Some(Lock::Axis(k))) => {
                        free(origin + AXES[k] * (t.at - origin).dot(AXES[k]))
                    }
                    (_, Some(Lock::Plane(k))) => {
                        free(t.at - AXES[k] * (t.at - origin).dot(AXES[k]))
                    }
                });
            }
        }
        let gridded = |a: Aim| {
            let height = last.map(|l| l.z);
            let step = self.settings.dec(wd::GRID_DISTANCE_SETTING);
            let [x, y, z] = wd::on_grid(doc, document, a.point(), height, step);
            Aim {
                at: v3(x, y, z),
                ..a
            }
        };
        if let Some(held) = held {
            return held.hit(c.origin, c.dir).map(|at| gridded(free(at)));
        }
        if let Some((t, on, n)) = face {
            let at = ray.at(t);
            // A face is met from outside, whichever way round its triangles are.
            let normal = if n.dot(c.dir) > 0.0 { n * -1.0 } else { n };
            return Some(match doc.get(on) {
                Some(o) if o.class == ax::CLASS => gridded(Aim {
                    at,
                    on: On::Auxiliary(on),
                }),
                _ => Aim {
                    at,
                    on: On::Surface { on, normal },
                },
            });
        }
        if !aids.free {
            return None;
        }
        // Free space: level through the point before, or upright where the view is level.
        let flat = c.dir.z.abs() < FLAT;
        let normal = match (flat, c.dir.x.abs() > c.dir.y.abs()) {
            (false, _) => AXES[2],
            (true, true) => AXES[0],
            (true, false) => AXES[1],
        };
        ray.on_plane(origin, normal)
            .filter(|p| (*p - c.origin).dot(c.dir) >= 0.0)
            .map(|at| gridded(free(at)))
    }

    /// The nearest face of a placed part or an auxiliary object under the pointer: how far
    /// along the ray, the part, the normal.
    fn harness_face(
        &self,
        shapes: &crate::harness_scene_ui::Shapes,
        doc: &Document,
        c: &Click,
    ) -> Option<(f64, ObjectId, Vec3)> {
        shapes
            .all
            .iter()
            .filter_map(|s| {
                let o = doc.get(s.id).filter(|o| hd::selectable(o))?;
                if ![hd::PLACEMENT_CLASS, ax::CLASS].contains(&o.class.as_str()) {
                    return None;
                }
                let (t, triangle) = ray_hit(c.origin, c.dir, &s.mesh)?;
                Some((t, s.id, s.mesh.normal(triangle)))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
    }

    /// The environments whose keys work now, the narrowest first (ADR-0169).
    pub(crate) fn key_scopes(&self) -> &'static [KeyScope] {
        if self.view3d.hovered && self.open_harness_document_id().is_some() {
            &[KeyScope::Harness3d, KeyScope::View3d]
        } else if self.view3d.hovered {
            &[KeyScope::View3d]
        } else if self.harness_nailboard.is_some() {
            &[KeyScope::HarnessDrawing]
        } else {
            &[]
        }
    }

    /// Whether action `id` keeps its key in the open project: of HPRJ-005's keys a
    /// cable-assembly project lacks the single wire's (HPRJ-088); the workdesk's have no
    /// workdesk to work on there.
    pub(crate) fn harness_key_applies(&self, id: &str) -> bool {
        id != "harness.draw_wire"
            || self
                .project_doc()
                .map_or(true, |d| Flavour::of(d) != Flavour::CableAssembly)
    }

    /// Whether a command of the open document waits for points in the view.
    pub(crate) fn harness_waits_for_points(&self) -> bool {
        self.harness_drawing.is_some()
            || self.harness_add_point.is_some()
            || self.harness_aid.is_some()
            || self.harness_placing().is_some()
            || self.hub_placing()
            || self
                .harness_panel
                .as_ref()
                .is_some_and(|p| p.measure.active)
    }

    pub(crate) fn hub_placing(&self) -> bool {
        self.harness_hub_window
            .as_ref()
            .is_some_and(|w| w.placing.is_some())
    }

    /// The part the next click places: where it is read from, its number and variant.
    pub(crate) fn harness_placing(&self) -> Option<(Source, String, String)> {
        if let Some(p) = self.harness_prototype.as_ref().filter(|p| p.placing) {
            return Some((Source::Prototype, p.source.1.clone(), String::new()));
        }
        let nav = self.harness_navigator.as_ref().filter(|n| n.armed)?;
        let (number, variant) = nav.chosen.clone()?;
        Some((nav.from, number, variant))
    }

    /// The point the next one follows.
    pub(crate) fn harness_last_point(&self) -> Option<Vec3> {
        let doc = self.project_doc().ok()?;
        if let Some(d) = &self.harness_drawing {
            let last = d.draft.points.last().copied();
            let start = || d.draft.start.and_then(|e| hpa::end_position(doc, e));
            return last.or_else(start).map(|[x, y, z]| v3(x, y, z));
        }
        if let Some(a) = &self.harness_aid {
            return a.first();
        }
        let m = &self.harness_panel.as_ref()?.measure;
        (m.active && !m.links.done)
            .then(|| m.links.points.last().copied())
            .flatten()
    }

    /// What the waiting command would do with the point under the mouse, drawn over the
    /// scene (ADR-0236: a preview is never the scene).
    pub(crate) fn harness_command_marks(&mut self, out: &mut Vec<Mark3d>, hover: Option<&Click>) {
        if !self.harness_waits_for_points() {
            return;
        }
        let last = self.harness_last_point();
        let aids = self.harness_command_aids();
        let aim = hover.and_then(|c| self.harness_aim_with(c, last, aids));
        if let (Some(l), Some(lock)) = (last.or(aim.map(|a| a.at)), aids.lock) {
            self.lock_marks(out, l, lock);
        }
        self.drawing_marks(out, aim.as_ref());
        self.ghost_marks(out, aim.as_ref());
        self.harness_aid_marks(out, aim.as_ref());
        let measured = self
            .harness_panel
            .as_ref()
            .map(|p| &p.measure)
            .filter(|m| m.active);
        if let Some(m) = measured {
            let mut points = m.links.points.clone();
            if !m.links.done && !points.is_empty() {
                points.extend(aim.map(|a| a.at));
            }
            if points.len() > 1 {
                handles3d::measured(out, &points);
            }
        }
        if let Some(a) = aim {
            out.push(Mark3d::Point {
                at: a.at,
                color: match a.on {
                    On::Free | On::Surface { .. } => PREVIEW,
                    _ => HOVER,
                },
                filled: matches!(a.on, On::Pin(_) | On::Mounting { .. }),
            });
        }
    }

    /// The aids as the waiting command uses them: measuring has a choice of its own.
    pub(crate) fn harness_command_aids(&self) -> Aids {
        let aids = self.harness_mouse.aids;
        self.harness_panel
            .as_ref()
            .filter(|p| p.measure.active)
            .map_or(aids, |p| p.measure.mode.aids(aids.lock))
    }

    /// The line or the plane the next point is held to.
    fn lock_marks(&self, out: &mut Vec<Mark3d>, at: Vec3, lock: Lock) {
        let l = 400.0 * self.view3d.camera.scale;
        let axes: &[usize] = match lock {
            Lock::Axis(k) => &[k],
            Lock::Plane(k) => &[(k + 1) % 3, (k + 2) % 3],
        };
        out.extend(axes.iter().map(|k| Mark3d::Line {
            points: vec![at - AXES[*k] * l, at + AXES[*k] * l],
            color: axis_color(*k),
            width: 1.0,
        }));
    }

    /// The path drawn so far, on to the mouse, with the length of its last segment.
    fn drawing_marks(&self, out: &mut Vec<Mark3d>, aim: Option<&Aim>) {
        let (Some(d), Ok(doc)) = (&self.harness_drawing, self.project_doc()) else {
            return;
        };
        let start = d.draft.start.and_then(|e| hpa::end_position(doc, e));
        let mut points: Vec<Vec3> = start
            .into_iter()
            .chain(d.draft.points.iter().copied())
            .map(|[x, y, z]| v3(x, y, z))
            .collect();
        out.extend(points.iter().map(|at| Mark3d::Point {
            at: *at,
            color: PREVIEW,
            filled: true,
        }));
        if let Some(a) = aim.filter(|_| !points.is_empty()) {
            let [x, y, z] = self.held_harness_point(a.point());
            points.push(v3(x, y, z));
        }
        if points.len() < 2 {
            return;
        }
        let controls: Vec<ControlPoint> = points
            .iter()
            .map(|at| ControlPoint {
                at: *at,
                radius: None,
            })
            .collect();
        let radius = match d.draft.kind {
            PathKind::Tray => d.tray.radius,
            _ => 0.0,
        };
        let path = harness_path::evaluate(&controls, d.draft.interpolation, radius);
        out.push(Mark3d::Line {
            points: path.polyline,
            color: PREVIEW,
            width: 3.0,
        });
        let (a, b) = (points[points.len() - 2], points[points.len() - 1]);
        out.push(handles3d::text(
            (a + b) * 0.5,
            format!("{:.2} mm", (b - a).length()),
        ));
    }

    /// The part to place, where the click would put it.
    fn ghost_marks(&mut self, out: &mut Vec<Mark3d>, aim: Option<&Aim>) {
        let Some(part) = self.harness_placing() else {
            return;
        };
        let nav = self.harness_navigator.as_ref();
        let at = nav.and_then(|n| match (n.mount, aim) {
            (Some((target, Some(index))), _) => Some(hn::At::MountingPoint { target, index }),
            (_, aim) => aim.map(|a| a.placed(n.offset_mm())),
        });
        let hold = nav.map(|n| n.hold).unwrap_or_default();
        let (Some(at), Some(edges)) = (at, self.harness_ghost(part)) else {
            return;
        };
        if let Ok(pose) = self.project_doc().and_then(|d| hn::pose(d, at, &hold)) {
            let edges = edges.iter().map(|e| handles3d::moved(e, &pose));
            handles3d::lines(out, edges, PREVIEW);
        }
    }

    /// The outline of a part to place, read once.
    fn harness_ghost(
        &mut self,
        (from, number, variant): (Source, String, String),
    ) -> Option<Arc<Vec<Segment>>> {
        let lib = self.harness_part_source(from).ok()?;
        let of = Some((from, number.clone(), variant.clone(), lib.revision()));
        if self.harness_mouse.ghost.of != of {
            let part = parts::find(lib, &number, &variant)?;
            let home = Placement {
                t: lg::main_handle(lib, part.id).0 * -1.0,
                ..Placement::default()
            };
            let bodies = seized_core::harness_window_exchange::solid_bodies(lib, part.id, [1.0; 4]);
            let mut edges: Vec<Segment> = bodies
                .iter()
                .flat_map(|b| handles3d::outline(&b.mesh))
                .map(|e| handles3d::moved(&e, &home))
                .collect();
            if bodies.is_empty() {
                // Drawn as a box once placed (ADR-0160).
                let h = seized_core::harness_doc_exchange::DEFAULT_SIZE / 2.0;
                let (lo, hi) = (v3(-h, -h, -h), v3(h, h, h));
                edges = design::edges(&seized_geom::view3d::Mesh::cuboid(lo, hi, [1.0; 4]));
            }
            self.harness_mouse.ghost = Ghost {
                of,
                edges: Arc::new(edges),
            };
        }
        Some(self.harness_mouse.ghost.edges.clone())
    }

    /// The keys of a command that waits for points (HPRJ-003, HPRJ-005): X, Y and Z hold the
    /// next point to an axis, with Shift to a plane; while a part is placed R and T turn it,
    /// G takes its next point in hand and the arrows go through the mounting points.
    pub(crate) fn harness_command_uses(&self, key: egui::Key) -> bool {
        use egui::Key::*;
        if key == N && self.view3d.hovered && self.harness_align.is_some() {
            return true;
        }
        if !self.view3d.hovered || !self.harness_waits_for_points() {
            return false;
        }
        match key {
            X | Y | Z => true,
            R | T | G | ArrowLeft | ArrowRight => self.harness_placing().is_some(),
            _ => false,
        }
    }

    pub(crate) fn harness_command_keys(&mut self, ctx: &egui::Context) {
        use egui::Key::*;
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        for (k, key) in [X, Y, Z].into_iter().enumerate() {
            if !self.harness_command_uses(key) {
                continue;
            }
            // Shift first: a key without modifiers asked for is found with Shift held too.
            let shift = ctx.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, key));
            if shift || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key)) {
                let lock = if shift { Lock::Plane(k) } else { Lock::Axis(k) };
                let held = &mut self.harness_mouse.aids.lock;
                *held = (*held != Some(lock)).then_some(lock);
            }
        }
        if self.harness_command_uses(N)
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, N))
        {
            self.flip_harness_align();
        }
        for key in [R, T, G, ArrowLeft, ArrowRight] {
            if !self.harness_command_uses(key)
                || !ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key))
            {
                continue;
            }
            let r = match key {
                G => self.next_harness_base(),
                ArrowLeft => self.cycle_harness_mount(true),
                ArrowRight => self.cycle_harness_mount(false),
                _ => {
                    self.turn_harness_hold();
                    Ok(())
                }
            };
            if let Some(n) = &mut self.harness_navigator {
                n.message = r.err();
            }
        }
    }

    /// R while placing (HPRJ-062): the part in hand turned by the navigator's angle, about
    /// the axis the next point is held to, else about Z.
    pub(crate) fn turn_harness_hold(&mut self) {
        let axis = match self.harness_mouse.aids.lock {
            Some(Lock::Axis(k) | Lock::Plane(k)) => k,
            None => 2,
        };
        if let Some(n) = &mut self.harness_navigator {
            let turn = seized_core::harness_manipulate::axis_rotation(axis, n.angle);
            n.hold.turn = (turn * n.hold.turn).normalized();
        }
    }

    /// G while placing (HPRJ-062): the part in hand held by its next point.
    pub(crate) fn next_harness_base(&mut self) -> Result<(), String> {
        let (from, number, variant) = self.harness_placing().ok_or("Choose a part to place")?;
        let lib = self.harness_part_source(from)?;
        let part = parts::find(lib, &number, &variant).ok_or("The part is not in the library")?;
        let bases = lg::bases(lib, part.id);
        if let Some(n) = &mut self.harness_navigator {
            n.base = (n.base + 1) % bases.len();
            n.hold.by = bases[n.base].1;
        }
        Ok(())
    }
}
