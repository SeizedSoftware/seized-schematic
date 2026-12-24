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
use seized_core::object::{Document, Object, ObjectId};
use seized_core::parts::NUMBER_KEY;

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
                graphical: false,
                cable_units: false,
            },
            log: Vec::new(),
        }
    }
}

impl AutoPlace {
    /// Set to place what the parts require (HWS-039).
    pub fn required() -> AutoPlace {
        let mut w = AutoPlace::default();
        w.options.required_only = true;
        w.options.terminals_on_pins = true;
        w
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

    /// Save log file (HPRJ-059): what the result list says, errors marked.
    fn save_harness_attached_log(&self, log: &[Logged]) -> Result<(), String> {
        let kind = crate::picker::FileKind::Log;
        let Some(to) = self
            .picker
            .save_file(&self.projects_dir, "attached-parts.log", kind)
        else {
            return Ok(());
        };
        let text: String = log
            .iter()
            .map(|l| format!("{}{}\n", if l.error { "ERROR " } else { "" }, l.text))
            .collect();
        std::fs::write(&to, text).map_err(|e| format!("{}: {e}", to.display()))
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

    /// Crimp applicator `number` for the placed terminal `terminal` (HPRT-034).
    pub fn choose_harness_applicator(
        &mut self,
        terminal: ObjectId,
        number: &str,
    ) -> Result<(), String> {
        let doc = self.project_doc()?;
        let t = doc.get(terminal).ok_or("No such terminal")?;
        let c = at::choose_applicator(doc, t, number)?;
        self.harness_project_commit("Crimp applicator", vec![c])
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
    let (mut start, mut save, mut finish) = (false, false, false);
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
                ui.checkbox(&mut o.graphical, i.tr("Place wire terminals graphically"));
                ui.checkbox(&mut o.cable_units, i.tr("Propagate cable unit assignment"));
            });
            ui.horizontal(|ui| {
                start = ui.button(i.tr("Start")).clicked();
                let log = egui::Button::new(i.tr("Save log file"));
                save = ui.add_enabled(!w.log.is_empty(), log).clicked();
                finish = ui.button(i.tr("Finish")).clicked();
            });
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
    if save && let Err(e) = state.save_harness_attached_log(&w.log) {
        w.log.push(Logged {
            error: true,
            text: e,
        });
    }
    if open && !finish {
        state.harness_auto_place = Some(w);
    }
}

/// The crimp applicator of placed terminal `t`, chosen from its part's list (HPRT-034).
fn applicator_row(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    doc: &Document,
    t: &Object,
    asks: &mut Vec<Ask>,
) {
    let offered = at::applicators(doc, t);
    let Some(now) = at::applicator(doc, t) else {
        return;
    };
    let (id, now) = (t.id, now.text(NUMBER_KEY));
    egui::ComboBox::new(("harness_applicator", id), i.tr("Crimp applicator"))
        .selected_text(now)
        .show_ui(ui, |ui| {
            for a in offered {
                let number = a.text(NUMBER_KEY);
                if ui.selectable_label(number == now, number).clicked() && number != now {
                    let number = number.to_string();
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.choose_harness_applicator(id, &number)
                    }));
                }
            }
        });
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
                asks.push(Box::new(move |s: &mut AppState| {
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
            // A terminal standing free, or an attached one shown as an object.
            applicator_row(ui, i, doc, o, asks);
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
                applicator_row(ui, i, doc, a, asks);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::{Checked, test_state};
    use egui_kittest::{Harness, kittest::Queryable as _};

    #[test]
    fn the_wizard_starts_adding_terminals_seals_and_plugs() {
        let w = AutoPlace::default();
        assert_eq!(w.options.mode, Mode::Add);
        assert!(w.options.terminals && w.options.seals && w.options.plugs);
        assert!(!w.options.replace && !w.options.one_terminal);
    }

    /// The three sections of the 3D document's panel for what is attached to the selection.
    fn sections(s: Checked) -> Harness<'static, Checked> {
        let mut h = Harness::builder().with_size([600.0, 900.0]).build_ui_state(
            |ui: &mut egui::Ui, s: &mut Checked| {
                let i = s.i18n.clone();
                let mut asks: Vec<Ask> = Vec::new();
                crate::harness_connections_ui::section(s, ui, &i, &mut asks);
                crate::harness_accessories_ui::section(s, ui, &i, &mut asks);
                section(s, ui, &i, &mut asks);
                for a in asks {
                    a(s).unwrap();
                }
            },
            s,
        );
        h.run();
        h
    }

    fn click(h: &mut Harness<'_, Checked>, label: &str) {
        h.get_by_label(label).click();
        h.run();
    }

    #[test]
    fn labels_applicators_and_shields_are_worked_with_in_the_panel() {
        use seized_core::harness_cable as hc;
        use seized_core::harness_library::{self as hl, ItemType};
        use seized_core::harness_project as hpj;
        use seized_core::value::Value;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_project(
            &tmp.path().join("work"),
            "Car",
            &["A".to_string()],
            None,
            hpj::Flavour::Harness,
        )
        .unwrap();
        s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        // Parts for the project: a connector, a shielded cable, a label, and a terminal two
        // applicators suit.
        let mut lib = Document::new();
        let mut add = |parent: Option<ObjectId>, class: &str, props: &[(&str, Value)]| {
            let mut o = Object::new(class);
            o.parent = parent;
            for (k, v) in props {
                o.props.insert_raw(k, 0, v.clone());
            }
            let id = o.id;
            lib.insert(o);
            id
        };
        let text = |t: &str| Value::Text(t.into());
        let mut part = |number: &str, t: ItemType, key: &str, value: &str| {
            let props = [
                (NUMBER_KEY, text(number)),
                (hl::TYPE_KEY, text(t.key())),
                (key, text(value)),
            ];
            add(None, seized_core::parts::CLASS, &props)
        };
        let name_of = seized_core::harness_special::LABEL_TEXT_KEY;
        part("L", ItemType::Label, name_of, "Cable $NAME$");
        part("T", ItemType::WireTerminal, hc::APPLICATORS_KEY, "A1\nA2");
        for a in ["A1", "A2"] {
            part(a, ItemType::CrimpApplicator, hc::TOOL_OPTIONS_KEY, a);
        }
        let connector = part("C", ItemType::Connector, "part.note", "");
        let cable = part("CAB", ItemType::Cable, "part.note", "");
        let group = add(
            Some(connector),
            pn::PIN_CLASS,
            &[(pn::PIN_KIND_KEY, text("grouped"))],
        );
        add(
            Some(group),
            pn::PIN_CLASS,
            &[(pn::DESIGNATION_KEY, text("7"))],
        );
        let node = |kind: hc::Node, name: &str| {
            [
                (hc::NODE_KIND_KEY, text(kind.key())),
                (hc::NODE_NAME_KEY, text(name)),
                (hc::NODE_CONDUCTIVE_KEY, Value::Bool(true)),
            ]
        };
        let jacket = add(
            Some(cable),
            hc::NODE_CLASS,
            &node(hc::Node::Insulator, "Jacket"),
        );
        let shield = add(
            Some(jacket),
            hc::NODE_CLASS,
            &node(hc::Node::Shield, "Braid"),
        );
        add(Some(shield), hc::NODE_CLASS, &node(hc::Node::Wire, "a"));
        let wanted = ["L", "T", "C", "CAB"].map(|n| (n.to_string(), String::new()));
        let doc = s.project_doc().unwrap();
        let stored = seized_core::part_reference::store_parts(doc, &lib, &wanted).unwrap();
        s.harness_project_commit("parts", stored).unwrap();
        let doc = s.project_doc().unwrap();
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        let at = [300.0, 0.0, 0.0];
        let (x1, c) = hd::new_placement(ws, "C", "", ItemType::Connector, "X1", at);
        s.harness_project_commit("connector", vec![c]).unwrap();
        s.start_harness_path(seized_core::harness_paths::PathKind::Cable)
            .unwrap();
        s.harness_drawing.as_mut().unwrap().part = ("CAB".into(), String::new());
        s.harness_path_point([0.0; 3]).unwrap();
        s.harness_path_point(at).unwrap();
        let cable = s.finish_harness_path(None).unwrap();
        let (_, group, _) = s.harness_attach_targets()[0].clone();
        s.attach_harness_cable(cable, EndSide::B, x1, group)
            .unwrap();
        let doc = s.project_doc().unwrap();
        let path = |name: &str| {
            seized_core::harness_cable_place::content(doc, ws, cable)
                .into_iter()
                .find(|o| o.text(hd::NAME_KEY) == name)
                .unwrap()
                .id
        };
        let (braid, wire) = (path("Braid"), path("a"));
        let (terminal, c) = at::place_terminal_on_end(doc, ws, wire, EndSide::B, "T", "").unwrap();
        let label = seized_core::part_reference::stored(doc, "L", "").unwrap();
        let (label, placed) = seized_core::harness_ties::place(doc, ws, label, wire, 50.0).unwrap();
        s.harness_project_commit("terminal", vec![c]).unwrap();
        s.harness_project_commit("label", placed).unwrap();

        // HPRT-021: the shield's end goes onto a pin and off it again.
        s.selection3d = vec![braid];
        let mut h = sections(s);
        click(&mut h, "Shield ends");
        let waiting =
            |h: &Harness<'_, Checked>| h.state().harness_connections(x1).unwrap().unconnected.len();
        assert_eq!(waiting(&h), 2);
        click(&mut h, "Connect");
        click(&mut h, "7");
        assert_eq!(waiting(&h), 1);
        click(&mut h, "Disconnect");
        assert_eq!(waiting(&h), 2);
        // HPRT-034: another applicator for the terminal on the wire.
        h.state_mut().selection3d = vec![wire];
        h.run();
        click(&mut h, "Attached parts");
        click(&mut h, "Crimp applicator");
        click(&mut h, "A2");
        let doc = h.state().project_doc().unwrap();
        let chosen = at::applicator(doc, doc.get(terminal).unwrap()).unwrap();
        assert_eq!(chosen.text(NUMBER_KEY), "A2");
        // HPRT-032: the label says what it reads there.
        h.state_mut().selection3d = vec![label];
        h.run();
        click(&mut h, "Ties, labels and accessories");
        h.get_by_label("Cable a");
        h.get_by_label("Object name");
    }
}
