//! Copper busbars with the mouse in the 3D view (T14.13, ADR-0252; spec MFG-024, MFG-026,
//! MFG-027): placing a bent busbar, changing its length, angles and bending positions, bending
//! it anew, and giving cut-outs to other busbars.

use eframe::egui;
use seized_core::command::Change;
use seized_core::copper::{self as cu, Placing};
use seized_core::copper_rail::{End, Leg, Rail, Reshaped, Side};
use seized_core::logic3d as lg;
use seized_core::object::{Document, Object, ObjectId};
use seized_core::placement3d as p3;
use seized_core::view3d_settings as vs;
use seized_geom::model3d::Rigid;
use seized_geom::pick3d::Ray;
use seized_geom::view3d::{Vec3, v3};

use crate::i18n::I18n;
use crate::pick3d_ui::{HOVER_COLOR, LINE_COLOR, PREVIEW_COLOR, Pick, REFUSED_COLOR, Want, line};
use crate::state::AppState;
use crate::tools3d_ui::{Command, Running};
use crate::viewport3d::{Click, Mark3d};
use crate::wiring_commands3d_ui::{Grip, arrow_marks, arrow_under, grip_under, number};

/// A command on copper busbars that picks in the 3D view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Copper {
    Place,
    Length,
    Angle,
    Positions,
    NewPosition,
    CutOuts,
}

/// What a step of these commands picks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// An end, a bend or a leg to take hold of.
    Grip,
    /// One of the arrows at the grip picked.
    Arrow,
    /// A place along the arrow picked.
    Along,
    /// The direction the legs beyond the bend picked turn to.
    Direction,
    /// A place on a long side of a leg.
    Place,
    /// Any busbar, and the mounting surface of a leg.
    Rail,
}

const GRIP: Want = Want::Copper(Target::Grip);
const ALONG: Want = Want::Copper(Target::Along);

impl Copper {
    /// What it picks, in order, with the prompt of each step.
    pub fn steps(self) -> &'static [(Want, &'static str)] {
        match self {
            Copper::Place => &[(
                Want::Surface,
                "Pick where the busbar goes; N puts it into a new copper bundle",
            )],
            Copper::Length => &[
                (GRIP, "Pick an end of a busbar"),
                (ALONG, "Pick the new end, or type how much longer it gets"),
            ],
            Copper::Angle => &[
                (GRIP, "Pick a bend"),
                (
                    Want::Copper(Target::Direction),
                    "Pick the direction of the leg, or type the angle",
                ),
            ],
            Copper::Positions => &[
                (GRIP, "Pick a bend or a leg"),
                (Want::Copper(Target::Arrow), "Pick an arrow"),
                (ALONG, "Pick the new place, or type a distance"),
            ],
            Copper::NewPosition => &[
                (GRIP, "Pick the end that stays where it is"),
                (
                    Want::Copper(Target::Place),
                    "Pick the place on the side the busbar is bent toward",
                ),
            ],
            Copper::CutOuts => &[
                (
                    Want::Copper(Target::Rail),
                    "Pick the busbar whose cut-outs are taken over",
                ),
                (
                    Want::Copper(Target::Rail),
                    "Pick the leg that takes them over",
                ),
            ],
        }
    }

    pub fn has_options(self) -> bool {
        matches!(self, Copper::Place | Copper::Angle | Copper::NewPosition)
    }

    /// How many of its picks it keeps when it starts again: the busbars the cut-outs come
    /// from.
    pub fn keeps(self) -> usize {
        usize::from(self == Copper::CutOuts)
    }
}

/// A busbar ready to be placed, as the dialog made it.
#[derive(Debug, Clone, PartialEq)]
pub struct Ready {
    pub rail: Rail,
    pub part: String,
    pub prefabricated: bool,
}

/// The options of these commands.
#[derive(Debug)]
pub struct CopperTools {
    pub ready: Option<Ready>,
    pub behind: bool,
    pub new_bundle: bool,
    /// How far from the place picked it goes, on the surface.
    pub offset: (f64, f64),
    /// The angle and radius a new bend gets.
    pub angle: f64,
    pub radius: f64,
    /// The legs before a bend turn, not those after it.
    pub turn_start: bool,
    grips: (Option<(u64, Copper, ObjectId)>, Vec<Grip>),
}

