//! Attached parts in the app (T10.47; spec HWS-014 … HWS-016, HWS-018, HPRJ-059): the
//! Auto place attached parts window with its result list, and the document panel's
//! Attached parts section placing the part chosen in the part navigator as a seal, plug or
//! wire terminal on a pin of the selected part (a grouped pin's usable pins only), a
//! multiple seal on it, or a terminal on an end of the selected wire; and Switch
//! visualisation.

use eframe::egui;
use seized_core::harness_attached::{self as at, Kind, Logged, Mode, Options};
use seized_core::harness_doc as hd;
use seized_core::harness_paths::EndSide;
use seized_core::harness_pins as pn;
use seized_core::object::ObjectId;

use crate::harness_library_ui::Ask;
use crate::state::AppState;

/// The Auto place attached parts window: its options and the last result list.
#[derive(Debug, Clone)]
pub struct AutoPlace {
    pub options: Options,
    pub log: Vec<Logged>,
}

impl Default for AutoPlace {
    fn default() -> Self {
        AutoPlace {
            options: Options {
                mode: Mode::Add,
                terminals: true,
                terminals_on_pins: false,
                seals: true,
                plugs: true,
                required_only: false,
                replace: false,
                one_terminal: false,
            },
            log: Vec::new(),
        }
    }
}

impl AppState {
    /// Auto place attached parts (HPRJ-059) in the open document: the chosen parts stored
    /// from the open library, then placed; the result list.
    pub fn auto_place_harness_attached(&mut self, o: Options) -> Result<Vec<Logged>, String> {
        let document = self.required_harness_document()?;
        let (changes, wanted, log) =
            at::auto_place(self.project_doc()?, self.library_doc()?, document, o);
        let stored = seized_core::part_reference::store_parts(
            self.project_doc()?,
            self.library_doc()?,
            &wanted,
        )?;
        let mut all = stored;
        all.extend(changes);
        if !all.is_empty() {
            self.harness_project_commit("Auto place attached parts", all)?;
        }
        Ok(log)
    }

    /// A seal, plug or terminal (the navigator's part) on pin `pin` of `placement`
    /// (HWS-014, HWS-015, HWS-018).
    pub fn attach_harness_part_on_pin(
        &mut self,
        kind: Kind,
        placement: ObjectId,
        pin: ObjectId,
    ) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let (n, v) = self.store_navigator_part()?;
        let doc = self.project_doc()?;
        let (_, c) = if kind == Kind::Terminal {
            at::place_terminal_on_pin(doc, document, placement, pin, &n, &v)?
        } else {
            at::place_on_pin(doc, document, kind, placement, Some(pin), &n, &v)?
        };
        self.harness_project_commit("Attached part", vec![c])
    }

    /// A multiple seal (the navigator's part) on `placement` (HWS-016).
    pub fn attach_harness_multiple_seal(&mut self, placement: ObjectId) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let (n, v) = self.store_navigator_part()?;
        let (_, c) = at::place_multiple_seal(self.project_doc()?, document, placement, &n, &v)?;
        self.harness_project_commit("Multiple seal", vec![c])
    }

    /// A wire terminal (the navigator's part) on end `side` of `wire` (HWS-018).
    pub fn attach_harness_terminal(&mut self, wire: ObjectId, side: EndSide) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let (n, v) = self.store_navigator_part()?;
        let (_, c) = at::place_terminal_on_end(self.project_doc()?, document, wire, side, &n, &v)?;
        self.harness_project_commit("Wire terminal", vec![c])
    }

    /// Switch visualisation (HWS-018).
    pub fn switch_harness_visualisation(&mut self, id: ObjectId) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let cs = at::switch_visualisation(self.project_doc()?, document, id)?;
        self.harness_project_commit("Switch visualisation", cs)
    }
}

/// The Auto place attached parts window (HPRJ-059).
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut w) = state.harness_auto_place.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut start = false;
    egui::Window::new(i.tr("Auto place attached parts"))
        .id(egui::Id::unique("harness_auto_place"))
        .open(&mut open)
        .show(ctx, |ui| {
            let o = &mut w.options;
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut o.terminals, i.tr("Wire terminals"));
                ui.checkbox(&mut o.terminals_on_pins, i.tr("Wire terminals on pins"));
                ui.checkbox(&mut o.seals, i.tr("Cavity seals"));
                ui.checkbox(&mut o.plugs, i.tr("Cavity plugs"));
            });
            ui.horizontal(|ui| {
                for (m, label) in [
                    (Mode::Add, "Add"),
                    (Mode::Remove, "Remove"),
                    (Mode::DeleteRedundant, "Delete redundant objects"),
                ] {
                    ui.radio_value(&mut o.mode, m, i.tr(label));
                }
            });
            ui.add_enabled_ui(o.mode == Mode::Add, |ui| {
                ui.checkbox(&mut o.required_only, i.tr("Place only if required"));
                ui.checkbox(&mut o.replace, i.tr("Replace all while placing"));
                ui.checkbox(
                    &mut o.one_terminal,
                    i.tr("Enforce one wire terminal for multiple wires"),
                );
            });
            start = ui.button(i.tr("Start")).clicked();
            for l in &w.log {
                if l.error {
                    ui.colored_label(ui.visuals().error_fg_color, &l.text);
                } else {
                    ui.label(&l.text);
                }
            }
        });
    if start {
        w.log = match state.auto_place_harness_attached(w.options) {
            Ok(log) => log,
            Err(e) => vec![Logged {
                error: true,
                text: e,
            }],
        };
    }
    if open {
        state.harness_auto_place = Some(w);
    }
}

