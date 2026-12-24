//! The part editor's cable, wire terminal and crimp applicator sections (T10.18; spec
//! HPRT-021, HPRT-034, HPRT-035): the cable content tree with Add per node kind and each
//! node's properties, Auto compute of the outside diameter and the cable ratings; the wire
//! terminal's ranges with the outside diameter disabled without insulation crimp required,
//! its mechanical data and its crimp applicators in priority order; the crimp applicator's
//! data.

use eframe::egui;
use seized_core::command::Change;
use seized_core::harness_cable::{self as hc, Node};
use seized_core::harness_cable_map as cm;
use seized_core::harness_library::{self as hl, ItemType};
use seized_core::object::ObjectId;
use seized_core::value::Value;

use crate::harness_chooser_ui::{Chooser, Purpose};
use crate::harness_library_ui::{Ask, LibraryWindow};
use crate::state::AppState;
use crate::widgets::text_field;

impl AppState {
    /// Adds a node of `kind` under `parent` of cable `cable` (HPRT-021).
    pub fn add_cable_node(
        &mut self,
        cable: ObjectId,
        parent: ObjectId,
        kind: Node,
        name: &str,
    ) -> Result<ObjectId, String> {
        let (id, mut c) = hc::add_node(self.library_doc()?, cable, parent, kind, name)?;
        if let Change::Insert(o) = &mut c {
            for (key, v) in seized_core::harness_prefs::cable_node(&self.settings, kind) {
                o.props.insert_raw(key, 0, v);
            }
        }
        self.library_commit("Add cable content", vec![c])?;
        Ok(id)
    }

    /// Moves a node among its siblings (HPRT-021).
    pub fn move_cable_node(&mut self, id: ObjectId, delta: isize) -> Result<(), String> {
        let c = hc::move_node(self.library_doc()?, id, delta);
        self.library_commit("Cable content", c)
    }

    /// Puts a node into another one, or at the cable's root (HPRT-021).
    pub fn nest_cable_node(&mut self, id: ObjectId, parent: ObjectId) -> Result<(), String> {
        let c = hc::nest_node(self.library_doc()?, id, parent)?;
        self.library_commit("Cable content", c)
    }

    /// The object cable `cable` carries at end `side` (HPRT-022): a part's number and
    /// variant, or none.
    pub fn set_cable_end(
        &mut self,
        cable: ObjectId,
        side: seized_core::harness_paths::EndSide,
        object: Option<(&str, &str)>,
    ) -> Result<(), String> {
        let cs = seized_core::harness_cable_map::set_end(self.library_doc()?, cable, side, object)?;
        self.library_commit("Carried object", cs)
    }

    /// Maps wire node `node` of cable `cable` at end `side` to pin `pin` (HPRT-022).
    pub fn set_cable_pin(
        &mut self,
        cable: ObjectId,
        node: ObjectId,
        side: seized_core::harness_paths::EndSide,
        pin: Option<String>,
    ) -> Result<(), String> {
        let cs = seized_core::harness_cable_map::set_pin(
            self.library_doc()?,
            cable,
            node,
            side,
            pin.as_deref(),
        )?;
        self.library_commit("Wire to pin", cs)
    }

    /// Auto compute (HPRT-021).
    pub fn auto_cable_diameter(&mut self, cable: ObjectId) -> Result<(), String> {
        let c = hc::set_auto_diameter(self.library_doc()?, cable)?;
        self.library_commit("Outside diameter", vec![c])
    }

    /// Sets `key` of library object `id` (a part or a cable node) from text.
    pub fn set_library_text(&mut self, id: ObjectId, key: &str, text: &str) -> Result<(), String> {
        let o = self.library_doc()?.get(id).ok_or("No such object")?;
        let def = seized_core::props::PropertyRegistry::shared()
            .get(&o.class, key)
            .ok_or_else(|| format!("{key} is no property of {}", o.class))?;
        let value = seized_core::props::parse_typed(def, text, o.get(key), &self.library_format())
            .map_err(|e| format!("{}: {e}", def.name))?;
        let name = def.name.clone();
        self.library_commit(
            &name,
            vec![Change::SetProp {
                id,
                key: key.to_string(),
                slot: 0,
                value,
            }],
        )
    }

