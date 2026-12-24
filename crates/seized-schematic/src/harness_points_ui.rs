//! Commands on points clicked in the view (T14.23; spec HPRJ-076, HPRJ-077, HPRJ-082,
//! HWS-008, HWS-010): Merge control points, Merge bundles, Split, Loop and Remove special
//! component. Each waits for the next
//! point when it is done, until Esc or the right button ends it.

use eframe::egui;
use seized_core::harness_doc as hd;
use seized_core::harness_merge::{self as hm, Spot};
use seized_core::harness_path_parts as pp;
use seized_core::harness_paths as hpa;
use seized_core::object::{Document, ObjectId};
use seized_geom::view3d::Vec3;

use crate::state::AppState;
use crate::viewport3d::Click;

/// Points on a path closer together than this, mm, are not told apart by a click.
const STEP: f64 = 1.0;
/// At most as many places are looked at in one stretch of a path.
const MOST: f64 = 2000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Merge,
    MergeBundles,
    Split,
    Loop,
    /// Takes a special component off its path, to where is clicked next.
    Remove,
}

impl Command {
    fn label(self) -> &'static str {
        match self {
            Command::Merge => "Merge control points",
            Command::MergeBundles => "Merge bundles",
            Command::Split => "Split",
            Command::Loop => "Loop",
            Command::Remove => "Remove special component",
        }
    }
}

/// A command waiting for points.
#[derive(Debug, Clone)]
pub struct PointClicks {
    command: Command,
    /// What Merge control points or Remove special component moves.
    first: Option<Spot>,
    message: Option<String>,
}

/// Where the ray of `c` passes nearest to `line`.
pub(crate) fn nearest_on(line: &[Vec3], c: &Click) -> Option<Vec3> {
    let ray = c.ray();
    line.windows(2)
        .flat_map(|w| {
            let n = ((w[1] - w[0]).length() / STEP).ceil().clamp(1.0, MOST) as usize;
            let (a, d) = (w[0], w[1] - w[0]);
            (0..=n).map(move |k| a + d * (k as f64 / n as f64))
        })
        .min_by(|a, b| ray.beside(*a).1.total_cmp(&ray.beside(*b).1))
}

/// Where path `id` was clicked: on a point of its own within `reach`, else in between.
pub(crate) fn on_path(doc: &Document, id: ObjectId, c: &Click, reach: f64) -> Option<Spot> {
    let o = doc.get(id)?;
    let ray = c.ray();
    let own = hpa::points(doc, o)
        .into_iter()
        .map(|p| (ray.beside(p.at).1, p.at))
        .filter(|(d, _)| *d <= reach)
        .min_by(|a, b| a.0.total_cmp(&b.0));
    let at = match own {
        Some((_, p)) => p,
        None => nearest_on(&seized_core::harness_course::course(doc, o), c)?,
    };
    Some(Spot::Path { path: id, at })
}

impl AppState {
    /// Starts `command`. A chosen point is the first one it takes.
    pub fn start_harness_points(&mut self, command: Command) -> Result<(), String> {
        self.required_harness_document()?;
        self.harness_command_anew(move |s| s.start_harness_points(command));
        let chosen = self.harness_mouse.point.and_then(|p| {
            let doc = self.project_doc().ok()?;
            let at = hpa::points(doc, doc.get(p.path)?).get(p.k)?.at;
            Some(Spot::Path { path: p.path, at })
        });
        // A selected component on a path is the one taken off.
        let first = self.selection3d.first().copied().filter(|id| {
            let o = self.project_doc().ok().and_then(|d| d.get(*id));
            command == Command::Remove && o.is_some_and(pp::sits)
        });
        self.harness_points = Some(PointClicks {
            command,
            first: first.map(|part| Spot::Part { part, at: None }),
            message: None,
        });
        if let Some(spot) = chosen {
            let r = self.harness_point_taken(spot);
            self.harness_points_say(r);
        }
        Ok(())
    }

    fn harness_points_say(&mut self, r: Result<(), String>) {
        if let Some(p) = &mut self.harness_points {
            p.message = r.err();
        }
    }

    /// The waiting command takes `spot`.
    pub(crate) fn harness_point_taken(&mut self, spot: Spot) -> Result<(), String> {
        let waiting = self.harness_points.clone().ok_or("No command is waiting")?;
        let document = self.required_harness_document()?;
        let doc = self.project_doc()?;
        let sits = |id| doc.get(id).is_some_and(pp::sits);
        let path = match spot {
            Spot::Path { path, at } => Ok((path, at)),
            Spot::Part { .. } => Err("Click a point of a path"),
        };
        match (waiting.command, waiting.first) {
            (Command::Remove, None) if !matches!(spot, Spot::Part { part, .. } if sits(part)) => {
                return Err("Click a special component on a path".into());
            }
            (Command::Remove, Some(first)) => {
                let (Spot::Part { part, .. }, Spot::Part { at: Some(to), .. }) = (first, spot)
                else {
                    return Err("Click where it goes".into());
                };
                let cs = pp::remove_from_path(doc, part, [to.x, to.y, to.z])?;
                self.harness_project_commit("Remove special component", cs)?;
                self.selection3d = vec![part];
                if let Some(p) = &mut self.harness_points {
                    p.first = None;
                }
            }
            (Command::Merge | Command::Remove, None) => {
                if let Some(p) = &mut self.harness_points {
                    p.first = Some(spot);
                }
            }
            (Command::Merge, Some(first)) => {
                let cs = hm::merge(doc, document, first, spot)?;
                self.harness_project_commit("Merge control points", cs)?;
                if let Some(p) = &mut self.harness_points {
                    p.first = None;
                }
            }
            (Command::MergeBundles, _) => {
                let (id, cs) = hm::merge_bundles(doc, document, path?.1)?;
                self.harness_project_commit("Merge bundles", cs)?;
                self.selection3d = vec![id];
            }
            (Command::Split, _) => {
                let (path, at) = path?;
                let (new, cs) = hm::split(doc, document, path, at)?;
                self.harness_project_commit("Split", cs)?;
                self.selection3d = vec![path, new];
            }
            (Command::Loop, _) => {
                let (path, at) = path?;
                let (cp, cs) = hm::control_point(doc, path, at)?;
                if !cs.is_empty() {
                    self.harness_project_commit("Control point", cs)?;
                }
                self.selection3d = vec![self.add_harness_loop(cp)?];
            }
        }
        self.harness_mouse.point = None;
        Ok(())
    }