impl Default for CopperTools {
    fn default() -> Self {
        CopperTools {
            ready: None,
            behind: false,
            new_bundle: false,
            offset: (0.0, 0.0),
            angle: 90.0,
            radius: 10.0,
            turn_start: false,
            grips: (None, Vec::new()),
        }
    }
}

/// The grips command `c` offers on the busbars of layout space `space`, in the scene.
fn grips(doc: &Document, space: ObjectId, c: Copper) -> Vec<Grip> {
    let mut out = Vec::new();
    for o in p3::items_in(doc, space) {
        let Some(rail) = cu::rail(o).filter(|_| !cu::prefabricated(o)) else {
            continue;
        };
        let w = p3::world(doc, o);
        let legs = rail.legs();
        let mut add = |part: usize, at: Vec3, axes: &[Vec3]| {
            let axes = axes.iter().map(|a| w.apply_direction(*a)).enumerate();
            out.push(Grip {
                owner: o.id,
                part,
                at: w.apply(at),
                axes: axes.collect(),
            });
        };
        let (Some(first), Some(last)) = (legs.first(), legs.last()) else {
            continue;
        };
        match c {
            Copper::Length | Copper::NewPosition => {
                add(0, first.from, &[first.dir * -1.0]);
                add(1, last.to(), &[last.dir]);
            }
            Copper::Angle | Copper::Positions => {
                for (k, l) in legs.iter().enumerate().skip(1) {
                    add(k - 1, l.from, &[legs[k - 1].dir * -1.0, l.dir]);
                }
                for (k, l) in legs.iter().enumerate() {
                    // Legs count on after the bends.
                    let moves = rail.leg_moves(k).filter(|_| c == Copper::Positions);
                    if let Some(t) = moves {
                        add(legs.len() - 1 + k, (l.from + l.to()) * 0.5, &[t]);
                    }
                }
            }
            Copper::Place | Copper::CutOuts => {}
        }
    }
    out
}

fn end_of(part: Option<usize>) -> End {
    match part {
        Some(0) => End::Start,
        _ => End::End,
    }
}

/// Where point `p` on a side facing `normal` lies on `rail`, all in its item's coordinates:
/// the distance along its legs, the leg and the side.
fn on_leg(rail: &Rail, p: Vec3, normal: Vec3) -> Option<(f64, usize, Side)> {
    let mut before = 0.0;
    for (k, (leg, (from, to))) in rail.legs().iter().zip(rail.straights()).enumerate() {
        let q = p - leg.from;
        let x = q.dot(leg.dir);
        let side = [Side::Front, Side::Back, Side::Left, Side::Right]
            .into_iter()
            .find(|s| leg.facing(*s).dot(normal) > 0.999);
        let near = |v: f64, size: f64| v.abs() <= size / 2.0 + 0.5;
        if let Some(side) = side
            && (from..=to).contains(&x)
            && near(q.dot(leg.front), rail.thickness)
            && near(q.dot(leg.left()), rail.width)
        {
            return Some((before + x, k, side));
        }
        before += leg.length;
    }
    None
}

/// The edges of `rail` placed at `at` in the scene.
fn outline_marks(rail: &Rail, at: &Rigid, color: egui::Color32) -> Vec<Mark3d> {
    let edges = rail.model().edges.into_iter();
    edges
        .map(|e| line(e.into_iter().map(|p| at.apply(p)).collect(), color, 2.0))
        .collect()
}

impl AppState {
    /// The running command's grips, worked out again when the project changed.
    pub(crate) fn refresh_copper(&mut self) {
        let (Some(space), Some(s)) = (self.mouse_space(), self.session()) else {
            return;
        };
        let Some(Command::Copper(c)) = self.tools3d.running.as_ref().map(|r| r.command) else {
            return;
        };
        let of = Some((s.doc.revision(), c, space));
        if self.tools3d.copper.grips.0 != of {
            self.tools3d.copper.grips = (of, grips(&s.doc, space, c));
        }
    }

