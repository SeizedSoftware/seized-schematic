//! Rapid prototypes in the app (T10.53, T14.23; spec HPRJ-095, HPRJ-096, HWS-052, HWS-053): a
//! command per kind shows its placement settings, unless Show before placing is off, and then
//! places as from a library: a wire or cable is drawn through points, the others go where the
//! view is clicked. The document panel's Rapid prototypes section has the same commands and,
//! for a selected prototype, Add non-active wires or Add pins by number and its general
//! properties, shared by every prototype of its type while the document's Share general
//! properties is on.

use std::collections::BTreeMap;

use eframe::egui;
use seized_core::harness_doc as hd;
use seized_core::harness_library::{self as hl, ItemType};
use seized_core::harness_paths::{self as hpa, End, PathKind};
use seized_core::harness_pins as pn;
use seized_core::harness_prefs::PROTOTYPE_SHOW_SETTING;
use seized_core::harness_project_prefs::PROTOTYPES_SETTING;
use seized_core::harness_prototypes::{self as pt, Shape, Spec};
use seized_core::object::{Document, Object, ObjectId};
use seized_core::value::{Value, ValueType};

use crate::harness_library_ui::Ask;
use crate::harness_place_ui::Source;
use crate::state::AppState;

/// The prototype in hand.
#[derive(Debug)]
pub struct Prototype {
    settings: Settings,
    /// A document with its part, and the part's number.
    pub source: (Document, String),
    /// Its settings are asked for first.
    asking: bool,
    /// Clicks in the view place it.
    pub placing: bool,
    pub message: Option<String>,
}

impl AppState {
    /// Takes a prototype of `kind` in hand (HWS-052): its settings first, unless they are
    /// placed as they are.
    pub fn start_harness_prototype(&mut self, kind: ItemType) -> Result<(), String> {
        self.required_harness_document()?;
        self.harness_command_anew(move |s| s.start_harness_prototype(kind));
        self.harness_prototype = Some(Prototype {
            settings: saved(self, kind),
            source: Default::default(),
            asking: true,
            placing: false,
            message: None,
        });
        if self.settings.bool(PROTOTYPE_SHOW_SETTING) {
            return Ok(());
        }
        self.continue_harness_prototype()
    }

    /// Continue: the prototype in hand is drawn or placed by the next clicks.
    pub fn continue_harness_prototype(&mut self) -> Result<(), String> {
        let mut p = self
            .harness_prototype
            .take()
            .ok_or("No prototype is in hand")?;
        let source = self
            .project_doc()
            .and_then(|d| pt::source(d, &p.settings.spec()));
        p.source = match source {
            Ok(s) => s,
            Err(e) => {
                p.message = Some(e.clone());
                self.harness_prototype = Some(p);
                return Err(e);
            }
        };
        p.asking = false;
        p.message = None;
        let part = (p.source.1.clone(), String::new());
        let path = match p.settings.kind {
            ItemType::Wire => Some(PathKind::Wire),
            ItemType::Cable | ItemType::RibbonCable => Some(PathKind::Cable),
            _ => None,
        };
        p.placing = path.is_none();
        if let Some(kind) = path {
            self.start_harness_path(kind)?;
            if let Some(d) = &mut self.harness_drawing {
                (d.from, d.part) = (Source::Prototype, part);
            }
        }
        self.harness_prototype = Some(p);
        Ok(())
    }

    /// The space bar: the prototype placed last again, as it was. `false` when the last command
    /// was another.
    pub(crate) fn repeat_harness_prototype(&mut self) -> bool {
        let waits = |p: &Prototype| !p.asking && !p.placing;
        self.harness_prototype.as_ref().is_some_and(waits)
            && self.continue_harness_prototype().is_ok()
    }

    /// Whether a prototype's settings are asked for.
    pub(crate) fn harness_prototype_asks(&self) -> bool {
        self.harness_prototype.as_ref().is_some_and(|p| p.asking)
    }

    /// Ends placing the prototype in hand; the space bar takes it up again.
    pub(crate) fn end_harness_prototype(&mut self) -> bool {
        self.harness_prototype.as_mut().is_some_and(|p| {
            let was = p.asking || p.placing;
            (p.asking, p.placing) = (false, false);
            was
        })
    }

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

