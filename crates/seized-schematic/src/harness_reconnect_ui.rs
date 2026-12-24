//! Reconnect (T14.23; spec HPRJ-073): click a wire or ribbon cable, the pin or object its end
//! leaves, and the one it goes to; again for the next until Esc.

use eframe::egui;
use seized_core::harness_connections as hc;
use seized_core::harness_doc as hd;
use seized_core::harness_paths::{self as hpa, End};
use seized_core::object::{Document, ObjectId};

use crate::harness_aim_ui::{Aids, On};
use crate::state::AppState;
use crate::viewport3d::Click;

/// Reconnect in progress: what is chosen so far.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reconnect {
    pub path: Option<ObjectId>,
    /// The end it leaves.
    pub from: Option<End>,
    /// The part it goes to, where one of several pins is still to be chosen.
    pub host: Option<ObjectId>,
    pub message: Option<String>,
}

/// The placement or auxiliary pin `e` is on.
fn object(e: End) -> Option<ObjectId> {
    match e {
        End::Pin { placement, .. } => Some(placement),
        End::Aux(id) => Some(id),
        End::Free(_) => None,
    }
}

impl AppState {
    /// Starts Reconnect; a selected wire or ribbon cable is the one.
    pub fn start_harness_reconnect(&mut self) -> Result<(), String> {
        self.required_harness_document()?;
        self.harness_command_anew(move |s| s.start_harness_reconnect());
        let doc = self.project_doc()?;
        let movable = |id: &&ObjectId| doc.get(**id).is_some_and(|o| hc::reconnects(doc, o));
        self.harness_reconnect = Some(Reconnect {
            path: self.selection3d.iter().find(movable).copied(),
            ..Default::default()
        });
        Ok(())
    }

    /// Reconnect: the end of `path` on `from` to `to`; the command waits for the next one.
    pub fn reconnect_harness_wire(
        &mut self,
        path: ObjectId,
        from: End,
        to: End,
    ) -> Result<(), String> {
        let cs = hc::reconnect(self.project_doc()?, path, from, to)?;
        self.harness_project_commit("Reconnect", cs)?;
        self.selection3d = vec![path];
        if self.harness_reconnect.is_some() {
            self.harness_reconnect = Some(Reconnect::default());
        }
        Ok(())
    }

    /// The end of what is reconnected goes to `to`, from a click in the view or in the tree.
    pub(crate) fn harness_reconnect_to(&mut self, to: End) -> Result<(), String> {
        let r = self.harness_reconnect.clone().unwrap_or_default();
        let path = r.path.ok_or("Click the wire or ribbon cable first")?;
        let Some(from) = r.from else {
            return self.harness_reconnect_from(object(to).into_iter().collect());
        };
        self.reconnect_harness_wire(path, from, to)
    }

    /// The first of `under` that an end is on is what it leaves.
    fn harness_reconnect_from(&mut self, under: Vec<ObjectId>) -> Result<(), String> {
        let doc = self.project_doc()?;
        let r = self.harness_reconnect.clone().unwrap_or_default();
        let o = r.path.and_then(|p| doc.get(p)).ok_or("No such wire")?;
        let ends = hpa::ENDS.map(|s| hpa::end(o, s));
        let from = under
            .iter()
            .find_map(|id| ends.into_iter().find(|e| object(*e) == Some(*id)))
            .ok_or("Click a part the wire ends on")?;
        if let Some(r) = &mut self.harness_reconnect {
            r.from = Some(from);
        }
        Ok(())
    }

    /// Takes the 3D view's click during Reconnect. `true` when taken.
    pub(crate) fn take_harness_reconnect_click(&mut self) -> bool {
        if self.open_harness_document_id().is_none() || self.harness_reconnect.is_none() {
            return false;
        }
        let Some(c) = self.view3d.clicked.take() else {
            return false;
        };
        let result = self.harness_reconnect_click(&c);
        if let Some(r) = &mut self.harness_reconnect {
            r.message = result.err();
        }
        true
    }

