//! The connections editor, Reconnect and wire end coatings (T10.41; spec HPRJ-073,
//! HPRJ-085): the editor of a placed part with a grouped pin, opened from the document
//! panel for the selected placement; Reconnect takes the selected wire's end, a click on the
//! part it goes to in the 3D view, and that part's pin; a selected wire's ends get their
//! coating in the panel.

use eframe::egui;
use seized_core::harness_cable_place as cp;
use seized_core::harness_connections::{self as hc, Connections, WireEnd};
use seized_core::harness_doc as hd;
use seized_core::harness_paths::{self as hpa, End, EndSide};
use seized_core::object::{Object, ObjectId};

use crate::harness_library_ui::Ask;
use crate::state::AppState;

/// The open connections editor: its host and the pin and wire end chosen.
#[derive(Debug, Clone, Default)]
pub struct Editor {
    pub host: Option<ObjectId>,
    pub pin: Option<ObjectId>,
    pub end: Option<(ObjectId, EndSide)>,
    pub message: Option<String>,
    /// The parts whose turn comes when this one's is over.
    pub after: Vec<ObjectId>,
}

/// Reconnect in progress (HPRJ-073): the wire, the end it leaves, and the part clicked to
/// take it.
#[derive(Debug, Clone, PartialEq)]
pub struct Reconnect {
    pub wire: ObjectId,
    pub from: End,
    pub host: Option<ObjectId>,
}

impl AppState {
    /// The connections of placement `host` in the open document (HPRJ-073).
    pub fn harness_connections(&self, host: ObjectId) -> Result<Connections, String> {
        let document = self.required_harness_document()?;
        hc::connections(self.project_doc()?, document, host)
    }

    /// Add wire (HPRJ-073).
    pub fn connect_harness_wire(
        &mut self,
        wire: ObjectId,
        side: EndSide,
        pin: ObjectId,
    ) -> Result<(), String> {
        let cs = hc::connect(self.project_doc()?, wire, side, pin)?;
        self.harness_project_commit("Add wire", cs)
    }

    /// Remove wire (HPRJ-073).
    pub fn disconnect_harness_wire(&mut self, wire: ObjectId, side: EndSide) -> Result<(), String> {
        let cs = hc::disconnect(self.project_doc()?, wire, side)?;
        self.harness_project_commit("Remove wire", cs)
    }

    /// Add auxiliary pin (HPRJ-073) for unconnected end `side` of `wire`.
    pub fn harness_wire_to_aux_pin(
        &mut self,
        wire: ObjectId,
        side: EndSide,
    ) -> Result<ObjectId, String> {
        let document = self.required_harness_document()?;
        let (id, cs) = hc::to_auxiliary_pin(self.project_doc()?, document, wire, side)?;
        self.harness_project_commit("Add auxiliary pin", cs)?;
        Ok(id)
    }

    /// Reconnect (HPRJ-073): the end of `wire` on `from` to `to`.
    pub fn reconnect_harness_wire(
        &mut self,
        wire: ObjectId,
        from: End,
        to: End,
    ) -> Result<(), String> {
        let cs = hc::reconnect(self.project_doc()?, wire, from, to)?;
        self.harness_project_commit("Reconnect", cs)
    }

    /// Takes the 3D view's click during Reconnect: the placement under it is the part the
    /// wire end goes to. `true` when taken.
    pub fn take_harness_reconnect_click(&mut self) -> bool {
        if self.open_harness_document_id().is_none() || self.harness_reconnect.is_none() {
            return false;
        }
        let Some(c) = self.view3d.clicked.take() else {
            return false;
        };
        let hits = self.harness_objects_under(&c);
        let hit = self.project_doc().ok().and_then(|doc| {
            let part = |id: &ObjectId| doc.get(*id).is_some_and(|o| o.class == hd::PLACEMENT_CLASS);
            hits.into_iter().find(part)
        });
        if let Some(r) = &mut self.harness_reconnect {
            r.host = hit;
        }
        true
    }

