//! Rapid prototypes in the app (T10.53; spec HPRJ-095, HPRJ-096, HWS-052, HWS-053): the
//! document panel's Rapid prototypes section. Choose the kind and its placement settings,
//! then Place at the typed points (a wire or cable from the first to the second, the others
//! at the first); with Show before placing off the settings stay folded and Place uses
//! them as they are. For a selected prototype: Add non-active wires or Add pins by number,
//! and its general properties, shared by every prototype of its type while the document's
//! Share general properties is on.

use std::collections::BTreeMap;

use eframe::egui;
use seized_core::harness_doc as hd;
use seized_core::harness_library::ItemType;
use seized_core::harness_paths::{self as hpa, End};
use seized_core::harness_project_prefs::PROTOTYPES_SETTING;
use seized_core::harness_prototypes::{self as pt, Spec};
use seized_core::object::ObjectId;
use seized_core::value::Value;

use crate::harness_library_ui::Ask;
use crate::state::AppState;

impl AppState {
    /// Place a prototype (HWS-052) of `spec` from `a` to `b` (or at `a`), selected.
    pub fn place_harness_prototype(
        &mut self,
        spec: &Spec,
        a: [f64; 3],
        b: [f64; 3],
    ) -> Result<ObjectId, String> {
        let document = self.required_harness_document()?;
        let (id, cs) = pt::place(
            self.project_doc()?,
            document,
            spec,
            End::Free(a),
            &[],
            End::Free(b),
        )?;
        self.harness_project_commit_system("Rapid prototype", cs)?;
        self.selection3d = vec![id];
        Ok(id)
    }

    /// Add non-active wires (HWS-053) to prototype cable `cable`.
    pub fn add_harness_prototype_wires(&mut self, cable: ObjectId, n: usize) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let cs = pt::add_wires(self.project_doc()?, document, cable, n)?;
        self.harness_project_commit_system("Add wires", cs)
    }

    /// Add pins (HWS-053) to the prototype placed as `placement`.
    pub fn add_harness_prototype_pins(
        &mut self,
        placement: ObjectId,
        n: usize,
    ) -> Result<(), String> {
        let cs = pt::add_pins(self.project_doc()?, placement, n)?;
        self.harness_project_commit_system("Add pins", cs)
    }

    /// A general property of prototype part `number` (HPRJ-096), shared as the document says.
    pub fn set_harness_prototype_property(
        &mut self,
        number: &str,
        key: &str,
        value: f64,
    ) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let v = if key == pt::MIN_ORDER_KEY {
            Value::Int(value.round() as i64)
        } else {
            Value::Dec(value)
        };
        let cs = pt::set_shared(self.project_doc()?, document, number, key, v)?;
        self.harness_project_commit_system("Prototype property", cs)
    }
}

/// The kinds offered.
const KINDS: [(&str, ItemType); 8] = [
    ("Wire", ItemType::Wire),
    ("Cable", ItemType::Cable),
    ("Ribbon cable", ItemType::RibbonCable),
    ("Connectable object", ItemType::Connector),
    ("Splice", ItemType::Splice),
    ("Fuse", ItemType::Fuse),
    ("Light", ItemType::Light),
    ("Resistor", ItemType::Resistor),
];

/// The section's settings between frames.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Settings {
    kind: ItemType,
    show: bool,
    diameter: f64,
    cross_section: f64,
    color: String,
    count: usize,
    prefix: String,
    ribbon: bool,
    width: f64,
    height: f64,
    /// Where it goes and how much is added are of the moment, not of the kind.
    #[serde(skip)]
    a: [f64; 3],
    #[serde(skip)]
    b: [f64; 3],
    #[serde(skip)]
    add: usize,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            kind: ItemType::Cable,
            show: true,
            diameter: 6.0,
            cross_section: 0.5,
            color: "#404040".into(),
            count: 4,
            prefix: "W".into(),
            ribbon: false,
            width: 20.0,
            height: 2.0,
            a: [0.0; 3],
            b: [300.0, 0.0, 0.0],
            add: 1,
        }
    }
}

/// What the project has each kind of prototype start with (HDOC-069).
fn saved(state: &AppState) -> BTreeMap<ItemType, Settings> {
    serde_json::from_str(&state.settings.text(PROTOTYPES_SETTING)).unwrap_or_default()
}

impl Settings {
    /// These settings turned to `kind` as the project has it start, at the same points.
    fn turned(self, kind: ItemType, state: &AppState) -> Settings {
        Settings {
            kind,
            a: self.a,
            b: self.b,
            add: self.add,
            ..saved(state).remove(&kind).unwrap_or_default()
        }
    }