    fn harness_reconnect_click(&mut self, c: &Click) -> Result<(), String> {
        let r = self.harness_reconnect.clone().unwrap_or_default();
        let aids = Aids {
            surface: false,
            free: false,
            key_point: false,
            lock: None,
        };
        // An auxiliary pin and a pin away from its part's faces are only aimed at.
        let aimed = match self.harness_aim_with(c, None, aids).map(|a| a.on) {
            Some(On::Pin(e)) => Some(e),
            _ => None,
        };
        let mut under = self.harness_objects_under(c);
        let doc = self.project_doc()?;
        if r.path.is_none() {
            let movable = |id: &ObjectId| doc.get(*id).is_some_and(|o| hc::reconnects(doc, o));
            let path = under.into_iter().find(movable);
            let path = path.ok_or("Click a wire or a ribbon cable")?;
            self.selection3d = vec![path];
            if let Some(r) = &mut self.harness_reconnect {
                r.path = Some(path);
            }
            return Ok(());
        }
        under.splice(0..0, aimed.and_then(object));
        if r.from.is_none() {
            return self.harness_reconnect_from(under);
        }
        if let Some(to @ End::Aux(_)) = aimed {
            return self.harness_reconnect_to(to);
        }
        let part = |id: &ObjectId| doc.get(*id).is_some_and(|o| o.class == hd::PLACEMENT_CLASS);
        let host = under.into_iter().find(part);
        let host = host.ok_or("Click the part or pin it goes to")?;
        // With one pin only there is nothing to ask.
        if let [(pin, _)] = self.harness_host_pins(host)[..] {
            return self.harness_reconnect_to(End::Pin {
                placement: host,
                pin,
            });
        }
        if let Some(r) = &mut self.harness_reconnect {
            r.host = Some(host);
        }
        Ok(())
    }

    /// The pins of placement `host` the reconnected end may go to, by name: a ribbon cable's
    /// goes to its grouped pin only.
    pub fn harness_host_pins(&self, host: ObjectId) -> Vec<(ObjectId, String)> {
        let Ok(doc) = self.project_doc() else {
            return Vec::new();
        };
        let path = self.harness_reconnect.as_ref().and_then(|r| r.path);
        let ribbon = path
            .and_then(|p| doc.get(p))
            .is_some_and(|o| seized_core::harness_ribbon::ribbon(doc, o).is_some());
        host_pins(doc, host, ribbon)
    }
}

fn host_pins(doc: &Document, host: ObjectId, ribbon: bool) -> Vec<(ObjectId, String)> {
    let Some(h) = doc.get(host) else {
        return Vec::new();
    };
    let part =
        seized_core::part_reference::stored(doc, h.text(hd::PART_KEY), h.text(hd::VARIANT_KEY));
    let Some(part) = part else {
        return Vec::new();
    };
    let t = hd::item_type(h).unwrap_or(seized_core::harness_library::ItemType::Connector);
    let name = seized_core::harness_navigator::placed_pin_name;
    let group = seized_core::harness_pins::container(doc, part.id);
    let pins = seized_core::harness_pins::pins(doc, part.id);
    group
        .map(|g| (g.id, "-".to_string()))
        .into_iter()
        .chain(
            pins.into_iter()
                .filter(|_| !ribbon)
                .map(|p| (p.id, name(t, h, p))),
        )
        .collect()
}

/// What Reconnect asks for.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(r) = state.harness_reconnect.clone() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut chosen = None;
    egui::Window::new(i.tr("Reconnect"))
        .id(egui::Id::unique("harness_reconnect"))
        .open(&mut open)
        .resizable(false)
        .anchor(egui::Align2::LEFT_BOTTOM, [12.0, -40.0])
        .show(ctx, |ui| {
            ui.label(i.tr(match (r.path, r.from, r.host) {
                (None, ..) => "Click a wire or a ribbon cable",
                (_, None, _) => "Click the pin or part its end leaves",
                (_, _, None) => "Click the part or pin it goes to",
                _ => "Choose the pin it goes to",
            }));
            if let Some(host) = r.host {
                ui.horizontal_wrapped(|ui| {
                    for (pin, name) in state.harness_host_pins(host) {
                        if ui.button(name).clicked() {
                            chosen = Some(End::Pin {
                                placement: host,
                                pin,
                            });
                        }
                    }
                });
            }
            if let Some(m) = &r.message {
                ui.colored_label(ui.visuals().warn_fg_color, m);
            }
        });
    if let Some(to) = chosen
        && let Err(e) = state.harness_reconnect_to(to)
        && let Some(r) = &mut state.harness_reconnect
    {
        r.message = Some(e);
    }
    if !open {
        state.harness_reconnect = None;
    }
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError, KeyScope};
    r.register(
        ActionDef::new(
            "harness.reconnect",
            "Reconnect",
            "Move the end of a wire or ribbon cable from one pin to another",
        )
        .scope(KeyScope::View3d),
        |s: &mut AppState, _| s.start_harness_reconnect().map_err(ActionError::Failed),
    );
}