    /// The pins of placement `host` a wire end may go to (HPRJ-073): its part's pins and,
    /// with one, its grouped pin; by name.
    pub fn harness_host_pins(&self, host: ObjectId) -> Vec<(ObjectId, String)> {
        let Ok(doc) = self.project_doc() else {
            return Vec::new();
        };
        let Some(h) = doc.get(host) else {
            return Vec::new();
        };
        let Some(part) =
            seized_core::part_reference::stored(doc, h.text(hd::PART_KEY), h.text(hd::VARIANT_KEY))
        else {
            return Vec::new();
        };
        let t = hd::item_type(h).unwrap_or(seized_core::harness_library::ItemType::Connector);
        let pn = seized_core::harness_pins::pins(doc, part.id)
            .into_iter()
            .map(|p| {
                (
                    p.id,
                    seized_core::harness_navigator::placed_pin_name(t, h, p),
                )
            });
        let group = seized_core::harness_pins::container(doc, part.id);
        group
            .map(|g| (g.id, "-".to_string()))
            .into_iter()
            .chain(pn)
            .collect()
    }

    /// Attach (HWS-003): cable `cable`'s end `side` with all its content onto grouped or
    /// connection pin `pin` of `placement`; the connections editor opens to assign the wires
    /// to the virtual pins (Assign wires to pins).
    pub fn attach_harness_cable(
        &mut self,
        cable: ObjectId,
        side: EndSide,
        placement: ObjectId,
        pin: ObjectId,
    ) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let cs = cp::attach(self.project_doc()?, document, cable, side, placement, pin)?;
        self.harness_project_commit("Attach cable", cs)?;
        if self
            .harness_connections(placement)
            .is_ok_and(|c| !c.unconnected.is_empty())
        {
            self.harness_connections_editor = Some(Editor {
                host: Some(placement),
                ..Editor::default()
            });
        }
        Ok(())
    }

    /// Activate wire (HWS-006): latent wire `wire` of a cable, its pins to be chosen in the
    /// connections editor.
    pub fn activate_harness_wire(&mut self, wire: ObjectId) -> Result<(), String> {
        let doc = self.project_doc()?;
        let cs = cp::activate(doc, doc.get(wire).ok_or("No such wire")?)?;
        self.harness_project_commit("Activate wire", cs)?;
        self.assign_harness_pins(wire);
        Ok(())
    }

    /// Deactivate wire (HPRJ-026).
    pub fn deactivate_harness_wire(&mut self, wire: ObjectId) -> Result<(), String> {
        let doc = self.project_doc()?;
        let cs = cp::deactivate(doc, doc.get(wire).ok_or("No such wire")?)?;
        self.harness_project_commit("Deactivate wire", cs)
    }

    /// Connect or Disconnect shield (HPRJ-026) at the ends `sides`.
    pub fn connect_harness_shield(
        &mut self,
        shield: ObjectId,
        sides: &[EndSide],
        on: bool,
    ) -> Result<(), String> {
        let doc = self.project_doc()?;
        let o = doc.get(shield).ok_or("No such shield")?;
        if !on {
            let cs = cp::free(doc, o, sides)?;
            return self.harness_project_commit("Disconnect shield", cs);
        }
        let cs = cp::connect_shield(doc, o, sides)?;
        self.harness_project_commit("Connect shield", cs)?;
        self.assign_harness_pins(shield);
        Ok(())
    }

    /// Opens the connections editor where conductor `id` is on a part but on none of its pins
    /// (HWS-003: Assign wires to pins).
    fn assign_harness_pins(&mut self, id: ObjectId) {
        let Some(o) = self.project_doc().ok().and_then(|d| d.get(id)) else {
            return;
        };
        let on = [EndSide::A, EndSide::B].map(|s| hpa::end(o, s));
        let host = on.into_iter().find_map(|e| match e {
            End::Pin { placement, .. } => self
                .harness_connections(placement)
                .is_ok_and(|c| c.unconnected.iter().any(|w| w.wire == id))
                .then_some(placement),
            _ => None,
        });
        if host.is_some() {
            self.harness_connections_editor = Some(Editor {
                host,
                ..Editor::default()
            });
        }
    }

    /// Assign wires to pins (HWS-003) for every part cable `cable` has wires on without a
    /// pin of their own, one after the other.
    pub(crate) fn assign_harness_cable(&mut self, cable: ObjectId) {
        let (Ok(doc), Some(document)) = (self.project_doc(), self.open_harness_document_id())
        else {
            return;
        };
        let mut after = seized_core::harness_levels::to_assign(doc, document, cable);
        if !after.is_empty() {
            self.harness_connections_editor = Some(Editor {
                host: Some(after.remove(0)),
                after,
                ..Editor::default()
            });
        }
    }

    /// The placements of the open document with a grouped or connection pin: where a cable
    /// end attaches, with that pin.
    pub fn harness_attach_targets(&self) -> Vec<(ObjectId, ObjectId, String)> {
        let (Ok(doc), Some(document)) = (self.project_doc(), self.open_harness_document_id())
        else {
            return Vec::new();
        };
        doc.children(document)
            .filter(|o| o.class == hd::PLACEMENT_CLASS)
            .filter_map(|o| {
                let part = seized_core::part_reference::stored(
                    doc,
                    o.text(hd::PART_KEY),
                    o.text(hd::VARIANT_KEY),
                )?;
                let pin = seized_core::harness_pins::top_pins(doc, part.id)
                    .into_iter()
                    .find(|p| {
                        let k = seized_core::harness_pins::kind(p);
                        k.is_container() || k == seized_core::harness_pins::PinKind::Connection
                    })?;
                Some((o.id, pin.id, o.text(hd::NAME_KEY).to_string()))
            })
            .collect()
    }

    /// Sets or takes off the coating of end `side` of wire `wire` (HPRJ-085).
    pub fn set_harness_coating(
        &mut self,
        wire: ObjectId,
        side: EndSide,
        coating: Option<(f64, &str)>,
    ) -> Result<(), String> {
        let doc = self.project_doc()?;
        let o = doc.get(wire).ok_or("No such wire")?;
        let cs = hc::set_coating(doc, o, side, coating)?;
        self.harness_project_commit("Coating", cs)
    }
}