    /// Command `c` starts: Update multiple cut-outs works out first what is taken over.
    pub(crate) fn copper_started(&mut self, c: Copper) -> Result<(), String> {
        match c {
            Copper::Place if self.tools3d.copper.ready.is_none() => {
                Err("Choose the busbar's part and form first".into())
            }
            Copper::CutOuts => self.update_multiple_cut_outs(),
            _ => Ok(()),
        }
    }

    /// What the busbars of the open layout space take over from one another, worked out
    /// again (MFG-027).
    pub fn update_multiple_cut_outs(&mut self) -> Result<(), String> {
        let space = self.view3d.layout_space.ok_or("Open a layout space")?;
        let hold = !self.settings.bool(cu::UPDATE_SETTING);
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = cu::update_taken_over(doc, space, hold);
        self.commit_3d("Update multiple cut-outs", changes)
    }

    fn copper_grip(&self, r: &Running) -> Option<&Grip> {
        let p = r.picks.first()?;
        let grips = &self.tools3d.copper.grips.1;
        grips
            .iter()
            .find(|g| Some(g.owner) == p.item && Some(g.part) == p.part)
    }

    /// The rail the first pick took hold of, with its place in the scene.
    fn held_rail(&self, r: &Running) -> Option<(ObjectId, Rail, Rigid)> {
        let doc = &self.session()?.doc;
        let o = doc.get(r.picks.first()?.item?)?;
        Some((o.id, cu::rail(o)?, p3::world(doc, o)))
    }

    /// The line the next pick lies on: along the arrow picked, or the only one there is.
    fn copper_arrow(&self, r: &Running) -> Option<(Vec3, Vec3)> {
        let g = self.copper_grip(r)?;
        let k = r.picks.get(1).and_then(|p| p.part).unwrap_or(0);
        Some((g.at, g.axes.iter().find(|(n, _)| *n == k)?.1))
    }

    pub(crate) fn copper_pick(&self, r: &Running, target: Target, c: &Click) -> Option<Pick> {
        let ray = c.ray();
        let reach = self.view3d.reach();
        match target {
            Target::Grip => grip_under(&self.tools3d.copper.grips.1, &ray, reach),
            Target::Arrow => arrow_under(self.copper_grip(r)?, &ray, reach),
            Target::Along => {
                let (from, axis) = self.copper_arrow(r)?;
                self.pick_along(from, axis, c)
            }
            Target::Direction => self.direction_under(r, &ray),
            Target::Place => {
                let (item, rail, w) = self.held_rail(r)?;
                let back = w.inverse();
                let faces = self.view3d.picker.faces(&ray);
                let hit = faces.into_iter().find(|h| h.id == item)?;
                let normal = back.apply_direction(hit.normal);
                let (mut x, leg, side) = on_leg(&rail, back.apply(hit.point), normal)?;
                let before: f64 = rail.legs()[..leg].iter().map(|l| l.length).sum();
                if let Some(step) = self.grid_3d() {
                    x = before + ((x - before) / step).round() * step;
                }
                let l = rail.legs()[leg];
                let out = match side {
                    Side::Front | Side::Back => rail.thickness,
                    Side::Left | Side::Right => rail.width,
                };
                let at = l.from + l.dir * (x - before) + l.facing(side) * (out / 2.0);
                Some(Pick {
                    item: Some(item),
                    normal: hit.normal,
                    ..Pick::at(w.apply(at))
                })
            }
            Target::Rail => {
                let doc = &self.session()?.doc;
                let hit = self.view3d.picker.face(&ray)?;
                cu::rail(doc.get(hit.id)?)?;
                let s = seized_core::arrange3d::surface_at(doc, hit.id, hit.point, hit.normal);
                let on = |s: &Object| {
                    let q = lg::world(doc, s).inverse().apply(hit.point);
                    (s.id, (q.x, q.y))
                };
                Some(Pick {
                    item: Some(hit.id),
                    surface: s.map(on),
                    normal: hit.normal,
                    ..Pick::at(hit.point)
                })
            }
        }
    }

    /// The place on the circle round the bend picked that `ray` points at, to a degree.
    fn direction_under(&self, r: &Running, ray: &Ray) -> Option<Pick> {
        let (item, rail, w) = self.held_rail(r)?;
        let (at, dir, toward) = self.turning(r, &rail)?;
        let (centre, x, y) = (
            w.apply(at),
            w.apply_direction(dir),
            w.apply_direction(toward),
        );
        let p = ray.on_plane(centre, x.cross(y))? - centre;
        let degrees = p.dot(y).atan2(p.dot(x)).to_degrees().round();
        Some(Pick {
            item: Some(item),
            ..Pick::at(self.on_circle(centre, x, y, degrees))
        })
    }