    /// Add non-active wires (HWS-053) to prototype cable `cable`, along `branch` of a branched
    /// ribbon cable.
    pub fn add_harness_prototype_wires(
        &mut self,
        cable: ObjectId,
        branch: Option<ObjectId>,
        n: usize,
    ) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let cs = pt::add_wires(self.project_doc()?, document, cable, branch, n)?;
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

    /// One of a prototype's own properties (HWS-053), `text` typed as the property's type.
    pub fn set_harness_prototype_text(
        &mut self,
        id: ObjectId,
        key: &str,
        text: &str,
    ) -> Result<(), String> {
        let fmt = self.display_format();
        let session = self.session().ok_or("No project is open")?;
        let o = session.doc.get(id).ok_or("No such part or pin")?;
        let def = session.registry.get(&o.class, key);
        let def = def.ok_or_else(|| format!("{key} is not a property of {}", o.class))?;
        let value = seized_core::props::parse_typed(def, text, o.get(key), &fmt)
            .map_err(|e| format!("{}: {e}", def.name))?;
        let c = seized_core::command::Change::SetProp {
            id,
            key: key.into(),
            slot: 0,
            value,
        };
        self.harness_project_commit("Prototype property", vec![c])
    }

    /// The type of connectable prototype part `number` (HWS-052).
    pub fn set_harness_prototype_type(&mut self, number: &str, t: ItemType) -> Result<(), String> {
        let cs = pt::set_type(self.project_doc()?, number, t)?;
        self.harness_project_commit("Connectable object type", cs)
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

/// The kinds offered: the command, its name and what it makes.
const KINDS: [(&str, &str, &str, ItemType); 9] = [
    (
        "harness.prototype_wire",
        "Prototype wire",
        "Wire",
        ItemType::Wire,
    ),
    (
        "harness.prototype_cable",
        "Prototype cable",
        "Cable",
        ItemType::Cable,
    ),
    (
        "harness.prototype_ribbon_cable",
        "Prototype ribbon cable",
        "Ribbon cable",
        ItemType::RibbonCable,
    ),
    (
        "harness.prototype_connectable",
        "Prototype connectable object",
        "Connectable object",
        ItemType::Connector,
    ),
    (
        "harness.prototype_splice",
        "Prototype splice",
        "Splice",
        ItemType::Splice,
    ),
    (
        "harness.prototype_fuse",
        "Prototype fuse",
        "Fuse",
        ItemType::Fuse,
    ),
    (
        "harness.prototype_light",
        "Prototype light",
        "Light",
        ItemType::Light,
    ),
    (
        "harness.prototype_capacitor",
        "Prototype capacitor",
        "Capacitor",
        ItemType::Capacitor,
    ),
    (
        "harness.prototype_resistor",
        "Prototype resistor",
        "Resistor",
        ItemType::Resistor,
    ),
];

/// A prototype's placement settings.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Settings {
    kind: ItemType,
    diameter: f64,
    cross_section: f64,
    color: String,
    count: usize,
    prefix: String,
    ribbon: bool,
    shape: Shape,
    width: f64,
    height: f64,
    wire_diameter: f64,
    wire_color: String,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            kind: ItemType::Cable,
            diameter: 6.0,
            cross_section: 0.5,
            color: "#404040".into(),
            count: 4,
            prefix: "W".into(),
            ribbon: false,
            shape: Shape::Cuboid,
            width: 20.0,
            height: 2.0,
            wire_diameter: 1.6,
            wire_color: "#404040".into(),
        }
    }
}

/// What the project has prototypes start with (HDOC-069).
fn all_saved(state: &AppState) -> BTreeMap<ItemType, Settings> {
    serde_json::from_str(&state.settings.text(PROTOTYPES_SETTING)).unwrap_or_default()
}

/// What the project has prototypes of `kind` start with.
fn saved(state: &AppState, kind: ItemType) -> Settings {
    Settings {
        kind,
        ..all_saved(state).remove(&kind).unwrap_or_default()
    }
}

/// The prototype of `kind` the project starts with, for what is made without asking.
pub(crate) fn spec(state: &AppState, kind: ItemType) -> Spec {
    saved(state, kind).spec()
}

impl Settings {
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
                wire_diameter: self.wire_diameter,
                wire_color: self.wire_color.clone(),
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
                shape: self.shape,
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
    let l = ui.label(i.tr(label));
    ui.add(egui::DragValue::new(v).range(0.0..=10_000.0).speed(0.1))
        .labelled_by(l.id);
    ui.end_row();
}