fn end_label(e: &WireEnd) -> String {
    let d = e.diameter.map(|d| format!("{d:.2}")).unwrap_or_default();
    format!("{}  {}  {d}  {}", e.name, e.color, e.opposite)
}

/// The connections editor window (HPRJ-073).
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut ed) = state.harness_connections_editor.take() else {
        return;
    };
    let Some(host) = ed.host else { return };
    let i = state.i18n.clone();
    let mut open = true;
    let mut asks: Vec<Ask> = Vec::new();
    let c = state.harness_connections(host);
    let name = state
        .project_doc()
        .ok()
        .and_then(|d| d.get(host))
        .map(|o| o.text(hd::NAME_KEY).to_string())
        .unwrap_or_default();
    egui::Window::new(format!("{} {name}", i.tr("Connections")))
        .id(egui::Id::unique("harness_connections_editor"))
        .open(&mut open)
        .default_width(420.0)
        .show(ctx, |ui| {
            let c = match &c {
                Ok(c) => c,
                Err(e) => {
                    ui.label(e);
                    return;
                }
            };
            ui.strong(i.tr("Unconnected wires"));
            for e in &c.unconnected {
                let key = (e.wire, e.side);
                let r = ui.selectable_label(ed.end == Some(key), end_label(e));
                if r.clicked() {
                    ed.end = Some(key);
                }
                if r.double_clicked()
                    && let Some(pin) = ed.pin
                {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.connect_harness_wire(key.0, key.1, pin)
                    }));
                }
            }
            ui.separator();
            ui.strong(i.tr("Pins"));
            egui::Grid::new("harness_connections_pins")
                .striped(true)
                .show(ui, |ui| {
                    for h in ["Pin", "Color", "Wires"] {
                        ui.strong(i.tr(h));
                    }
                    ui.end_row();
                    for p in &c.pins {
                        if ui
                            .selectable_label(ed.pin == Some(p.pin), &p.name)
                            .clicked()
                        {
                            ed.pin = Some(p.pin);
                        }
                        ui.label(&p.color);
                        let names: Vec<&str> = p.wires.iter().map(|w| w.name.as_str()).collect();
                        ui.label(names.join("; "));
                        ui.end_row();
                    }
                });
            // The chosen pin's wires: name, colour, diameter, opposite pin.
            if let Some(p) = ed.pin.and_then(|id| c.pins.iter().find(|p| p.pin == id)) {
                ui.separator();
                for e in &p.wires {
                    let key = (e.wire, e.side);
                    let r = ui.selectable_label(ed.end == Some(key), end_label(e));
                    if r.clicked() {
                        ed.end = Some(key);
                    }
                    if r.double_clicked() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.disconnect_harness_wire(key.0, key.1)
                        }));
                    }
                }
            }
            ui.horizontal(|ui| {
                let chosen_unconnected = ed
                    .end
                    .filter(|k| c.unconnected.iter().any(|e| (e.wire, e.side) == *k));
                if ui
                    .add_enabled(
                        chosen_unconnected.is_some() && ed.pin.is_some(),
                        egui::Button::new(i.tr("Add wire")),
                    )
                    .clicked()
                    && let (Some(k), Some(pin)) = (chosen_unconnected, ed.pin)
                {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.connect_harness_wire(k.0, k.1, pin)
                    }));
                }
                let chosen_connected = ed.end.filter(|k| {
                    c.pins
                        .iter()
                        .any(|p| p.wires.iter().any(|e| (e.wire, e.side) == *k))
                });
                if ui
                    .add_enabled(
                        chosen_connected.is_some(),
                        egui::Button::new(i.tr("Remove wire")),
                    )
                    .clicked()
                    && let Some(k) = chosen_connected
                {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.disconnect_harness_wire(k.0, k.1)
                    }));
                }
                if ui
                    .add_enabled(
                        chosen_unconnected.is_some(),
                        egui::Button::new(i.tr("Add auxiliary pin")),
                    )
                    .clicked()
                    && let Some(k) = chosen_unconnected
                {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.harness_wire_to_aux_pin(k.0, k.1).map(drop)
                    }));
                }
            });
            if let Some(m) = &ed.message {
                ui.colored_label(ui.visuals().warn_fg_color, m);
            }
        });
    ed.message = None;
    for a in asks {
        if let Err(e) = a(state) {
            ed.message = Some(e);
        }
    }
    if open {
        state.harness_connections_editor = Some(ed);
    } else if !ed.after.is_empty() {
        state.harness_connections_editor = Some(Editor {
            host: Some(ed.after.remove(0)),
            after: ed.after,
            ..Editor::default()
        });
    }
}