    fn spec(&self) -> Spec {
        match self.kind {
            ItemType::Wire => Spec::Wire {
                cross_section: self.cross_section,
                outside_diameter: self.diameter,
                color: self.color.clone(),
            },
            ItemType::Cable => Spec::Cable {
                outside_diameter: self.diameter,
                color: self.color.clone(),
                wires: self.count,
                wire_cross_section: self.cross_section,
                wire_diameter: 1.6,
                wire_color: self.color.clone(),
                prefix: self.prefix.clone(),
            },
            ItemType::RibbonCable => Spec::RibbonCable {
                width: self.width,
                height: self.height,
                color: self.color.clone(),
                wires: self.count,
                prefix: self.prefix.clone(),
            },
            ItemType::Connector => Spec::Connectable {
                ribbon: self.ribbon,
                size: self.width,
                color: self.color.clone(),
                pins: self.count,
                group_diameter: self.diameter,
                prefix: self.prefix.clone(),
            },
            kind => Spec::Special {
                kind,
                size: self.diameter,
                color: self.color.clone(),
                pins: self.count,
                prefix: self.prefix.clone(),
            },
        }
    }
}

fn number_row(ui: &mut egui::Ui, i: &crate::i18n::I18n, label: &str, v: &mut f64) {
    ui.label(i.tr(label));
    ui.add(egui::DragValue::new(v).range(0.0..=10_000.0).speed(0.1));
    ui.end_row();
}