    fn on_circle(&self, centre: Vec3, x: Vec3, y: Vec3, degrees: f64) -> Vec3 {
        let (s, c) = degrees.to_radians().sin_cos();
        centre + (x * c + y * s) * (self.view3d.reach() * 8.0)
    }

    /// The bend the first pick of `r` took hold of: its corner, the direction a straight rail
    /// would go on in, and square to it the one its angle counts toward.
    fn turning(&self, r: &Running, rail: &Rail) -> Option<(Vec3, Vec3, Vec3)> {
        let k = r.picks.first()?.part?;
        let legs = rail.legs();
        let (a, b): (&Leg, &Leg) = (legs.get(k)?, legs.get(k + 1)?);
        let sign = rail.bends().get(k)?.angle.signum();
        // What turns goes away from the corner; what stays does so the other way.
        let (dir, now) = if self.tools3d.copper.turn_start {
            (b.dir * -1.0, a.dir * -1.0)
        } else {
            (a.dir, b.dir)
        };
        let toward = (now - dir * now.dot(dir)).normalized() * sign;
        Some((b.from, dir, toward))
    }

    /// The angle pick `p` turns the bend to.
    fn picked_angle(&self, r: &Running, rail: &Rail, w: &Rigid, p: &Pick) -> Option<f64> {
        let (at, dir, toward) = self.turning(r, rail)?;
        let q = w.inverse().apply(p.at) - at;
        Some(q.dot(toward).atan2(q.dot(dir)).to_degrees())
    }

    /// The rail as the running command makes it with `p` as its last pick.
    fn copper_shape(&self, c: Copper, r: &Running, p: &Pick) -> Result<Reshaped, String> {
        let (_, rail, w) = self.held_rail(r).ok_or("Select a bent busbar")?;
        let t = &self.tools3d.copper;
        let part = r.picks[0].part.unwrap_or(0);
        let by = || {
            let (from, axis) = self.copper_arrow(r).ok_or("Pick an arrow")?;
            Ok::<f64, String>((p.at - from).dot(axis))
        };
        match c {
            Copper::Length => rail.change_length(end_of(Some(part)), by()?),
            Copper::Angle => {
                let fixed = if t.turn_start { End::End } else { End::Start };
                let angle = self.picked_angle(r, &rail, &w, p).ok_or("Pick a bend")?;
                rail.change_angle(part, angle, fixed)
            }
            Copper::Positions => {
                let bends = rail.bends().len();
                if part < bends {
                    let forward = r.picks.get(1).and_then(|a| a.part) == Some(1);
                    rail.move_bend(part, forward, by()?)
                } else {
                    rail.move_leg(part - bends, by()?)
                }
            }
            Copper::NewPosition => {
                let back = w.inverse();
                let normal = back.apply_direction(p.normal);
                let (x, _, side) = on_leg(&rail, back.apply(p.at), normal)
                    .ok_or("Pick a place on a leg of the busbar")?;
                rail.insert_bend(x, t.angle, side, t.radius, end_of(Some(part)))
            }
            Copper::Place | Copper::CutOuts => Err("Select a bent busbar".into()),
        }
    }

    /// What `text` typed for the next step of `r` stands for: a length, a distance or an
    /// angle; false when the step takes none.
    pub(crate) fn copper_type(&mut self, r: &Running, text: &str) -> Result<bool, String> {
        let Command::Copper(c) = r.command else {
            return Ok(false);
        };
        let want = c.steps().get(r.picks.len()).map(|(want, _)| *want);
        let typed = || {
            let v = text.trim().trim_end_matches('°').replace(',', ".");
            v.parse::<f64>()
                .map_err(|_| String::from("Enter a distance or an angle"))
        };
        let item = r.picks.first().and_then(|p| p.item);
        let at = match want {
            Some(ALONG) => {
                let (from, axis) = self.copper_arrow(r).ok_or("Pick an arrow")?;
                from + axis * typed()?
            }
            Some(Want::Copper(Target::Direction)) => {
                let (_, rail, w) = self.held_rail(r).ok_or("Pick a bend")?;
                let (at, dir, toward) = self.turning(r, &rail).ok_or("Pick a bend")?;
                let turn = |d| w.apply_direction(d);
                self.on_circle(w.apply(at), turn(dir), turn(toward), typed()?)
            }
            _ => return Ok(false),
        };
        self.tool3d_pick(Pick {
            item,
            ..Pick::at(at)
        });
        Ok(true)
    }