fn text_row(ui: &mut egui::Ui, i: &crate::i18n::I18n, label: &str, v: &mut String) {
    let l = ui.label(i.tr(label));
    ui.add(crate::widgets::text_field(v, 80.0))
        .labelled_by(l.id);
    ui.end_row();
}

/// The placement settings' fields.
fn fields(ui: &mut egui::Ui, i: &crate::i18n::I18n, s: &mut Settings) {
    match s.kind {
        ItemType::RibbonCable => {
            number_row(ui, i, "Width", &mut s.width);
            number_row(ui, i, "Height", &mut s.height);
        }
        ItemType::Connector => {
            let l = ui.label(i.tr("Ribbon connectable object"));
            ui.checkbox(&mut s.ribbon, "").labelled_by(l.id);
            ui.end_row();
            ui.label(i.tr("Shape"));
            egui::ComboBox::from_id_salt("harness_prototype_shape")
                .selected_text(i.tr(s.shape.label()))
                .show_ui(ui, |ui| {
                    for shape in Shape::ALL {
                        ui.selectable_value(&mut s.shape, shape, i.tr(shape.label()));
                    }
                })
                .response
                .accessible_name(i.tr("Shape"));
            ui.end_row();
            if s.shape != Shape::Pin {
                number_row(ui, i, "Size", &mut s.width);
            }
            number_row(ui, i, "Grouped pin size", &mut s.diameter);
        }
        ItemType::Wire | ItemType::Cable => {
            number_row(ui, i, "Outside diameter", &mut s.diameter);
        }
        _ => number_row(ui, i, "Size", &mut s.diameter),
    }
    if s.kind == ItemType::Wire {
        number_row(ui, i, "Cross-section", &mut s.cross_section);
    }
    text_row(ui, i, "Colour", &mut s.color);
    if s.kind == ItemType::Wire {
        return;
    }
    let wires = matches!(s.kind, ItemType::Cable | ItemType::RibbonCable);
    let l = ui.label(i.tr(if wires {
        "Number of wires"
    } else {
        "Number of pins"
    }));
    ui.add(egui::DragValue::new(&mut s.count).range(1..=pt::MAX_ADDED))
        .labelled_by(l.id);
    ui.end_row();
    text_row(ui, i, "Name prefix", &mut s.prefix);
    if s.kind == ItemType::Cable {
        number_row(ui, i, "Cross-section of the wires", &mut s.cross_section);
        number_row(ui, i, "Diameter of the wires", &mut s.wire_diameter);
        text_row(ui, i, "Colour of the wires", &mut s.wire_color);
    }
}

/// Show before placing.
fn show_first(state: &AppState, ui: &mut egui::Ui, i: &crate::i18n::I18n, asks: &mut Vec<Ask>) {
    let mut show = state.settings.bool(PROTOTYPE_SHOW_SETTING);
    if ui
        .checkbox(&mut show, i.tr("Show before placing"))
        .on_hover_text(i.tr("Off: a prototype is placed with the project's defaults at once"))
        .changed()
    {
        asks.push(Box::new(move |s: &mut AppState| {
            s.set_setting(PROTOTYPE_SHOW_SETTING, Value::Bool(show))
        }));
    }
}

