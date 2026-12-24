//! Attaching parts by clicks (HWS-012 … HWS-019, HPRJ-083, HPRJ-089): the part chosen in the
//! part navigator goes on what is clicked in the view or in the tree. Seals and plugs go on
//! pins, a wire terminal on a wire end or a pin, a multiple seal on a part, ties and labels
//! on paths and surface protections, anything else serves the object as an accessory. A
//! fitting object selected beforehand takes the part at once; the command then waits for the
//! next one.

use eframe::egui;
use seized_core::command::{Change, apply_raw};
use seized_core::harness_accessories as ac;
use seized_core::harness_attached::{self as at, Kind};
use seized_core::harness_doc as hd;
use seized_core::harness_library::{self as hl, ItemType};
use seized_core::harness_paths::{self as hpa, End, EndSide};
use seized_core::harness_pins as pn;
use seized_core::harness_protection as pr;
use seized_core::harness_ties as ti;
use seized_core::harness_tree::Row;
use seized_core::object::{Document, ObjectId};
use seized_geom::view3d::{Vec3, v3};

use crate::harness_aim_ui::On;
use crate::state::AppState;

/// How the part goes on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// As its type does.
    Own,
    /// As its type does, with geometry (HWS-018, HWS-019).
    Graphical,
    /// As an accessory for the lists only, whatever its type (HWS-019).
    Accessory,
}

/// The command waiting for what the part goes on.
#[derive(Debug, Clone)]
pub struct Attaching {
    way: Way,
    part: (String, String),
    /// The pins of a clicked grouped pin the part can go on, with their names (HWS-014).
    choose: Vec<(Target, String)>,
    message: Option<String>,
}

/// What was pointed at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Target {
    pub object: ObjectId,
    pub pin: Option<ObjectId>,
    pub side: Option<EndSide>,
    /// Where, in the view.
    pub at: Option<Vec3>,
}

impl Target {
    fn object(object: ObjectId) -> Target {
        Target {
            object,
            pin: None,
            side: None,
            at: None,
        }
    }

    pub(crate) fn row(row: Row) -> Target {
        let t = Target::object(row.object());
        match row {
            Row::Pin { pin, .. } => Target {
                pin: Some(pin),
                ..t
            },
            Row::End { side, .. } => Target {
                side: Some(side),
                ..t
            },
            Row::Object(_) => t,
        }
    }
}

/// What attaching came to.
enum Outcome {
    Done(ObjectId, Vec<Change>),
    /// A grouped pin was meant: one of these.
    Choose(Vec<ObjectId>),
}

/// Whether parts of type `t` are only ever attached to something.
pub(crate) fn only_attached(t: ItemType) -> bool {
    use ItemType::*;
    matches!(
        t,
        CavitySeal | CavityPlug | MultipleSeal | Label | CableTie | UserDefinedAccessory
    )
}