    pub fn add_terminal_applicator(
        &mut self,
        terminal: ObjectId,
        number: &str,
    ) -> Result<(), String> {
        let doc = self.library_doc()?;
        let t = doc.get(terminal).ok_or("No such wire terminal")?;
        let c = hc::add_applicator(doc, t, number)?;
        self.library_commit("Crimp applicator", vec![c])
    }

    /// Takes applicator `number` off the terminal's list (HPRT-034).
    pub fn remove_terminal_applicator(
        &mut self,
        terminal: ObjectId,
        number: &str,
    ) -> Result<(), String> {
        let doc = self.library_doc()?;
        let t = doc.get(terminal).ok_or("No such wire terminal")?;
        let c = hc::remove_applicator(t, number);
        self.library_commit("Crimp applicator", vec![c])
    }

    pub fn move_terminal_applicator(
        &mut self,
        terminal: ObjectId,
        number: &str,
        delta: isize,
    ) -> Result<(), String> {
        let doc = self.library_doc()?;
        let t = doc.get(terminal).ok_or("No such wire terminal")?;
        match hc::move_applicator(t, number, delta) {
            Some(c) => self.library_commit("Crimp applicator order", vec![c]),
            None => Ok(()),
        }
    }
}

/// A text field committing `key` of `id` when it loses focus; disabled when not `enabled`.
fn field(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    (id, key, label): (ObjectId, &'static str, &str),
    enabled: bool,
    ask: &mut Option<Ask>,
) {
    let Ok(doc) = state.library_doc() else { return };
    let Some(o) = doc.get(id) else { return };
    let fmt = state.library_format();
    let shown = o.get(key).map(|v| v.display(&fmt)).unwrap_or_default();
    ui.label(i.tr(label));
    let mem_id = egui::Id::unique(("library_field", id, key));
    let mut t = ui
        .ctx()
        .data_mut(|d| d.get_temp::<String>(mem_id))
        .unwrap_or_else(|| shown.clone());
    let r = ui.add_enabled(enabled, text_field(&mut t, 90.0));
    let r = crate::harness_library_ui::unit_tip(state, r, key).accessible_name(i.tr(label));
    if r.changed() {
        ui.ctx().data_mut(|d| d.insert_temp(mem_id, t.clone()));
    }
    if r.lost_focus() {
        ui.ctx().data_mut(|d| d.remove::<String>(mem_id));
        if t != shown {
            *ask = Some(Box::new(move |s: &mut AppState| {
                s.set_library_text(id, key, &t)
            }));
        }
    }
    ui.end_row();
}

fn check(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    (id, key, label): (ObjectId, &'static str, &str),
    default: bool,
    ask: &mut Option<Ask>,
) {
    let Ok(doc) = state.library_doc() else { return };
    let Some(o) = doc.get(id) else { return };
    let mut v = o.get(key).and_then(Value::as_bool).unwrap_or(default);
    ui.label(i.tr(label));
    if ui
        .checkbox(&mut v, "")
        .accessible_name(i.tr(label))
        .changed()
    {
        let t = v.to_string();
        *ask = Some(Box::new(move |s: &mut AppState| {
            s.set_library_text(id, key, &t)
        }));
    }
    ui.end_row();
}

/// One node of the content tree with its properties and Add for its children.
fn node_ui(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    cable: ObjectId,
    id: ObjectId,
    ask: &mut Option<Ask>,
) {
    let Ok(doc) = state.library_doc() else { return };
    let Some(o) = doc.get(id) else { return };
    let Some(kind) = hc::node_kind(o) else { return };
    let title = format!("{} {}", i.tr(kind.label()), o.text(hc::NODE_NAME_KEY));
    let header = egui::CollapsingHeader::new(title)
        .id_salt(("cable_node", id))
        .default_open(true)
        .show(ui, |ui| {
            egui::Grid::new(("cable_node_props", id)).show(ui, |ui| {
                for key in kind.keys() {
                    let label = match *key {
                        hc::NODE_NAME_KEY => "Name",
                        hc::NODE_COLOR_KEY => "Color",
                        hc::NODE_STRIPE_KEY => "Stripe color",
                        hc::NODE_PRODUCT_COLOR_KEY => "Product color",
                        hc::NODE_IMPRINT_KEY => "Imprint",
                        hc::NODE_MATERIAL_KEY => "Material",
                        hc::NODE_SECTION_KEY => "Cross-section",
                        hc::NODE_STRANDS_KEY => "Wire strands",
                        hc::NODE_RESISTIVITY_KEY => "Resistivity",
                        hc::NODE_MAX_CURRENT_KEY => "Max. current",
                        hc::NODE_MAX_VOLTAGE_KEY => "Max. voltage",
                        hc::NODE_BENDING_KEY => "Min. bending radius factor",
                        hc::NODE_DIAMETER_KEY => "Outside diameter",
                        hc::NODE_THICKNESS_KEY => "Thickness",
                        hc::NODE_TWIST_KEY => "Twist factor",
                        hc::NODE_INSULATION_KEY => "Insulation",
                        _ => "Conductive",
                    };
                    match *key {
                        hc::NODE_INSULATION_KEY | hc::NODE_CONDUCTIVE_KEY => {
                            check(
                                state,
                                ui,
                                i,
                                (id, key, label),
                                *key == hc::NODE_INSULATION_KEY,
                                ask,
                            );
                        }
                        // A wire's diameter is entered only when insulated (HPRT-021); a
                        // shield's cross-section only when conductive.
                        hc::NODE_DIAMETER_KEY => {
                            let on = o.get(hc::NODE_INSULATION_KEY).and_then(Value::as_bool)
                                != Some(false);
                            field(state, ui, i, (id, key, label), on, ask);
                        }
                        hc::NODE_SECTION_KEY if kind == Node::Shield => {
                            let on = o.get(hc::NODE_CONDUCTIVE_KEY).and_then(Value::as_bool)
                                == Some(true);
                            field(state, ui, i, (id, key, label), on, ask);
                        }
                        k => field(state, ui, i, (id, k, label), true, ask),
                    }
                }
            });
            if let Some(d) = hc::node_diameter(doc, o) {
                ui.weak(format!("{} {d:.2} mm", i.tr("Diameter:")));
            }
            add_buttons(ui, i, cable, id, Some(kind), ask);
            for c in hc::children(doc, id) {
                node_ui(state, ui, i, cable, c.id, ask);
            }
            ui.horizontal(|ui| {
                for (label, d) in [("Up", -1), ("Down", 1)] {
                    if ui.small_button(i.tr(label)).clicked() {
                        *ask = Some(Box::new(move |s: &mut AppState| s.move_cable_node(id, d)));
                    }
                }
                if ui.small_button(i.tr("Remove")).clicked() {
                    *ask = Some(Box::new(move |s: &mut AppState| s.remove_harness_child(id)));
                }
            });
        });
    // A node dragged onto another's title goes into it.
    let title = header
        .header_response
        .interact(egui::Sense::click_and_drag());
    title.dnd_set_drag_payload(DraggedNode(id));
    if let Some(n) = crate::widgets::dropped::<DraggedNode>(&title)
        && n.0 != id
    {
        let n = n.0;
        *ask = Some(Box::new(move |s: &mut AppState| s.nest_cable_node(n, id)));
    }
}

/// A cable node being dragged.
#[derive(Debug, Clone, Copy)]
struct DraggedNode(ObjectId);

/// Add buttons for the kinds that may nest under `parent_kind` (HPRT-021).
fn add_buttons(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    cable: ObjectId,
    parent: ObjectId,
    parent_kind: Option<Node>,
    ask: &mut Option<Ask>,
) {
    ui.horizontal_wrapped(|ui| {
        for k in Node::ALL
            .into_iter()
            .filter(|k| hc::may_nest(parent_kind, *k))
        {
            if ui.small_button(format!("+ {}", i.tr(k.label()))).clicked() {
                *ask = Some(Box::new(move |s: &mut AppState| {
                    s.add_cable_node(cable, parent, k, "").map(drop)
                }));
            }
        }
    });
}

/// The cable's carried objects and wire-to-pin table (HPRT-022).
fn mapping_ui(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    w: &mut LibraryWindow,
    part: ObjectId,
    ask: &mut Option<Ask>,
) {
    use seized_core::harness_paths::EndSide;
    let Ok(doc) = state.library_doc() else { return };
    let Some(o) = doc.get(part) else { return };
    ui.separator();
    ui.strong(i.tr("Connectable objects"));
    let ends: Vec<(EndSide, Option<(String, String)>)> = [EndSide::A, EndSide::B]
        .into_iter()
        .map(|s| (s, cm::end_object(o, s)))
        .collect();
    for (side, obj) in &ends {
        let side = *side;
        let shown = obj.as_ref().map_or(String::new(), |(n, v)| {
            if v.is_empty() {
                n.clone()
            } else {
                format!("{n}/{v}")
            }
        });
        ui.horizontal(|ui| {
            ui.label(i.tr(if side == EndSide::A { "End A" } else { "End B" }));
            ui.label(if shown.is_empty() {
                i.tr("none")
            } else {
                shown.as_str()
            });
            if ui.button(i.tr("Choose…")).clicked() {
                w.chooser = Some(Chooser::new(Purpose::CableEnd(part, side)));
            }
            if obj.is_some() && ui.button(i.tr("Remove")).clicked() {
                *ask = Some(Box::new(move |s: &mut AppState| {
                    s.set_cable_end(part, side, None)
                }));
            }
        });
    }
    if ends.iter().all(|(_, o)| o.is_none()) {
        return;
    }
    // Each wire: the pin at each end, or unconnected there.
    let rows = cm::mapping(doc, part);
    let pins_of = |obj: &Option<(String, String)>| -> Vec<String> {
        obj.as_ref()
            .and_then(|(n, v)| seized_core::parts::find(doc, n, v))
            .map(|p| {
                seized_core::harness_pins::pins(doc, p.id)
                    .iter()
                    .map(|q| {
                        q.text(seized_core::harness_pins::DESIGNATION_KEY)
                            .to_string()
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    egui::Grid::new(("cable_mapping", part))
        .striped(true)
        .show(ui, |ui| {
            ui.strong(i.tr("Wire"));
            for (side, obj) in &ends {
                if obj.is_some() {
                    ui.strong(i.tr(if *side == EndSide::A {
                        "End A"
                    } else {
                        "End B"
                    }));
                }
            }
            ui.end_row();
            for wire in hc::wires(doc, part) {
                let node = wire.id;
                ui.label(wire.text(hc::NODE_NAME_KEY));
                for (side, obj) in &ends {
                    if obj.is_none() {
                        continue;
                    }
                    let side = *side;
                    let current = rows
                        .iter()
                        .find(|(n, s, _)| *n == node && *s == side)
                        .and_then(|(_, _, p)| p.clone());
                    let none = i.tr("Unconnected").to_string();
                    egui::ComboBox::from_id_salt(("cable_pin", node, side.index()))
                        .selected_text(current.clone().unwrap_or_else(|| none.clone()))
                        .show_ui(ui, |ui| {
                            if ui.selectable_label(current.is_none(), &none).clicked() {
                                *ask = Some(Box::new(move |s: &mut AppState| {
                                    s.set_cable_pin(part, node, side, None)
                                }));
                            }
                            for d in pins_of(obj) {
                                let on = current.as_deref() == Some(d.as_str());
                                if ui.selectable_label(on, &d).clicked() {
                                    *ask = Some(Box::new(move |s: &mut AppState| {
                                        s.set_cable_pin(part, node, side, Some(d))
                                    }));
                                }
                            }
                        })
                        .response
                        .accessible_name(i.tr("Pin designation"));
                }
                ui.end_row();
            }
        });
}

/// The sections of part `part` by its type.
pub fn sections(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    w: &mut LibraryWindow,
    part: ObjectId,
    ask: &mut Option<Ask>,
) {
    let Ok(doc) = state.library_doc() else { return };
    let Some(o) = doc.get(part) else { return };
    match hl::item_type(o) {
        Some(ItemType::Cable | ItemType::PrefabricatedCable | ItemType::RibbonCable) => {
            egui::CollapsingHeader::new(i.tr("Cable"))
                .default_open(true)
                .show(ui, |ui| {
                    egui::Grid::new(("cable_props", part)).show(ui, |ui| {
                        field(
                            state,
                            ui,
                            i,
                            (
                                part,
                                seized_core::harness_pins::OUTSIDE_DIAMETER_KEY,
                                "Outside diameter",
                            ),
                            true,
                            ask,
                        );
                        for (k, l) in [
                            (hc::BENDING_FACTOR_KEY, "Min. bending radius factor"),
                            (hc::MAX_VOLTAGE_KEY, "Max. voltage"),
                            (hc::MAX_LINE_VOLTAGE_KEY, "Max. line voltage"),
                            (hc::FIXED_LENGTH_KEY, "Fixed length"),
                            (hc::ELECTRICAL_CLASS_KEY, "Electrical class"),
                        ] {
                            field(state, ui, i, (part, k, l), true, ask);
                        }
                    });
                    if ui
                        .button(i.tr("Auto compute"))
                        .on_hover_text(i.tr("The outside diameter from the cable's content"))
                        .clicked()
                    {
                        *ask = Some(Box::new(move |s: &mut AppState| {
                            s.auto_cable_diameter(part)
                        }));
                    }
                    ui.separator();
                    ui.strong(i.tr("Content"));
                    add_buttons(ui, i, part, part, None, ask);
                    for c in hc::children(doc, part) {
                        node_ui(state, ui, i, part, c.id, ask);
                    }
                    // HPRT-024: a ribbon cable's size and supplied lengths.
                    if hl::item_type(o) == Some(ItemType::RibbonCable) {
                        ui.separator();
                        egui::Grid::new(("ribbon_props", part)).show(ui, |ui| {
                            for (k, l) in [(cm::WIDTH_KEY, "Width"), (cm::HEIGHT_KEY, "Height")] {
                                field(state, ui, i, (part, k, l), true, ask);
                            }
                            check(
                                state,
                                ui,
                                i,
                                (part, cm::LENGTHS_ONLY_KEY, "Fixed lengths only"),
                                false,
                                ask,
                            );
                            field(
                                state,
                                ui,
                                i,
                                (part, cm::LENGTHS_KEY, "Supplied lengths"),
                                o.get(cm::LENGTHS_ONLY_KEY).and_then(Value::as_bool) == Some(true),
                                ask,
                            );
                        });
                    }
                    mapping_ui(state, ui, i, w, part, ask);
                });
        }
        Some(ItemType::WireTerminal) => {
            egui::CollapsingHeader::new(i.tr("Wire terminal"))
                .default_open(true)
                .show(ui, |ui| {
                    let od = hc::diameter_applies(o);
                    egui::Grid::new(("terminal_props", part)).show(ui, |ui| {
                        for (key, label) in [
                            (hc::SECTION_MIN_KEY, "Cross-section from"),
                            (hc::SECTION_MAX_KEY, "Cross-section to"),
                        ] {
                            field(state, ui, i, (part, key, label), true, ask);
                        }
                        let crimp = (part, hc::INSULATION_CRIMP_KEY, "Insulation crimp required");
                        check(state, ui, i, crimp, true, ask);
                        // HPRT-034: without insulation crimp the outside diameter does not
                        // count.
                        for (key, label, on) in [
                            ("part.outside_diameter_min", "Outside diameter from", od),
                            ("part.outside_diameter_max", "Outside diameter to", od),
                            ("part.harness_extra_length", "Fixed extra length", true),
                            ("part.harness_stripping_length", "Stripping length", true),
                            (hc::BASE_MATERIAL_KEY, "Base material", true),
                            ("part.harness_coating", "Coating", true),
                            (hc::PULL_OFF_KEY, "Pull-off force", true),
                        ] {
                            field(state, ui, i, (part, key, label), on, ask);
                        }
                        let protection = (part, hc::PROTECTION_KEY, "With protection");
                        check(state, ui, i, protection, false, ask);
                    });
                    for p in hc::terminal_problems(o) {
                        ui.colored_label(ui.visuals().warn_fg_color, i.tr(&p));
                    }
                    ui.strong(i.tr("Crimp applicators"));
                    for a in hc::applicators(doc, o) {
                        let n = seized_core::parts::Part(a).number().to_string();
                        ui.horizontal(|ui| {
                            let row = ui.selectable_label(
                                w.extras.applicator.as_deref() == Some(n.as_str()),
                                &n,
                            );
                            if row.clicked() || row.secondary_clicked() {
                                w.extras.applicator = Some(n.clone());
                            }
                            // HPRT-034: removed by the Delete key or the context menu.
                            let mut remove = w.extras.applicator.as_deref() == Some(n.as_str())
                                && !ui.ctx().egui_wants_keyboard_input()
                                && ui.input(|k| k.key_pressed(egui::Key::Delete));
                            row.context_menu(|ui| {
                                if ui.button(i.tr("Delete")).clicked() {
                                    remove = true;
                                    ui.close();
                                }
                            });
                            if remove {
                                let n = n.clone();
                                *ask = Some(Box::new(move |s: &mut AppState| {
                                    s.remove_terminal_applicator(part, &n)
                                }));
                            }
                            for (label, d) in [("Up", -1), ("Down", 1)] {
                                if ui.small_button(i.tr(label)).clicked() {
                                    let n = n.clone();
                                    *ask = Some(Box::new(move |s: &mut AppState| {
                                        s.move_terminal_applicator(part, &n, d)
                                    }));
                                }
                            }
                        });
                    }
                    if crate::widgets::add_button(ui, i.tr("Add…"), true) {
                        w.chooser = Some(Chooser::new(Purpose::Applicator(part)));
                    }
                });
        }
        Some(ItemType::CrimpApplicator) => {
            egui::CollapsingHeader::new(i.tr("Crimp applicator"))
                .default_open(true)
                .show(ui, |ui| {
                    egui::Grid::new(("applicator_props", part)).show(ui, |ui| {
                        for (key, label) in [
                            (hc::APPLICATOR_ID_KEY, "Applicator ID"),
                            (hc::TOOL_OPTIONS_KEY, "Tool options"),
                            (hc::CRIMP_FORCE_KEY, "Crimp force"),
                        ] {
                            field(state, ui, i, (part, key, label), true, ask);
                        }
                    });
                });
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_part as hp;

    #[test]
    fn a_cable_built_and_measured_from_the_app() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        s.harness_window = Some(LibraryWindow::default());
        let data = |n: &str, c: &str| hp::NewItem {
            number: n.into(),
            category: c.into(),
            ..hp::NewItem::default()
        };
        let cable = s
            .create_harness_item(ItemType::Cable, &data("CAB-1", "Cables"))
            .unwrap();
        assert!(s.add_cable_node(cable, cable, Node::Wire, "W").is_err());
        let ins = s
            .add_cable_node(cable, cable, Node::Insulator, "J")
            .unwrap();
        let tw = s.add_cable_node(cable, ins, Node::Twisted, "P").unwrap();
        for n in ["1", "2"] {
            let w = s.add_cable_node(cable, tw, Node::Wire, n).unwrap();
            s.set_library_text(w, hc::NODE_DIAMETER_KEY, "1.5 mm")
                .unwrap();
        }
        s.auto_cable_diameter(cable).unwrap();
        let doc = s.library_doc().unwrap();
        let od = seized_core::harness_pins::outside_diameter(doc.get(cable).unwrap()).unwrap();
        assert!((od - 3.0).abs() < 1e-9, "{od}");
        // A terminal with its applicator.
        let t = s
            .create_harness_item(ItemType::WireTerminal, &data("T-1", "Terminals"))
            .unwrap();
        s.create_harness_item(ItemType::CrimpApplicator, &data("AP-1", "Applicators"))
            .unwrap();
        s.add_terminal_applicator(t, "AP-1").unwrap();
        let doc = s.library_doc().unwrap();
        assert_eq!(hc::applicators(doc, doc.get(t).unwrap()).len(), 1);
        s.set_library_text(t, hc::INSULATION_CRIMP_KEY, "false")
            .unwrap();
        let doc = s.library_doc().unwrap();
        assert!(!hc::diameter_applies(doc.get(t).unwrap()));
    }

    #[test]
    fn a_prefabricated_cable_mapped_placed_with_its_connectors_and_deleted_whole() {
        use seized_core::harness_navigator::At;
        use seized_core::harness_paths::{EndSide, PathKind};
        use seized_core::harness_project as hpj;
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
        crate::harness_place_ui::tests::library_connector(&mut s, "C-1");
        // HPRT-023: a prefabricated cable is made with its fixed length.
        let cable = s
            .create_harness_item(
                ItemType::PrefabricatedCable,
                &hp::NewItem {
                    number: "PF-1".into(),
                    category: "Prefabricated".into(),
                    starters: crate::harness_library_ui::starters(
                        "400 mm",
                        "",
                        ItemType::PrefabricatedCable,
                    )
                    .unwrap(),
                    ..hp::NewItem::default()
                },
            )
            .unwrap();
        let ins = s
            .add_cable_node(cable, cable, Node::Insulator, "J")
            .unwrap();
        let mut wires = Vec::new();
        for n in ["a", "b"] {
            wires.push(s.add_cable_node(cable, ins, Node::Wire, n).unwrap());
        }
        // HPRT-022: C-1 at both ends, a on pin 1 and b on pin 2.
        assert!(
            s.set_cable_end(cable, EndSide::A, Some(("NOPE", "")))
                .is_err()
        );
        for side in [EndSide::A, EndSide::B] {
            s.set_cable_end(cable, side, Some(("C-1", ""))).unwrap();
            for (w, pin) in wires.iter().zip(["1", "2"]) {
                s.set_cable_pin(cable, *w, side, Some(pin.into())).unwrap();
            }
        }
        // Without its fixed length the cable is refused.
        assert!(s.set_library_text(cable, hc::FIXED_LENGTH_KEY, "").is_err());
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        // HWS-004: drawn, it comes with both connectors, its wires on their pins.
        s.start_harness_path(PathKind::Cable).unwrap();
        s.harness_drawing.as_mut().unwrap().part = ("PF-1".into(), String::new());
        s.harness_path_point([0.0; 3]).unwrap();
        s.harness_path_point([400.0, 0.0, 0.0]).unwrap();
        let placed = s.finish_harness_path(None).unwrap();
        let doc = &s.session().unwrap().doc;
        let parts: Vec<_> = doc
            .children(ws)
            .filter(|o| o.class == seized_core::harness_doc::PLACEMENT_CLASS)
            .map(|o| o.id)
            .collect();
        assert_eq!(parts.len(), 2);
        for w in seized_core::harness_cable_place::content(doc, ws, placed) {
            assert_eq!(seized_core::harness_paths::connected_pins(doc, w).len(), 2);
        }
        // Another connector of its own stays when the cable goes as a whole.
        let other = s
            .place_harness_part(
                ws,
                crate::harness_place_ui::Source::Library,
                "C-1",
                "",
                At::Free([0.0, 300.0, 0.0]),
            )
            .unwrap();
        s.selection3d = vec![parts[0]];
        s.delete_harness_selection().unwrap();
        let doc = &s.session().unwrap().doc;
        assert!(doc.get(placed).is_none());
        assert_eq!(
            doc.children(ws)
                .filter(|o| o.class == seized_core::harness_doc::PLACEMENT_CLASS)
                .map(|o| o.id)
                .collect::<Vec<_>>(),
            vec![other]
        );
        // The second connector first, then the other with a click and no points between.
        s.start_harness_path(PathKind::Cable).unwrap();
        let d = s.harness_drawing.as_mut().unwrap();
        d.part = ("PF-1".into(), String::new());
        d.second_first = true;
        s.harness_path_point([0.0, 600.0, 0.0]).unwrap();
        s.harness_drawing.as_mut().unwrap().last = true;
        s.harness_path_point([400.0, 600.0, 0.0]).unwrap();
        assert!(s.harness_drawing.is_none(), "every wire is mapped");
        let doc = &s.session().unwrap().doc;
        let cable = doc.get(s.selection3d[0]).unwrap();
        let start = |side| {
            let e = seized_core::harness_paths::end(cable, side);
            seized_core::harness_paths::end_position(doc, e).unwrap()[0]
        };
        assert_eq!((start(EndSide::A), start(EndSide::B)), (400.0, 0.0));
        // HWS-005: a cable runs through an inline ribbon grouped pin, it does not end there.
        let l = s.harness_library.as_mut().unwrap();
        let data = hp::NewItem {
            number: "R-1".into(),
            category: "Connectors".into(),
            ..hp::NewItem::default()
        };
        let (doc, root) = (&l.db.session.doc, l.db.root);
        let (part, c) = hp::new_item(doc, root, ItemType::Connector, &data).unwrap();
        l.db.session.commit("new", vec![c]).unwrap();
        let inline = Some(([10.0, 1.0, 5.0], true));
        let (_, g) = seized_core::harness_pins::add_group(&l.db.session.doc, part, inline).unwrap();
        l.db.session.commit("group", g).unwrap();
        let p = seized_core::harness_pins::add_table_pins(&l.db.session.doc, part, 2).unwrap();
        l.db.session.commit("pins", p).unwrap();
        let from = crate::harness_place_ui::Source::Library;
        let at = At::Free([0.0, 900.0, 0.0]);
        let other = s.place_harness_part(ws, from, "R-1", "", at).unwrap();
        let doc = &s.session().unwrap().doc;
        let o = doc.get(other).unwrap();
        let part = seized_core::part_reference::stored(doc, "R-1", "").unwrap();
        let pin = seized_core::harness_pins::top_pins(doc, part.id)[0].id;
        let through = seized_core::harness_paths::pin_position(doc, o, doc.get(pin).unwrap());
        s.start_harness_path(PathKind::Cable).unwrap();
        s.harness_path_point([0.0; 3]).unwrap();
        let e = seized_core::harness_paths::End::Pin {
            placement: other,
            pin,
        };
        assert_eq!(s.harness_path_end(e), Ok(None));
        assert_eq!(s.harness_drawing.as_ref().unwrap().draft.points, [through]);
    }
}