/// The placement settings of the prototype in hand, then what to click.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut p) = state.harness_prototype.take_if(|p| p.asking || p.placing) else {
        return;
    };
    let i = state.i18n.clone();
    let name = KINDS
        .iter()
        .find(|k| k.3 == p.settings.kind)
        .map_or("", |k| k.1);
    let (mut open, mut go, mut asks) = (true, false, Vec::new());
    egui::Window::new(i.tr(name))
        .id(egui::Id::unique("harness_prototype"))
        .open(&mut open)
        .resizable(false)
        .anchor(egui::Align2::LEFT_BOTTOM, [12.0, -40.0])
        .show(ctx, |ui| {
            if p.placing {
                ui.label(i.tr("Click where it goes"));
            } else {
                egui::Grid::new("harness_prototype_fields")
                    .show(ui, |ui| fields(ui, &i, &mut p.settings));
                show_first(state, ui, &i, &mut asks);
                ui.horizontal(|ui| {
                    go = ui.button(i.tr("Continue")).clicked();
                    if ui.button(i.tr("Defaults")).clicked() {
                        p.settings = saved(state, p.settings.kind);
                    }
                    if ui
                        .button(i.tr("Save as the project's defaults"))
                        .on_hover_text(
                            i.tr("New prototypes of this kind start with these settings"),
                        )
                        .clicked()
                    {
                        let mut all = all_saved(state);
                        all.insert(p.settings.kind, p.settings.clone());
                        asks.push(Box::new(move |st: &mut AppState| {
                            let text = serde_json::to_string(&all).map_err(|e| e.to_string())?;
                            st.set_setting(PROTOTYPES_SETTING, Value::Text(text))
                        }));
                    }
                });
            }
            if let Some(m) = &p.message {
                ui.colored_label(ui.visuals().warn_fg_color, m);
            }
        });
    let escape =
        !ctx.egui_wants_keyboard_input() && ctx.input(|i| i.key_pressed(egui::Key::Escape));
    if !open || escape {
        (p.asking, p.placing) = (false, false);
    }
    state.harness_prototype = Some(p);
    for a in asks {
        let r = a(state);
        state.harness_report(r);
    }
    if go {
        // What stands in the way is shown in the window.
        let _ = state.continue_harness_prototype();
    }
}

/// The pin the far end of `path` is on, with the path's name; that it is free without one.
fn far_end(doc: &Document, i: &crate::i18n::I18n, path: ObjectId) -> String {
    let Some(o) = doc.get(path) else {
        return String::new();
    };
    let at = match hpa::end(o, hpa::EndSide::B) {
        End::Pin { placement, pin } => {
            let text = |id, key| doc.get(id).map_or("", |o| o.text(key));
            let pin = text(pin, seized_core::harness_pins::DESIGNATION_KEY);
            format!("{}:{pin}", text(placement, hd::NAME_KEY))
        }
        _ => i.tr("Free end").to_string(),
    };
    format!("{at} ({})", o.text(hd::NAME_KEY))
}

/// The button `label` that adds `n` wires to prototype cable `o`; to a branched ribbon cable,
/// which has several ends, after asking for the pin they go to (HWS-053).
pub(crate) fn add_wires(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    o: &Object,
    label: &str,
    n: usize,
    asks: &mut Vec<Ask>,
) {
    let (Ok(doc), Some(document)) = (state.project_doc(), state.open_harness_document_id()) else {
        return;
    };
    if PathKind::of(o) != Some(PathKind::Cable) {
        return;
    }
    let id = o.id;
    let mut add = |branch| {
        asks.push(Box::new(move |st: &mut AppState| {
            st.add_harness_prototype_wires(id, branch, n)
        }));
    };
    let branches: Vec<ObjectId> =
        seized_core::harness_ribbon::branches(doc, document, id).collect();
    if branches.is_empty() {
        if ui.button(label).clicked() {
            add(None);
            if egui::containers::menu::is_in_menu(ui) {
                ui.close();
            }
        }
        return;
    }
    ui.menu_button(label, |ui| {
        ui.label(i.tr("To which pin?"));
        for branch in std::iter::once(None).chain(branches.into_iter().map(Some)) {
            if ui.button(far_end(doc, i, branch.unwrap_or(id))).clicked() {
                add(branch);
                ui.close();
            }
        }
    });
}

/// The document panel's Rapid prototypes section.
pub fn section(state: &AppState, ui: &mut egui::Ui, i: &crate::i18n::I18n, asks: &mut Vec<Ask>) {
    let Ok(doc) = state.project_doc() else { return };
    let Some(document) = state.open_harness_document_id() else {
        return;
    };
    let salt = egui::Id::unique("harness_prototypes_added");
    let mut add: usize = ui.data_mut(|x| x.get_temp(salt)).unwrap_or(1);
    egui::CollapsingHeader::new(i.tr("Rapid prototypes"))
        .id_salt("harness_prototypes_section")
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (_, _, label, kind) in KINDS {
                    if ui.button(i.tr(label)).clicked() {
                        asks.push(Box::new(move |st: &mut AppState| {
                            st.start_harness_prototype(kind)
                        }));
                    }
                }
            });
            show_first(state, ui, i, asks);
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
            let number = hd::part_of(o).0;
            let Some(part) = hd::stored_part(doc, o).filter(|p| pt::is_prototype(p)) else {
                return;
            };
            let id = o.id;
            ui.separator();
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut add).range(1..=pt::MAX_ADDED));
                let n = add;
                if o.class == hd::PATH_CLASS {
                    add_wires(state, ui, i, o, i.tr("Add non-active wires"), n, asks);
                } else if crate::widgets::add_button(ui, i.tr("Add pins"), true) {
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
                    if crate::widgets::kept(ui, (number, key), &mut t, |ui, t| {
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
            own(state, ui, i, part, asks);
        });
    ui.data_mut(|x| x.insert_temp(salt, add));
}