    /// How the busbar in hand goes onto the surface of `p`.
    fn copper_placing(&self, doc: &Document, p: &Pick) -> Placing {
        let below = p.item.and_then(|id| doc.get(id)).filter(|o| cu::is(o));
        let t = &self.tools3d.copper;
        Placing {
            behind: t.behind,
            new_bundle: t.new_bundle,
            // On a busbar it joins the bundle under the mouse.
            bundle: below.and_then(cu::bundle_of),
            prefabricated: t.ready.as_ref().is_some_and(|r| r.prefabricated),
            multiple: self.settings.bool(cu::INHERIT_SETTING),
        }
    }

    fn copper_at(&self, p: &Pick) -> Option<(ObjectId, (f64, f64))> {
        let (surface, (x, y)) = p.surface?;
        let (dx, dy) = self.tools3d.copper.offset;
        Some((surface, (x + dx, y + dy)))
    }

    /// Places the busbar in hand at `p` (MFG-024).
    fn place_copper(&mut self, p: &Pick) -> Result<ObjectId, String> {
        let ready = self.tools3d.copper.ready.clone();
        let ready = ready.ok_or("Choose the busbar's part and form first")?;
        let (surface, at) = self
            .copper_at(p)
            .ok_or("Pick a point of a mounting surface")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let how = self.copper_placing(doc, p);
        let tables = self.bending_tables();
        let hold = !self.settings.bool(cu::UPDATE_SETTING);
        let id = self.place_built("Busbar (bending)", |doc, store| {
            let s = doc
                .get(surface)
                .ok_or("the mounting surface no longer exists")?;
            let (id, mut changes) = cu::place(doc, s, at, &ready.rail, how, store)?;
            // MFG-029: the corrected length with the rail.
            changes.extend(seized_core::bending::store_length(id, &ready.rail, &tables));
            changes.extend(seized_core::part_reference::new_references(
                id,
                &[seized_core::part_reference::Row::new(&ready.part, "")],
            )?);
            Ok((id, changes))
        })?;
        self.tools3d.copper.new_bundle = false;
        if hold && how.multiple {
            self.update_multiple_cut_outs()?;
        }
        Ok(id)
    }

    /// Reshape rail `id` (MFG-026) by `f`.
    pub fn reshape_copper(
        &mut self,
        id: ObjectId,
        f: impl FnOnce(&Rail) -> Result<Reshaped, String>,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let rail = doc.get(id).and_then(cu::rail);
        let new = f(&rail.ok_or("Select a bent busbar")?)?;
        let tables = self.bending_tables();
        self.place_built("Change busbar", |doc, store| {
            let mut changes = cu::reshape(doc, id, &new, store)?;
            changes.extend(seized_core::bending::store_length(id, &new.rail, &tables));
            Ok((id, changes))
        })?;
        Ok(())
    }

    /// Carries out command `c` with the picks of `r`.
    pub(crate) fn finish_copper(&mut self, c: Copper, r: &Running) -> Result<(), String> {
        let last = r.picks[r.picks.len() - 1];
        match c {
            Copper::Place => {
                let id = self.place_copper(&last)?;
                self.selection3d = vec![id];
                self.status = self.i18n.tr("Busbar placed").to_string();
            }
            Copper::CutOuts => {
                let (target, _) = last.surface.ok_or("Pick a leg of a bent busbar")?;
                let doc = &self.session().ok_or("no project is open")?.doc;
                // The busbars selected before give theirs too.
                let mut from: Vec<ObjectId> = r.picks[0].item.into_iter().collect();
                from.extend(self.selection3d.iter().filter(|id| Some(**id) != last.item));
                let changes: Vec<Change> = cu::give(doc, &from, target)?;
                self.commit_3d("Update multiple cut-outs", changes)?;
                self.update_multiple_cut_outs()?;
            }
            _ => {
                let new = self.copper_shape(c, r, &last)?;
                let id = r.picks[0].item.ok_or("Select a bent busbar")?;
                self.reshape_copper(id, |_| Ok(new))?;
            }
        }
        Ok(())
    }