/// Attaches the stored part `n`/`v` to `t`.
fn attach(
    doc: &Document,
    document: ObjectId,
    way: Way,
    (n, v): (&str, &str),
    t: Target,
) -> Result<Outcome, String> {
    let part =
        seized_core::part_reference::stored(doc, n, v).ok_or("The part is not in the project")?;
    let kind = hl::item_type(part).ok_or("The part has no harness type")?;
    let o = doc.get(t.object).ok_or("Nothing there to attach it to")?;
    let one = |(id, c): (ObjectId, Change)| Outcome::Done(id, vec![c]);
    if way == Way::Accessory {
        return ac::attach(doc, document, (t.object, t.pin), n, v, "1").map(one);
    }
    let sort = match kind {
        ItemType::CavitySeal => Kind::Seal,
        ItemType::CavityPlug => Kind::Plug,
        ItemType::WireTerminal => Kind::Terminal,
        ItemType::MultipleSeal => {
            return at::place_multiple_seal(doc, document, t.object, n, v).map(one);
        }
        ItemType::CableTie | ItemType::Label => {
            let at = match t.at {
                Some(at) => at,
                // Chosen without a place on it: its middle.
                None => ti::point_at(doc, o, ti::length(doc, o) / 2.0)
                    .map(|[x, y, z]| v3(x, y, z))
                    .ok_or("Click the path it goes on")?,
            };
            let (id, cs) = ti::place_at(doc, document, part, t.object, at)?;
            return Ok(Outcome::Done(id, cs));
        }
        _ if way == Way::Graphical => {
            let (id, cs) = ac::attach_graphical(doc, document, t.object, part)?;
            return Ok(Outcome::Done(id, cs));
        }
        _ => return ac::attach(doc, document, (t.object, t.pin), n, v, "1").map(one),
    };
    let made = if sort == Kind::Terminal && o.class == hd::PATH_CLASS {
        let near = |side| {
            let end = hpa::end_position(doc, hpa::end(o, side));
            end.zip(t.at)
                .map_or(f64::MAX, |([x, y, z], at)| (v3(x, y, z) - at).length())
        };
        let nearer = || match t.at {
            None => None,
            Some(_) if near(EndSide::A) <= near(EndSide::B) => Some(EndSide::A),
            Some(_) => Some(EndSide::B),
        };
        let side = t.side.or_else(nearer).ok_or("Click an end of the wire")?;
        at::place_terminal_on_end(doc, document, t.object, side, n, v)?
    } else {
        let special = hd::item_type(o).is_some_and(ItemType::is_special_component);
        let pin = t.pin.filter(|_| !(sort == Kind::Plug && special));
        // HWS-014, HWS-015: of a grouped pin, one that is usable.
        if let Some(group) = pin.filter(|p| doc.children(*p).any(|c| c.class == pn::PIN_CLASS)) {
            return match at::usable_pins(doc, document, t.object, group, sort).as_slice() {
                [] => Err("No pin there takes it".into()),
                [p] => {
                    let t = Target { pin: Some(*p), ..t };
                    attach(doc, document, way, (n, v), t)
                }
                all => Ok(Outcome::Choose(all.to_vec())),
            };
        }
        match (sort, pin) {
            (Kind::Terminal, Some(p)) => at::place_terminal_at(doc, document, t.object, p, n, v)?,
            (_, pin) => at::place_on_pin(doc, document, sort, t.object, pin, n, v)?,
        }
    };
    let (id, c) = made;
    let mut cs = vec![c];
    if way == Way::Graphical && sort == Kind::Terminal {
        let mut work = doc.clone();
        apply_raw(&mut work, cs.clone());
        cs.extend(at::switch_visualisation(&work, document, id)?);
    }
    Ok(Outcome::Done(id, cs))
}

impl AppState {
    /// Attach part, Attach graphically and Attach as accessory: on the selected object when
    /// that takes it, and then on what is clicked.
    pub fn start_harness_attach(&mut self, way: Way) -> Result<(), String> {
        self.required_harness_document()?;
        let part = self.store_navigator_part()?;
        if let Some(n) = &mut self.harness_navigator {
            n.armed = false;
        }
        self.harness_command_anew(move |s| s.start_harness_attach(way));
        self.harness_attaching = Some(Attaching {
            way,
            part,
            choose: Vec::new(),
            message: None,
        });
        // The row chosen in the tree says more than its object: a pin, a wire end.
        let row = self.harness_panel.as_ref().and_then(|p| p.tree.chosen);
        let selected = self.selection3d.first().copied();
        if let Some(id) = selected {
            let row = row.filter(|r| r.object() == id).unwrap_or(Row::Object(id));
            // One that does not take it was selected for something else.
            if self.attach_harness_to(Target::row(row)).is_err() {
                self.selection3d.clear();
            }
        }
        Ok(())
    }