/// The document panel's Rapid prototypes section.
pub fn section(state: &AppState, ui: &mut egui::Ui, i: &crate::i18n::I18n, asks: &mut Vec<Ask>) {
    let Ok(doc) = state.project_doc() else { return };
    let Some(document) = state.open_harness_document_id() else {
        return;
    };
    let salt = egui::Id::unique("harness_prototypes_panel");
    let mut s: Settings = ui
        .data_mut(|x| x.get_temp(salt))
        .unwrap_or_else(|| Settings::default().turned(ItemType::Cable, state));
    egui::CollapsingHeader::new(i.tr("Rapid prototypes"))
        .id_salt("harness_prototypes_section")
        .show(ui, |ui| {
            let before = s.kind;
            egui::ComboBox::from_id_salt("harness_prototype_kind")
                .selected_text(
                    KINDS
                        .iter()
                        .find(|k| k.1 == s.kind)
                        .map_or("", |k| i.tr(k.0)),
                )
                .show_ui(ui, |ui| {
                    for (label, t) in KINDS {
                        ui.selectable_value(&mut s.kind, t, i.tr(label));
                    }
                })
                .response
                .accessible_name(i.tr("Type"));
            if s.kind != before {
                s = s.clone().turned(s.kind, state);
            }
            ui.checkbox(&mut s.show, i.tr("Show before placing"));
            if s.show {
                egui::Grid::new("harness_prototype_settings").show(ui, |ui| {
                    match s.kind {
                        ItemType::RibbonCable => {
                            number_row(ui, i, "Width", &mut s.width);
                            number_row(ui, i, "Height", &mut s.height);
                        }
                        ItemType::Connector => {
                            ui.label(i.tr("Ribbon connectable object"));
                            ui.checkbox(&mut s.ribbon, "");
                            ui.end_row();
                            number_row(ui, i, "Size", &mut s.width);
                            number_row(ui, i, "Grouped pin size", &mut s.diameter);
                        }
                        _ => number_row(ui, i, "Outside diameter", &mut s.diameter),
                    }
                    if matches!(s.kind, ItemType::Wire | ItemType::Cable) {
                        number_row(ui, i, "Cross-section", &mut s.cross_section);
                    }
                    ui.label(i.tr("Colour"));
                    ui.text_edit_singleline(&mut s.color);
                    ui.end_row();
                    if s.kind != ItemType::Wire {
                        let label = if matches!(s.kind, ItemType::Cable | ItemType::RibbonCable) {
                            "Number of wires"
                        } else {
                            "Number of pins"
                        };
                        ui.label(i.tr(label));
                        ui.add(egui::DragValue::new(&mut s.count).range(1..=pt::MAX_ADDED));
                        ui.end_row();
                        ui.label(i.tr("Name prefix"));
                        ui.text_edit_singleline(&mut s.prefix);
                        ui.end_row();
                    }
                });
            }
            ui.horizontal(|ui| {
                if ui
                    .button(i.tr("Save as the project's defaults"))
                    .on_hover_text(i.tr("New prototypes of this kind start with these settings"))
                    .clicked()
                {
                    let mut all = saved(state);
                    all.insert(s.kind, s.clone());
                    asks.push(Box::new(move |st: &mut AppState| {
                        let text = serde_json::to_string(&all).map_err(|e| e.to_string())?;
                        st.set_setting(PROTOTYPES_SETTING, Value::Text(text))
                    }));
                }
                if ui.button(i.tr("Defaults")).clicked() {
                    s = s.clone().turned(s.kind, state);
                }
            });
            ui.horizontal(|ui| {
                for p in [&mut s.a, &mut s.b] {
                    for v in p.iter_mut() {
                        ui.add(egui::DragValue::new(v).speed(1.0));
                    }
                    ui.separator();
                }
            });
            if ui.button(i.tr("Place")).clicked() {
                let (spec, a, b) = (s.spec(), s.a, s.b);
                asks.push(Box::new(move |st: &mut AppState| {
                    st.place_harness_prototype(&spec, a, b).map(drop)
                }));
            }
            // HPRJ-096: the document option.
            let mut share = pt::sharing(doc, document);
            if ui
                .checkbox(&mut share, i.tr("Share general properties"))
                .changed()
            {
                asks.push(Box::new(move |st: &mut AppState| {
                    let c = seized_core::command::Change::set(
                        document,
                        pt::SHARE_KEY,
                        Value::Bool(share),
                    );
                    st.harness_project_commit("Share general properties", vec![c])
                }));
            }
            // A selected prototype.
            let Some(o) = state.selection3d.first().and_then(|id| doc.get(*id)) else {
                return;
            };
            let number = if o.class == hd::PLACEMENT_CLASS {
                o.text(hd::PART_KEY)
            } else {
                o.text(hpa::PART_KEY)
            };
            let Some(part) = seized_core::part_reference::stored(doc, number, "")
                .filter(|p| pt::is_prototype(p))
            else {
                return;
            };
            let id = o.id;
            ui.separator();
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut s.add).range(1..=pt::MAX_ADDED));
                let n = s.add;
                if o.class == hd::PATH_CLASS {
                    if ui.button(i.tr("Add non-active wires")).clicked() {
                        asks.push(Box::new(move |st: &mut AppState| {
                            st.add_harness_prototype_wires(id, n)
                        }));
                    }
                } else if ui.button(i.tr("Add pins")).clicked() {
                    asks.push(Box::new(move |st: &mut AppState| {
                        st.add_harness_prototype_pins(id, n)
                    }));
                }
            });
            egui::Grid::new(("harness_prototype_general", id)).show(ui, |ui| {
                for (key, label) in [
                    ("part.weight_part", "Weight per item"),
                    (seized_core::harness_part::COST_KEY, "Cost per item"),
                    (pt::MIN_ORDER_KEY, "Minimum order quantity"),
                    (seized_core::harness_part::LEAD_TIME_KEY, "Lead time"),
                    ("part.temperature_min", "Temperature min"),
                    ("part.temperature_max", "Temperature max"),
                ] {
                    ui.label(i.tr(label));
                    let current = part.get(key).and_then(|v| {
                        v.as_quantity()
                            .map(|q| q.base)
                            .or_else(|| v.as_dec())
                            .or_else(|| v.as_int().map(|x| x as f64))
                    });
                    let mut t = current.map_or(String::new(), |v| v.to_string());
                    if crate::widgets::kept(ui, number, &mut t, |ui, t| {
                        ui.add(egui::TextEdit::singleline(t).desired_width(70.0))
                    }) && let Ok(v) = t.trim().replace(',', ".").parse::<f64>()
                    {
                        let number = number.to_string();
                        asks.push(Box::new(move |st: &mut AppState| {
                            st.set_harness_prototype_property(&number, key, v)
                        }));
                    }
                    ui.end_row();
                }
            });
        });
    ui.data_mut(|x| x.insert_temp(salt, s));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_project as hpj;

    #[test]
    fn prototypes_placed_grown_and_shared_from_the_app_without_a_library() {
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
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        let settings = Settings::default();
        let cable = s
            .place_harness_prototype(&settings.spec(), [0.0; 3], [300.0, 0.0, 0.0])
            .unwrap();
        s.add_harness_prototype_wires(cable, 2).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            seized_core::harness_cable_place::content(doc, ws, cable).len(),
            6
        );
        let splice = Settings {
            kind: ItemType::Splice,
            count: 2,
            ..Settings::default()
        };
        let a = s
            .place_harness_prototype(&splice.spec(), [0.0; 3], [0.0; 3])
            .unwrap();
        let b = s
            .place_harness_prototype(&splice.spec(), [50.0, 0.0, 0.0], [0.0; 3])
            .unwrap();
        s.add_harness_prototype_pins(a, 1).unwrap();
        s.harness_project_commit(
            "share",
            vec![seized_core::command::Change::set(
                ws,
                pt::SHARE_KEY,
                Value::Bool(true),
            )],
        )
        .unwrap();
        let doc = &s.session().unwrap().doc;
        let number = doc.get(a).unwrap().text(hd::PART_KEY).to_string();
        s.set_harness_prototype_property(&number, seized_core::harness_part::COST_KEY, 4.0)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let other =
            seized_core::part_reference::stored(doc, doc.get(b).unwrap().text(hd::PART_KEY), "")
                .unwrap();
        assert_eq!(
            other
                .get(seized_core::harness_part::COST_KEY)
                .and_then(Value::as_dec),
            Some(4.0)
        );
    }
}