    /// Whether the running command takes key `key` itself.
    pub(crate) fn copper_uses(&self, key: egui::Key) -> bool {
        key == egui::Key::N
            && matches!(
                &self.tools3d.running,
                Some(r) if r.command == Command::Copper(Copper::Place)
            )
    }

    pub(crate) fn copper_keys(&mut self, ui: &egui::Ui) {
        if self.copper_uses(egui::Key::N) && ui.input(|i| i.key_pressed(egui::Key::N)) {
            let t = &mut self.tools3d.copper;
            t.new_bundle = !t.new_bundle;
        }
    }

    /// What is drawn over the scene for the running command with the mouse at `p`.
    pub(crate) fn copper_marks(&self, r: &Running, p: Option<&Pick>) -> Vec<Mark3d> {
        let Command::Copper(c) = r.command else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let step = c.steps().get(r.picks.len()).map(|(want, _)| *want);
        if step == Some(GRIP) {
            // Green dots at bends, arrows where something moves along (MFG-026).
            for g in &self.tools3d.copper.grips.1 {
                if c == Copper::Length {
                    out.extend(arrow_marks(g, None, self.view3d.reach(), &[], true));
                }
                out.push(Mark3d::Point {
                    at: g.at,
                    color: PREVIEW_COLOR,
                    filled: c == Copper::Angle,
                });
            }
        }
        if let Some(g) = self.copper_grip(r).filter(|_| c != Copper::Angle) {
            let arrow = r.picks.get(1).or(p.filter(|_| c == Copper::Positions));
            let chosen = arrow.and_then(|p| p.part);
            if c != Copper::NewPosition {
                let reach = self.view3d.reach();
                out.extend(arrow_marks(g, chosen, reach, &[], c == Copper::Length));
            }
        }
        let Some(p) = p else { return out };
        out.extend(self.copper_preview(c, r, p));
        out
    }