    /// Takes the 3D view's click while a command waits for a point. `true` when taken.
    pub(crate) fn take_harness_point_click(&mut self) -> bool {
        if self.open_harness_document_id().is_none() {
            return false;
        }
        let Some(waiting) = self.harness_points.clone() else {
            return false;
        };
        let Some(c) = self.view3d.clicked.take() else {
            return false;
        };
        let spot = self.harness_spot(&c, &waiting);
        let r = match spot {
            Some(s) => self.harness_point_taken(s),
            None => Err("Nothing there to work on".into()),
        };
        self.harness_points_say(r);
        true
    }

    fn harness_spot(&mut self, c: &Click, waiting: &PointClicks) -> Option<Spot> {
        if let (Command::Remove, Some(first)) = (waiting.command, waiting.first) {
            let Spot::Part { part, .. } = first else {
                return None;
            };
            let at = Some(self.harness_aim(c, None)?.at);
            return Some(Spot::Part { part, at });
        }
        let reach = self.view3d.reach();
        let under = self.harness_objects_under(c);
        let aids = crate::harness_aim_ui::Aids {
            surface: true,
            free: false,
            key_point: false,
            lock: None,
        };
        let face = self.harness_aim_with(c, None, aids).map(|a| a.at);
        let doc = self.project_doc().ok()?;
        // The second place is on something else than the first.
        let taken = waiting.first.map(|s| match s {
            Spot::Path { path, .. } => path,
            Spot::Part { part, .. } => part,
        });
        let parts = matches!(waiting.command, Command::Merge | Command::Remove);
        let paths = waiting.command != Command::Remove;
        under
            .into_iter()
            .filter(|id| Some(*id) != taken)
            .find_map(|id| match doc.get(id)?.class.as_str() {
                hd::PATH_CLASS if paths => on_path(doc, id, c, reach),
                hd::PLACEMENT_CLASS if parts => Some(Spot::Part { part: id, at: face }),
                _ => None,
            })
    }

    /// What Merge control points has taken so far, for the view to mark.
    pub(crate) fn harness_first_spot(&self) -> Option<Vec3> {
        match self.harness_points.as_ref()?.first? {
            Spot::Path { at, .. } => Some(at),
            Spot::Part { part, at } => at.or_else(|| {
                let [x, y, z] = hd::position(self.project_doc().ok()?.get(part)?);
                Some(seized_geom::view3d::v3(x, y, z))
            }),
        }
    }
}

/// What the waiting command asks for.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(p) = state.harness_points.clone() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    egui::Window::new(i.tr(p.command.label()))
        .id(egui::Id::unique("harness_points"))
        .open(&mut open)
        .resizable(false)
        .anchor(egui::Align2::LEFT_BOTTOM, [12.0, -40.0])
        .show(ctx, |ui| {
            ui.label(i.tr(match (p.command, p.first) {
                (Command::Merge, None) => {
                    "Click what is moved: a point of a path, a clip or a component"
                }
                (Command::Remove, None) => "Click the special component taken off its path",
                (Command::Merge | Command::Remove, Some(_)) => "Click where it goes",
                (Command::MergeBundles, _) => "Click the point where two bundles meet",
                (Command::Split, _) => "Click where the bundle or cable tray is split",
                (Command::Loop, _) => "Click where the loop goes",
            }));
            if let Some(m) = &p.message {
                ui.colored_label(ui.visuals().warn_fg_color, m);
            }
        });
    if !open {
        state.harness_points = None;
    }
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError, KeyScope};
    for (id, name, desc, command) in [
        (
            "harness.merge_points",
            "Merge control points",
            "Bring two bundles, cable trays, a bundle and a clip, a leading part or a component together at a point",
            Command::Merge,
        ),
        (
            "harness.merge_bundles",
            "Merge bundles",
            "Make one bundle of the two that meet at the point clicked",
            Command::MergeBundles,
        ),
        (
            "harness.split",
            "Split",
            "Split a bundle or a cable tray where it is clicked",
            Command::Split,
        ),
        (
            "harness.place_loop",
            "Loop",
            "Store extra length in a loop where a path is clicked",
            Command::Loop,
        ),
        (
            "harness.remove_special",
            "Remove special component",
            "Take a splice, fuse, light, capacitor or resistor off its path, to where is clicked next",
            Command::Remove,
        ),
    ] {
        r.register(
            ActionDef::new(id, name, desc).scope(KeyScope::View3d),
            move |s: &mut AppState, _| s.start_harness_points(command).map_err(ActionError::Failed),
        );
    }
}