/// Connect and Disconnect for end `side` of conductive shield `o` (HPRT-021): with a grouped
/// pin, onto one of its virtual pins and back off it.
fn shield_end(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    o: &Object,
    side: EndSide,
    asks: &mut Vec<Ask>,
) {
    let End::Pin { placement, pin } = hpa::end(o, side) else {
        return;
    };
    let Ok(c) = state.harness_connections(placement) else {
        return;
    };
    let id = o.id;
    ui.horizontal(|ui| {
        ui.label(match side {
            EndSide::A => i.tr("Start"),
            EndSide::B => i.tr("End"),
        });
        if let Some(p) = c.pins.iter().find(|p| p.pin == pin) {
            ui.label(&p.name);
            if ui.button(i.tr("Disconnect")).clicked() {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.disconnect_harness_wire(id, side)
                }));
            }
        } else {
            ui.menu_button(i.tr("Connect"), |ui| {
                for p in &c.pins {
                    if ui.button(&p.name).clicked() {
                        let pin = p.pin;
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.connect_harness_wire(id, side, pin)
                        }));
                        ui.close();
                    }
                }
            });
        }
    });
}

/// The document panel's connections section (HPRJ-073, HPRJ-085): the Connections button
/// for a selected placement with a grouped pin, Reconnect for a selected wire, and the
/// wire's end coatings.
pub fn section(state: &AppState, ui: &mut egui::Ui, i: &crate::i18n::I18n, asks: &mut Vec<Ask>) {
    let Ok(doc) = state.project_doc() else { return };
    let Some(o) = state.selection3d.first().and_then(|id| doc.get(*id)) else {
        return;
    };
    let id = o.id;
    if o.class == hd::PLACEMENT_CLASS {
        if state.harness_connections(id).is_ok() && ui.button(i.tr("Connections")).clicked() {
            asks.push(Box::new(move |s: &mut AppState| {
                s.harness_connections_editor = Some(Editor {
                    host: Some(id),
                    ..Editor::default()
                });
                Ok(())
            }));
        }
        return;
    }
    // HWS-003: a cable's ends attach with its whole content to a grouped pin.
    if o.class == hd::PATH_CLASS && cp::cable_of(o) == Some(id) {
        let targets = state.harness_attach_targets();
        egui::CollapsingHeader::new(i.tr("Cable ends"))
            .id_salt(("harness_cable_ends", id))
            .show(ui, |ui| {
                for side in [EndSide::A, EndSide::B] {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(match side {
                            EndSide::A => i.tr("Attach start"),
                            EndSide::B => i.tr("Attach end"),
                        });
                        for (placement, pin, name) in &targets {
                            let (placement, pin) = (*placement, *pin);
                            if ui.button(name).clicked() {
                                asks.push(Box::new(move |s: &mut AppState| {
                                    s.attach_harness_cable(id, side, placement, pin)
                                }));
                            }
                        }
                    });
                }
            });
        return;
    }
    if o.class != hd::PATH_CLASS || !cp::conductor(doc, o) {
        return;
    }
    let shield = cp::shield(doc, o).is_some();
    // HWS-006: a latent wire of an empty cable is activated first.
    if cp::latent(o) {
        if ui.button(i.tr("Activate wire")).clicked() {
            asks.push(Box::new(move |s: &mut AppState| {
                s.activate_harness_wire(id)
            }));
        }
        return;
    }
    let title = if shield {
        i.tr("Shield ends")
    } else {
        i.tr("Wire ends")
    };
    egui::CollapsingHeader::new(title)
        .id_salt(("harness_wire_ends", id))
        .show(ui, |ui| {
            if shield {
                for side in [EndSide::A, EndSide::B] {
                    shield_end(state, ui, i, o, side, asks);
                }
            }
            // Reconnect: the end to free, then a pin in the 3D view.
            ui.horizontal(|ui| {
                ui.label(i.tr("Reconnect"));
                for side in [EndSide::A, EndSide::B] {
                    let e = hpa::end(o, side);
                    let label = match side {
                        EndSide::A => i.tr("Start"),
                        EndSide::B => i.tr("End"),
                    };
                    let on = state
                        .harness_reconnect
                        .as_ref()
                        .is_some_and(|r| r.wire == id && r.from == e);
                    if ui
                        .selectable_label(on, label)
                        .on_hover_text(i.tr("Then click the new pin's part and choose the pin"))
                        .clicked()
                    {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.harness_reconnect = Some(Reconnect {
                                wire: id,
                                from: e,
                                host: None,
                            });
                            Ok(())
                        }));
                    }
                }
            });
            // The clicked part's pins: one takes the end.
            if let Some(r) = state.harness_reconnect.as_ref().filter(|r| r.wire == id) {
                match r.host {
                    None => {
                        ui.label(i.tr("Click the part the end goes to"));
                    }
                    Some(host) => {
                        ui.horizontal_wrapped(|ui| {
                            for (pin, name) in state.harness_host_pins(host) {
                                if ui.button(name).clicked() {
                                    let from = r.from;
                                    asks.push(Box::new(move |s: &mut AppState| {
                                        s.harness_reconnect = None;
                                        s.reconnect_harness_wire(
                                            id,
                                            from,
                                            End::Pin {
                                                placement: host,
                                                pin,
                                            },
                                        )
                                    }));
                                }
                            }
                        });
                    }
                }
                if ui.button(i.tr("Cancel")).clicked() {
                    asks.push(Box::new(|s: &mut AppState| {
                        s.harness_reconnect = None;
                        Ok(())
                    }));
                }
            }
            // HPRJ-085: each end's coating; a shield has none.
            for side in [EndSide::A, EndSide::B].into_iter().filter(|_| !shield) {
                let salt = egui::Id::unique(("harness_coating", id, side == EndSide::A));
                let current = hc::coating(o, side);
                let mut draft: (bool, String, String) = ui
                    .data_mut(|d| d.get_temp(salt))
                    .unwrap_or_else(|| match &current {
                        Some((l, m)) => (true, format!("{l}"), m.clone()),
                        None => (false, String::new(), String::new()),
                    });
                ui.horizontal(|ui| {
                    ui.label(match side {
                        EndSide::A => i.tr("Start"),
                        EndSide::B => i.tr("End"),
                    });
                    ui.checkbox(&mut draft.0, i.tr("Coating"));
                    ui.add_enabled(
                        draft.0,
                        egui::TextEdit::singleline(&mut draft.1).desired_width(40.0),
                    )
                    .on_hover_text(i.tr("Coating length"));
                    ui.add_enabled(
                        draft.0,
                        egui::TextEdit::singleline(&mut draft.2).desired_width(80.0),
                    )
                    .on_hover_text(i.tr("Coating material"));
                    if ui.button(i.tr("Set")).clicked() {
                        let d = draft.clone();
                        asks.push(Box::new(move |s: &mut AppState| {
                            if !d.0 {
                                return s.set_harness_coating(id, side, None);
                            }
                            let l: f64 =
                                d.1.trim()
                                    .replace(',', ".")
                                    .parse()
                                    .map_err(|_| "Enter the coating length in mm".to_string())?;
                            s.set_harness_coating(id, side, Some((l, &d.2)))
                        }));
                    }
                });
                ui.data_mut(|d| d.insert_temp(salt, draft));
            }
        });
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use crate::harness_place_ui::{Source, tests::library_connector};
    use seized_core::harness_navigator::At;
    use seized_core::harness_paths::{Draft, PathKind};
    use seized_core::harness_project as hpj;

    #[test]
    fn a_wire_end_connected_in_the_editor_and_reconnected_by_a_click() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let lib = s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        s.create_harness_project(
            &tmp.path().join("work"),
            "Car",
            &["A".to_string()],
            Some(&lib.display().to_string()),
            hpj::Flavour::Harness,
        )
        .unwrap();
        // C-1 has a grouped pin with pins 1 and 2.
        library_connector(&mut s, "C-1");
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        let x1 = s
            .place_harness_part(ws, Source::Library, "C-1", "", At::Free([0.0; 3]))
            .unwrap();
        let x2 = s
            .place_harness_part(ws, Source::Library, "C-1", "", At::Free([300.0, 0.0, 0.0]))
            .unwrap();
        let pins = s.harness_host_pins(x1);
        let (group, p1, p2) = (pins[0].0, pins[1].0, pins[2].0);
        let x2_pins = s.harness_host_pins(x2);
        // A wire from X2's pin 1 to X1's grouped pin: unconnected at X1.
        let mut d = Draft::new(
            PathKind::Wire,
            seized_geom::harness_path::Interpolation::Spline,
        );
        d.start = Some(End::Pin {
            placement: x2,
            pin: x2_pins[1].0,
        });
        let at_group = End::Pin {
            placement: x1,
            pin: group,
        };
        let doc = &s.session().unwrap().doc;
        let (w, cs) = hpa::finish(doc, ws, &d, at_group, None).unwrap();
        s.harness_project_commit("wire", cs).unwrap();
        assert_eq!(s.harness_connections(x1).unwrap().unconnected.len(), 1);
        s.connect_harness_wire(w, EndSide::B, p1).unwrap();
        let c = s.harness_connections(x1).unwrap();
        assert!(c.unconnected.is_empty() && c.pins[0].wires.len() == 1);
        // HPRJ-073 AC: Reconnect the end from pin 1: a click on X1, then pin 2.
        s.harness_reconnect = Some(Reconnect {
            wire: w,
            from: End::Pin {
                placement: x1,
                pin: p1,
            },
            host: None,
        });
        s.view3d.clicked = Some(crate::viewport3d::Click {
            origin: seized_geom::view3d::v3(0.0, 0.0, 100.0),
            dir: seized_geom::view3d::v3(0.0, 0.0, -1.0),
            ctrl: false,
            alt: false,
            shift: false,
            screen: egui::Pos2::ZERO,
        });
        assert!(s.take_harness_reconnect_click());
        assert_eq!(s.harness_reconnect.as_ref().unwrap().host, Some(x1));
        s.reconnect_harness_wire(
            w,
            End::Pin {
                placement: x1,
                pin: p1,
            },
            End::Pin {
                placement: x1,
                pin: p2,
            },
        )
        .unwrap();
        let c = s.harness_connections(x1).unwrap();
        assert!(c.pins[0].wires.is_empty());
        assert_eq!(c.pins[1].wires[0].opposite, "X2:1");
        // The end has no stripping length: no coating.
        assert!(
            s.set_harness_coating(w, EndSide::B, Some((1.0, "Tin")))
                .is_err()
        );
    }

    /// Cable `number` of type `kind` in the open library: a jacket holding `wires`, in a
    /// twisted group of the name `twisted` if given.
    pub(crate) fn library_cable(
        s: &mut AppState,
        kind: seized_core::harness_library::ItemType,
        number: &str,
        twisted: Option<&str>,
        wires: &[&str],
    ) {
        use seized_core::harness_cable::{self as hcab, Node};
        use seized_core::harness_library as hl;
        use seized_core::harness_part as hp;
        let l = s.harness_library.as_mut().unwrap();
        let cats = hl::categories(&l.db.session.doc);
        let cats = hl::add_category(&cats, &[], number, kind).unwrap();
        let c = seized_core::command::Change::set(
            l.db.root,
            hl::CATEGORIES_KEY,
            seized_core::value::Value::Text(hl::categories_text(&cats)),
        );
        l.db.session.commit("cats", vec![c]).unwrap();
        let data = hp::NewItem {
            number: number.into(),
            category: number.into(),
            ..hp::NewItem::default()
        };
        let (cab, c) = hp::new_item(&l.db.session.doc, l.db.root, kind, &data).unwrap();
        l.db.session.commit("cable", vec![c]).unwrap();
        let mut add = |parent, node, name: &str| {
            let (id, c) = hcab::add_node(&l.db.session.doc, cab, parent, node, name).unwrap();
            l.db.session.commit("node", vec![c]).unwrap();
            id
        };
        let mut holder = add(cab, Node::Insulator, "Jacket");
        if let Some(t) = twisted {
            holder = add(holder, Node::Twisted, t);
        }
        for w in wires {
            add(holder, Node::Wire, w);
        }
    }

    #[test]
    fn a_cable_placed_attached_to_a_grouped_pin_and_its_wires_assigned() {
        use seized_core::harness_library::ItemType;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let lib = s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        s.create_harness_project(
            &tmp.path().join("work"),
            "Car",
            &["A".to_string()],
            Some(&lib.display().to_string()),
            hpj::Flavour::Harness,
        )
        .unwrap();
        library_connector(&mut s, "C-1");
        library_cable(&mut s, ItemType::Cable, "CAB", None, &["a", "b"]);
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        let x1 = s
            .place_harness_part(ws, Source::Library, "C-1", "", At::Free([300.0, 0.0, 0.0]))
            .unwrap();
        // HWS-003: placed by drawing, the cable part chosen.
        s.start_harness_path(PathKind::Cable).unwrap();
        s.harness_drawing.as_mut().unwrap().part = ("CAB".into(), String::new());
        s.harness_path_point([0.0; 3]).unwrap();
        s.harness_path_point([300.0, 0.0, 0.0]).unwrap();
        let cable = s.finish_harness_path(None).unwrap();
        // Its wires' turn comes; they are left for now.
        assert!(s.harness_drawing.take().unwrap().levels.is_some());
        let doc = &s.session().unwrap().doc;
        let content = cp::content(doc, ws, cable);
        assert_eq!(content.len(), 2);
        // Attached to X1's grouped pin: the editor opens to assign the wires.
        let targets = s.harness_attach_targets();
        let (placement, group, _) = targets.iter().find(|t| t.0 == x1).cloned().unwrap();
        s.attach_harness_cable(cable, EndSide::B, placement, group)
            .unwrap();
        assert_eq!(
            s.harness_connections_editor.as_ref().unwrap().host,
            Some(x1)
        );
        let c = s.harness_connections(x1).unwrap();
        assert_eq!(c.unconnected.len(), 2);
        let (w, pin) = (c.unconnected[0].wire, c.pins[0].pin);
        s.connect_harness_wire(w, EndSide::B, pin).unwrap();
        assert_eq!(s.harness_connections(x1).unwrap().unconnected.len(), 1);
        // HWS-006: an empty cable's wires are latent until activated.
        s.start_harness_path(PathKind::Cable).unwrap();
        let d = s.harness_drawing.as_mut().unwrap();
        d.part = ("CAB".into(), String::new());
        d.empty = true;
        s.harness_path_point([0.0, 50.0, 0.0]).unwrap();
        s.harness_path_point([300.0, 50.0, 0.0]).unwrap();
        let empty = s.finish_harness_path(None).unwrap();
        let doc = &s.session().unwrap().doc;
        let latent = cp::content(doc, ws, empty)[0].id;
        assert!(cp::latent(doc.get(latent).unwrap()));
        s.activate_harness_wire(latent).unwrap();
        let doc = &s.session().unwrap().doc;
        assert!(!cp::latent(doc.get(latent).unwrap()));
    }
}