    fn copper_preview(&self, c: Copper, r: &Running, p: &Pick) -> Vec<Mark3d> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        let text = |text: String| Mark3d::Text { at: p.at, text };
        if c == Copper::Place {
            let shown = self.tools3d.copper.ready.as_ref().zip(self.copper_at(p));
            let Some((ready, (surface, at))) = shown else {
                return Vec::new();
            };
            let Some((s, item)) = doc
                .get(surface)
                .and_then(|s| Some((s, doc.get(s.parent?)?)))
            else {
                return Vec::new();
            };
            let how = self.copper_placing(doc, p);
            let at = p3::world(doc, item).then_inner(&cu::placed_at(s, at, how.behind));
            let mut out = outline_marks(&ready.rail, &at, PREVIEW_COLOR);
            let space = p3::layout_space_of(doc, item);
            let to = how
                .bundle
                .or_else(|| cu::active(doc, space?))
                .filter(|_| !how.new_bundle);
            // GED-050: the bundle it joins, in the colour of the user's settings.
            let color = self.colour_setting(vs::ACTIVE_BUNDLE_COLOR_SETTING);
            for o in to.iter().flat_map(|b| cu::rails_of(doc, *b)) {
                if let Some(rail) = cu::rail(o) {
                    out.extend(outline_marks(&rail, &p3::world(doc, o), color));
                }
            }
            let name = to
                .and_then(|b| doc.get(b))
                .map_or(self.i18n.tr("New copper bundle").to_string(), |b| {
                    b.text(cu::BUNDLE_NAME_KEY).to_string()
                });
            out.push(text(name));
            return out;
        }
        if c == Copper::CutOuts {
            // The surface picked, with its corner and axes.
            let Some(s) = p.surface.and_then(|(id, _)| doc.get(id)) else {
                return Vec::new();
            };
            let mut out = crate::pick3d_ui::surface_marks(doc, s, HOVER_COLOR);
            let w = lg::world(doc, s);
            let length = self.view3d.reach() * 4.0;
            let from = lg::outline(s).first().copied().unwrap_or_default();
            let at = w.apply(v3(from.0, from.1, 0.0));
            for (axis, color) in [
                (v3(length, 0.0, 0.0), REFUSED_COLOR),
                (v3(0.0, length, 0.0), PREVIEW_COLOR),
                (v3(0.0, 0.0, length), HOVER_COLOR),
            ] {
                out.push(line(vec![at, at + w.apply_direction(axis)], color, 2.0));
            }
            return out;
        }
        let mut out = Vec::new();
        if c == Copper::NewPosition && r.picks.len() == 1 {
            out.extend(self.touching_marks(r, p));
        }
        if r.picks.len() + 1 < c.steps().len() {
            return out;
        }
        let Some((_, _, w)) = self.held_rail(r) else {
            return out;
        };
        match self.copper_shape(c, r, p) {
            Ok(new) => {
                let refused = new.rail.check().err();
                let color = if refused.is_some() {
                    REFUSED_COLOR
                } else {
                    PREVIEW_COLOR
                };
                out.extend(outline_marks(&new.rail, &w, color));
                out.push(text(match refused {
                    Some(e) => self.i18n.tr(&e).to_string(),
                    None => format!(
                        "{}: {:.1} mm",
                        self.i18n.tr("Unfolded length"),
                        new.rail.unfolded_length()
                    ),
                }));
            }
            Err(e) => out.push(text(self.i18n.tr(&e).to_string())),
        }
        out
    }

    /// The cuboid cursor of a new bend and the line where it touches the busbar.
    fn touching_marks(&self, r: &Running, p: &Pick) -> Vec<Mark3d> {
        let Some((_, rail, w)) = self.held_rail(r) else {
            return Vec::new();
        };
        let back = w.inverse();
        let Some((_, leg, side)) = on_leg(&rail, back.apply(p.at), back.apply_direction(p.normal))
        else {
            return Vec::new();
        };
        let leg = rail.legs()[leg];
        let (across, wide) = match side {
            Side::Front | Side::Back => (leg.left(), rail.width),
            Side::Left | Side::Right => (leg.front, rail.thickness),
        };
        let [along, across, up] = [leg.dir, across, leg.facing(side)].map(|d| w.apply_direction(d));
        let size = self.view3d.reach() * 2.0;
        let corner = |x: f64, y: f64, z: f64| {
            p.at + along * (x * size) + across * (y * wide / 2.0) + up * (z * size * 2.0)
        };
        let ring = |z: f64| {
            let r = [
                (-1.0, -1.0),
                (1.0, -1.0),
                (1.0, 1.0),
                (-1.0, 1.0),
                (-1.0, -1.0),
            ];
            line(r.map(|(x, y)| corner(x, y, z)).to_vec(), LINE_COLOR, 1.5)
        };
        let mut out = vec![ring(0.0), ring(1.0)];
        for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let edge = vec![corner(x, y, 0.0), corner(x, y, 1.0)];
            out.push(line(edge, LINE_COLOR, 1.5));
        }
        let touching = vec![corner(0.0, -1.0, 0.0), corner(0.0, 1.0, 0.0)];
        out.push(line(touching, HOVER_COLOR, 4.0));
        out
    }
}

/// The options of command `c`.
pub(crate) fn options_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, c: Copper) {
    let t = &mut state.tools3d.copper;
    match c {
        Copper::Place => {
            for (label, v) in [("Offset X", &mut t.offset.0), ("Offset Y", &mut t.offset.1)] {
                number(ui, i, label, v, -10_000.0..=10_000.0, " mm");
            }
            ui.checkbox(&mut t.behind, i.tr("Turned by 180° behind the surface"));
            ui.checkbox(&mut t.new_bundle, i.tr("New copper bundle"));
        }
        Copper::Angle => {
            ui.checkbox(&mut t.turn_start, i.tr("Turn the legs before the bend"));
        }
        Copper::NewPosition => {
            number(ui, i, "Angle", &mut t.angle, 1.0..=179.0, "°");
            number(ui, i, "Bending radius", &mut t.radius, 0.1..=1000.0, " mm");
        }
        _ => {}
    }
}