/// Prototype `part`'s own properties by its type, and those of one of its pins.
fn own(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    part: &Object,
    asks: &mut Vec<Ask>,
) {
    let Some(session) = state.session() else {
        return;
    };
    let doc = &session.doc;
    let fmt = state.display_format();
    let mut pins: Vec<&Object> = pn::container(doc, part.id).into_iter().collect();
    pins.extend(pn::pins(doc, part.id));
    let salt = egui::Id::unique(("harness_prototype_pin", part.id));
    let mut pin: Option<ObjectId> = ui.data_mut(|x| x.get_temp(salt)).unwrap_or_default();
    ui.separator();
    if let Some(t) = hl::item_type(part).filter(|t| pt::CONNECTABLE_TYPES.contains(t)) {
        ui.horizontal(|ui| {
            ui.label(i.tr("Connectable object type"));
            egui::ComboBox::from_id_salt("harness_prototype_type")
                .selected_text(i.tr(t.label()))
                .show_ui(ui, |ui| {
                    for x in pt::CONNECTABLE_TYPES {
                        if ui.selectable_label(x == t, i.tr(x.label())).clicked() {
                            let number = part.text(seized_core::parts::NUMBER_KEY).to_string();
                            asks.push(Box::new(move |s: &mut AppState| {
                                s.set_harness_prototype_type(&number, x)
                            }));
                        }
                    }
                })
                .response
                .accessible_name(i.tr("Connectable object type"));
        });
    }
    if !pins.is_empty() {
        let name = |p: &Object| match p.text(pn::DESIGNATION_KEY) {
            "" => i.tr("Grouped pin").to_string(),
            d => d.to_string(),
        };
        let chosen = pin.and_then(|id| doc.get(id));
        ui.horizontal(|ui| {
            ui.label(i.tr("Properties of pin"));
            egui::ComboBox::from_id_salt("harness_prototype_pin")
                .selected_text(chosen.map_or(i.tr("None").to_string(), name))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut pin, None, i.tr("None"));
                    for p in &pins {
                        ui.selectable_value(&mut pin, Some(p.id), name(p));
                    }
                })
                .response
                .accessible_name(i.tr("Properties of pin"));
        });
    }
    egui::Grid::new(("harness_prototype_own", part.id)).show(ui, |ui| {
        for (id, key) in pt::own_properties(doc, part, pin) {
            let Some(o) = doc.get(id) else { continue };
            let Some(def) = session.registry.get(&o.class, key) else {
                continue;
            };
            let l = ui.label(i.tr(&def.name));
            if def.value_type == ValueType::Bool {
                let mut on = o.get(key).and_then(Value::as_bool) == Some(true);
                if ui.checkbox(&mut on, "").labelled_by(l.id).changed() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        let c = seized_core::command::Change::set(id, key, Value::Bool(on));
                        s.harness_project_commit("Prototype property", vec![c])
                    }));
                }
            } else {
                let mut t = o.get(key).map_or(String::new(), |v| v.display(&fmt));
                if crate::widgets::kept(ui, (id, key), &mut t, |ui, t| {
                    ui.add(crate::widgets::text_field(t, 90.0))
                        .labelled_by(l.id)
                }) {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.set_harness_prototype_text(id, key, &t)
                    }));
                }
            }
            ui.end_row();
        }
    });
    ui.data_mut(|x| x.insert_temp(salt, pin));
}

/// Registers a command per kind.
pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError, KeyScope};
    for (id, name, _, kind) in KINDS {
        r.register(
            ActionDef::new(
                id,
                name,
                "Place a rapid prototype, for which no library is needed",
            )
            .scope(KeyScope::View3d),
            move |s: &mut AppState, _| s.start_harness_prototype(kind).map_err(ActionError::Failed),
        );
    }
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
        s.add_harness_prototype_wires(cable, None, 2).unwrap();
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