    /// The waiting command's part onto `t`.
    pub(crate) fn attach_harness_to(&mut self, t: Target) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let a = self.harness_attaching.clone().ok_or("Nothing to attach")?;
        let doc = self.project_doc()?;
        let part = (a.part.0.as_str(), a.part.1.as_str());
        let mut choose = Vec::new();
        match attach(doc, document, a.way, part, t)? {
            Outcome::Done(id, cs) => {
                self.harness_project_commit("Attach part", cs)?;
                self.record_harness_placement(document, &a.part.0, &a.part.1);
                self.selection3d = vec![id];
            }
            Outcome::Choose(pins) => {
                choose = pins
                    .into_iter()
                    .filter_map(|p| {
                        let name = doc.get(p)?.text(pn::DESIGNATION_KEY).to_string();
                        let t = Target { pin: Some(p), ..t };
                        Some((t, name))
                    })
                    .collect();
            }
        }
        if let Some(a) = &mut self.harness_attaching {
            a.choose = choose;
            a.message = None;
        }
        Ok(())
    }

    /// Takes the 3D view's click while a part is being attached. `true` when taken.
    pub(crate) fn take_harness_attach_click(&mut self) -> bool {
        if self.open_harness_document_id().is_none() || self.harness_attaching.is_none() {
            return false;
        }
        let Some(c) = self.view3d.clicked.take() else {
            return false;
        };
        let r = match self.harness_attach_target(&c) {
            Some(t) => self.attach_harness_to(t),
            None => Err("Nothing there to attach it to".into()),
        };
        if let (Err(e), Some(a)) = (r, &mut self.harness_attaching) {
            a.message = Some(e);
        }
        true
    }

    /// What `c` points at for the part in hand: the pin where that takes it, else the
    /// nearest object of the right sort.
    fn harness_attach_target(&mut self, c: &crate::viewport3d::Click) -> Option<Target> {
        let a = self.harness_attaching.as_ref()?;
        let stored =
            seized_core::part_reference::stored(self.project_doc().ok()?, &a.part.0, &a.part.1)?;
        let kind = hl::item_type(stored);
        let on_path =
            a.way != Way::Accessory && matches!(kind, Some(ItemType::CableTie | ItemType::Label));
        let on_part = a.way != Way::Accessory && kind == Some(ItemType::MultipleSeal)
            || a.way == Way::Graphical && kind != Some(ItemType::WireTerminal);
        if !on_path && !on_part {
            let aids = crate::harness_aim_ui::Aids {
                surface: true,
                free: false,
                key_point: true,
                lock: None,
            };
            if let Some(On::Pin(End::Pin { placement, pin })) =
                self.harness_aim_with(c, None, aids).map(|a| a.on)
            {
                return Some(Target {
                    pin: Some(pin),
                    ..Target::object(placement)
                });
            }
        }
        let under = self.harness_objects_under(c);
        let doc = self.project_doc().ok()?;
        let object = under.into_iter().find(|id| {
            let class = doc.get(*id).map_or("", |o| o.class.as_str());
            if on_path {
                [hd::PATH_CLASS, pr::CLASS].contains(&class)
            } else {
                !on_part || class == hd::PLACEMENT_CLASS
            }
        })?;
        let line = |id| {
            let o = doc.get(id)?;
            Some(if o.class == pr::CLASS {
                pr::covers(o)
                    .iter()
                    .filter_map(|s| {
                        seized_core::harness_course::segment(doc, doc.get(s.organizer)?, s.index)
                    })
                    .flatten()
                    .collect()
            } else {
                seized_core::harness_course::course(doc, o)
            })
        };
        let at = line(object).and_then(|l: Vec<Vec3>| crate::harness_points_ui::nearest_on(&l, c));
        Some(Target {
            at,
            ..Target::object(object)
        })
    }
}

/// The window of the waiting command: the part, what to do, and a grouped pin's pins.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(a) = state.harness_attaching.clone() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut chosen = None;
    egui::Window::new(i.tr("Attach part"))
        .id(egui::Id::unique("harness_attach"))
        .open(&mut open)
        .resizable(false)
        .anchor(egui::Align2::LEFT_BOTTOM, [12.0, -40.0])
        .show(ctx, |ui| {
            ui.strong(&a.part.0);
            if a.choose.is_empty() {
                ui.label(i.tr("Click what it goes on, in the view or in the tree"));
            } else {
                ui.label(i.tr("Choose the pin it goes on"));
                ui.horizontal_wrapped(|ui| {
                    for (t, name) in &a.choose {
                        if ui.button(name).clicked() {
                            chosen = Some(*t);
                        }
                    }
                });
            }
            if let Some(m) = &a.message {
                ui.colored_label(ui.visuals().warn_fg_color, m);
            }
        });
    if let Some(t) = chosen
        && let Err(e) = state.attach_harness_to(t)
        && let Some(a) = &mut state.harness_attaching
    {
        a.message = Some(e);
    }
    if !open {
        state.harness_attaching = None;
    }
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError, KeyScope};
    for (id, name, desc, key, way) in [
        (
            "harness.attach",
            "Attach part",
            "Attach the part chosen in the part navigator to what is clicked: seals and plugs to pins, ties and labels to paths",
            None,
            Way::Own,
        ),
        (
            "harness.attach_graphical",
            "Attach graphically",
            "Attach the wire terminal or accessory chosen in the part navigator with its geometry",
            Some("Ctrl+T"),
            Way::Graphical,
        ),
        (
            "harness.attach_accessory",
            "Attach as accessory",
            "Attach the part chosen in the part navigator to what is clicked for the lists and reports only",
            None,
            Way::Accessory,
        ),
    ] {
        r.register(
            ActionDef {
                shortcut: key,
                ..ActionDef::new(id, name, desc).scope(KeyScope::Harness3d)
            },
            move |s: &mut AppState, _| s.start_harness_attach(way).map_err(ActionError::Failed),
        );
    }
}