/// The document panel's Attached parts section (HWS-014 … HWS-016, HWS-018).
pub fn section(state: &AppState, ui: &mut egui::Ui, i: &crate::i18n::I18n, asks: &mut Vec<Ask>) {
    let Ok(doc) = state.project_doc() else { return };
    let Some(document) = state.open_harness_document_id() else {
        return;
    };
    egui::CollapsingHeader::new(i.tr("Attached parts"))
        .id_salt("harness_attached")
        .show(ui, |ui| {
            if ui.button(i.tr("Auto place attached parts")).clicked() {
                asks.push(Box::new(|s: &mut AppState| {
                    s.harness_auto_place.get_or_insert_with(AutoPlace::default);
                    Ok(())
                }));
            }
            let Some(o) = state.selection3d.first().and_then(|id| doc.get(*id)) else {
                return;
            };
            let id = o.id;
            if o.class == hd::PLACEMENT_CLASS {
                let Some(part) = seized_core::part_reference::stored(
                    doc,
                    o.text(hd::PART_KEY),
                    o.text(hd::VARIANT_KEY),
                ) else {
                    return;
                };
                // Each pin: seal, plug or terminal, the navigator's part (a grouped pin's
                // pins as the dialog offers them: wired for seals, empty for plugs).
                egui::Grid::new(("harness_attached_pins", id)).show(ui, |ui| {
                    for pin in pn::pins(doc, part.id) {
                        let q = pin.id;
                        ui.label(pin.text(pn::DESIGNATION_KEY));
                        let group = pin.parent.filter(|g| *g != part.id);
                        for (k, label) in [
                            (Kind::Seal, "Seal"),
                            (Kind::Plug, "Plug"),
                            (Kind::Terminal, "Terminal"),
                        ] {
                            let usable = match group {
                                Some(g) if k != Kind::Terminal => {
                                    at::usable_pins(doc, document, id, g, k).contains(&q)
                                }
                                _ => true,
                            };
                            if ui
                                .add_enabled(usable, egui::Button::new(i.tr(label)))
                                .clicked()
                            {
                                asks.push(Box::new(move |s: &mut AppState| {
                                    s.attach_harness_part_on_pin(k, id, q)
                                }));
                            }
                        }
                        ui.end_row();
                    }
                });
                if ui.button(i.tr("Multiple seal")).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.attach_harness_multiple_seal(id)
                    }));
                }
            }
            if o.class == hd::PATH_CLASS && o.text(hd::PATH_KIND_KEY) == "wire" {
                ui.horizontal(|ui| {
                    for (side, label) in [
                        (EndSide::A, "Terminal at start"),
                        (EndSide::B, "Terminal at end"),
                    ] {
                        if ui.button(i.tr(label)).clicked() {
                            asks.push(Box::new(move |s: &mut AppState| {
                                s.attach_harness_terminal(id, side)
                            }));
                        }
                    }
                });
            }
            // What is attached here, with Switch visualisation.
            for a in at::all(doc, document).into_iter().filter(|a| {
                [at::PLACEMENT_KEY, at::WIRE_KEY]
                    .iter()
                    .any(|k| ObjectId::parse(a.text(k)) == Some(id))
            }) {
                let aid = a.id;
                ui.horizontal(|ui| {
                    ui.label(format!("{} {}", a.text(at::KIND_KEY), a.text(at::PART_KEY)));
                    if ui.small_button(i.tr("Switch visualisation")).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.switch_harness_visualisation(aid)
                        }));
                    }
                });
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wizard_starts_adding_terminals_seals_and_plugs() {
        let w = AutoPlace::default();
        assert_eq!(w.options.mode, Mode::Add);
        assert!(w.options.terminals && w.options.seals && w.options.plugs);
        assert!(!w.options.replace && !w.options.one_terminal);
    }
}
