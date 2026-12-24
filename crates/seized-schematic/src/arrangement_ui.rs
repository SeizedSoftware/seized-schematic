//! The Display tab of the component properties (T3.7; spec DEV-053, DEV-040, DEV-054,
//! DEV-055, DEV-056): the component's property arrangement as a list of placed properties,
//! each with its position, format and value display. Any change makes the arrangement
//! "User defined"; choosing "Default setting" returns to the variant's placeholders.
//! The reset command does the same for the selected components.

use std::collections::BTreeMap;

use crate::i18n::I18n;
use crate::state::AppState;
use eframe::egui;
use seized_core::arrangement::{Arrangement, PlacedProperty};
use seized_core::command::Change;
use seized_core::component::{ArrangementChoice, Arrangements, SymbolRef};
use seized_core::format::Choice;
use seized_core::function;
use seized_core::object::Object;
use seized_core::project_arrangements::Named;
use seized_core::props::PropertyRegistry;
use seized_core::symbol::POINT_DESIGNATION;
use seized_core::symbol_starter::DT_KEY;
use seized_core::text::Alignment;
use seized_core::value::Lang;
use seized_geom::Point;

/// The tab's state.
#[derive(Debug, Clone, PartialEq)]
pub struct Display {
    /// The arrangement as shown and edited.
    pub arrangement: Arrangement,
    pub choice: ArrangementChoice,
    /// The choice when the dialog opened: OK writes only a change.
    pub opened: ArrangementChoice,
    /// The variant's placeholders: the "Default setting".
    pub placeholders: Arrangement,
    /// The symbol and variant drawn, and the project's arrangements for them.
    pub symbol: SymbolRef,
    pub named: Vec<Named>,
    /// The symbol's own arrangements of the variant that no project one shadows (ADR-0028).
    pub predefined: Vec<(String, Arrangement)>,
    pub selected: Option<usize>,
    /// The Save form: name and "Use as default" (DEV-041).
    pub save: Option<(String, bool)>,
    /// The Connection points part (DEV-053): only the designations and descriptions of the
    /// connection points; else the Components part, every other property.
    pub points_only: bool,
    /// The class whose properties it places and names (ADR-0103: placeholder objects
    /// besides functions).
    pub class: &'static str,
    /// What the object's properties hold, by key and slot, shown beside their names
    /// (NEWS-009). The editor's own formatting and abbreviations are left out.
    values: BTreeMap<(String, u16), String>,
}

/// Whether `property` belongs on the Connection points part (DEV-053).
pub fn is_point_property(property: &str) -> bool {
    property == seized_core::symbol::POINT_DESIGNATION
        || property == seized_core::function::POINT_DESCRIPTION
}

impl Display {
    pub fn new(a: Arrangements, named: Vec<Named>) -> Display {
        Display {
            selected: (!a.shown.properties.is_empty()).then_some(0),
            arrangement: a.shown,
            opened: a.choice.clone(),
            choice: a.choice,
            placeholders: a.placeholders,
            predefined: a.predefined,
            symbol: a.symbol,
            named,
            save: None,
            points_only: false,
            class: function::CLASS,
            values: BTreeMap::new(),
        }
    }

    /// What `choice` shows, `None` for the component's own arrangement.
    fn given_by(&self, choice: &ArrangementChoice) -> Option<Arrangement> {
        match choice {
            ArrangementChoice::Own => None,
            ArrangementChoice::DefaultSetting => Some(self.placeholders.clone()),
            ArrangementChoice::Named(name) => self
                .named
                .iter()
                .find(|n| n.name == *name)
                .map(Named::arrangement)
                .or_else(|| self.symbols_own(name).cloned()),
            ArrangementChoice::Automatic => Some(
                self.named
                    .iter()
                    .find(|n| n.default)
                    .map_or_else(|| self.placeholders.clone(), Named::arrangement),
            ),
        }
    }

    /// The symbol's own arrangement `name`, unless a project one shadows it.
    fn symbols_own(&self, name: &str) -> Option<&Arrangement> {
        self.predefined
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, a)| a)
    }

    /// The choice in effect: any edit of what the choice gives makes the arrangement the
    /// component's own (DEV-053).
    pub fn effective(&self) -> ArrangementChoice {
        match self.given_by(&self.choice) {
            Some(a) if a == self.arrangement => self.choice.clone(),
            _ => ArrangementChoice::Own,
        }
    }

    /// The choice as the drop-down names it.
    fn label(&self, i: &I18n, lang: &Lang) -> String {
        let named = |name: &str| {
            self.named
                .iter()
                .find(|n| n.name == name)
                .map(|n| n.label(lang))
        };
        match &self.effective() {
            ArrangementChoice::Own => i.tr("User defined").to_string(),
            ArrangementChoice::Named(name) => named(name).unwrap_or_else(|| name.clone()),
            ArrangementChoice::DefaultSetting => i.tr("Default setting").to_string(),
            ArrangementChoice::Automatic => self
                .named
                .iter()
                .find(|n| n.default)
                .map_or_else(|| i.tr("Default setting").to_string(), |n| n.label(lang)),
        }
    }

    /// The changes OK writes to component `o`, if its choice changed.
    pub fn changes(&self, o: &seized_core::object::Object) -> Vec<Change> {
        let choice = self.effective();
        if choice == self.opened && choice != ArrangementChoice::Own {
            return Vec::new();
        }
        seized_core::component::choice_changes(o, &choice, &self.arrangement)
    }
}

impl AppState {
    /// The Display tab for component `o`; none without a symbol.
    pub(crate) fn component_display(&self, o: &Object) -> Option<Display> {
        let doc = &self.session()?.doc;
        let a = seized_core::component::arrangements(doc, o)?;
        let points = seized_core::component::symbol(doc, &a.symbol.library, a.symbol.number)
            .map_or(0, |s| s.point_count());
        let mapping = seized_core::component::point_mapping(function::Function(o), points);
        let named = seized_core::project_arrangements::for_symbol(doc, &a.symbol);
        let mut d = Display::new(a, named);
        d.values = self.placed_values(o, d.class, points, |key, slot| {
            // A symbol's point shows the function point it stands for (FUN-009).
            seized_core::component::stored_slot(&mapping, key, slot)
        });
        Some(d)
    }

    /// The Display tab for placeholder object `o` (ADR-0103).
    pub(crate) fn placeholder_display(&self, o: &Object) -> Option<Display> {
        use seized_core::placeholder as ph;
        let doc = &self.session()?.doc;
        let named = seized_core::project_arrangements::for_symbol(doc, &ph::arrangement_subject());
        let mut d = Display::new(ph::arrangements(doc, o), named);
        d.class = ph::CLASS;
        d.values = self.placed_values(o, d.class, 0, |_, slot| Some(slot));
        Some(d)
    }

    /// The Display tab for an element that shows its own properties beside its point: an
    /// outline definition point (MD-055) or a drilling pattern frame (MFG-037).
    pub(crate) fn element_display(&self, o: &Object, class: &'static str) -> Option<Display> {
        use seized_core::project_arrangements as pa;
        let doc = &self.session()?.doc;
        let named = pa::for_symbol(doc, &pa::subject_of(doc, o)?);
        let mut d = Display::new(seized_core::component::arrangements(doc, o)?, named);
        d.class = class;
        d.values = self.placed_values(o, d.class, 0, |_, slot| Some(slot));
        Some(d)
    }

    /// The Display tab for segment placement `o` (PRE-036): the properties of its segment.
    pub(crate) fn segment_display(&self, o: &Object) -> Option<Display> {
        use seized_core::segment_graphics as sg;
        let doc = &self.session()?.doc;
        let a = sg::arrangements(doc, o);
        let named = seized_core::project_arrangements::for_symbol(doc, &a.symbol);
        let mut d = Display::new(a, named);
        d.class = seized_core::segments::CLASS;
        let segment = doc.get(sg::segment_of(o)?)?;
        d.values = self.placed_values(segment, d.class, 0, |_, slot| Some(slot));
        Some(d)
    }

    /// What `o` holds in each property its arrangement can place.
    fn placed_values(
        &self,
        o: &Object,
        class: &str,
        points: usize,
        stored: impl Fn(&str, u16) -> Option<u16>,
    ) -> BTreeMap<(String, u16), String> {
        let Some(derived) = self.derived() else {
            return BTreeMap::new();
        };
        let format = self.display_format();
        candidates(class, points)
            .into_iter()
            .filter_map(|(key, slot)| {
                let v = seized_core::derived::value(&derived, o, &key, stored(&key, slot)?)?;
                let text = v.display(&format).replace('\n', " ");
                (!text.is_empty()).then_some(((key, slot), text))
            })
            .collect()
    }
}

/// What the tab asks of the application.
#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    /// Save the arrangement under this name, as default or not.
    Save(String, bool),
}

/// The name of placed property `key` (slot `slot`) of an object of `class`.
pub fn property_name(i: &I18n, class: &str, key: &str, slot: u16) -> String {
    let name = match key {
        DT_KEY if class == function::CLASS => i.tr("Displayed DT").to_string(),
        _ => PropertyRegistry::shared()
            .get(class, key)
            .map_or(key.to_string(), |d| i.tr(&d.name).to_string()),
    };
    if slot == 0 {
        name
    } else {
        format!("{name} [{slot}]")
    }
}

/// The properties an object of `class` can place: for a component the displayed DT, the
/// function text and its connection points' designations and descriptions first; then
/// every single-valued property of the class but the internal ones.
fn candidates(class: &str, points: usize) -> Vec<(String, u16)> {
    let mut out = if class == function::CLASS {
        vec![
            (DT_KEY.to_string(), 0),
            (function::FUNCTION_TEXT_KEY.to_string(), 0),
            (seized_core::xref::KEY.to_string(), 0),
        ]
    } else {
        Vec::new()
    };
    for key in [POINT_DESIGNATION, function::POINT_DESCRIPTION] {
        out.extend((1..=points).map(|n| (key.to_string(), n as u16)));
    }
    let reg = PropertyRegistry::shared();
    let mut rest: Vec<(String, u16)> = reg
        .class(class)
        .filter(|d| d.slots == seized_core::props::Slots::Single && !d.read_only && !d.internal)
        .filter(|d| !out.iter().any(|(k, _)| *k == d.key))
        .filter(|d| {
            d.key != seized_core::arrangement::KEY
                && d.key != seized_core::project_arrangements::REF_KEY
        })
        .map(|d| (d.key.clone(), 0))
        .collect();
    rest.sort();
    out.extend(rest);
    out
}

/// The tab; `points` is the symbol's number of connection points.
pub fn tab_ui(
    ui: &mut egui::Ui,
    i: &I18n,
    lang: &Lang,
    languages: &[String],
    d: &mut Display,
    points: usize,
) -> Option<Request> {
    let mut request = None;
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Property arrangement"));
        egui::ComboBox::from_id_salt("component_arrangement")
            .selected_text(d.label(i, lang))
            .show_ui(ui, |ui| {
                let current = d.effective();
                let default_setting = current == ArrangementChoice::DefaultSetting;
                if ui
                    .selectable_label(default_setting, i.tr("Default setting"))
                    .clicked()
                {
                    d.choice = ArrangementChoice::DefaultSetting;
                    d.arrangement = d.placeholders.clone();
                }
                for n in &d.named {
                    let on = current == ArrangementChoice::Named(n.name.clone());
                    let mut label = n.label(lang);
                    if n.default {
                        label = format!("{label} ({})", i.tr("default"));
                    }
                    if ui.selectable_label(on, label).clicked() {
                        d.choice = ArrangementChoice::Named(n.name.clone());
                        d.arrangement = n.arrangement();
                    }
                }
                // ADR-0028: the symbol's own arrangements, as its library defines them.
                let mut picked = None;
                for (name, a) in &d.predefined {
                    let on = current == ArrangementChoice::Named(name.clone());
                    let label = format!("{name} ({})", i.tr("symbol"));
                    if ui.selectable_label(on, label).clicked() {
                        picked = Some((name.clone(), a.clone()));
                    }
                }
                if let Some((name, a)) = picked {
                    d.choice = ArrangementChoice::Named(name);
                    d.arrangement = a;
                }
                ui.add_enabled(
                    false,
                    egui::Button::selectable(
                        current == ArrangementChoice::Own,
                        i.tr("User defined"),
                    ),
                );
            })
            .response
            .labelled_by(l.id);
        if ui.button(i.tr("Save…")).clicked() {
            let name = match d.effective() {
                ArrangementChoice::Named(name) => name,
                _ => String::new(),
            };
            d.save = Some((name, false));
        }
    });
    if let Some((mut name, mut default)) = d.save.take() {
        let mut keep = true;
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Name"));
            ui.text_edit_singleline(&mut name).labelled_by(l.id);
            ui.checkbox(&mut default, i.tr("Use as default"));
            if ui
                .add_enabled(!name.trim().is_empty(), egui::Button::new(i.tr("Save")))
                .clicked()
            {
                request = Some(Request::Save(name.trim().to_string(), default));
            }
            keep = !ui.button(i.tr("Cancel")).clicked();
        });
        if keep {
            d.save = Some((name, default));
        }
    }
    // The selection stays on an entry of the part shown.
    let part = d.points_only;
    let shown = |p: &PlacedProperty| is_point_property(&p.property) == part;
    if d.selected
        .is_none_or(|k| d.arrangement.properties.get(k).is_none_or(|p| !shown(p)))
    {
        d.selected = d.arrangement.properties.iter().position(shown);
    }
    ui.separator();
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(220.0);
            ui.horizontal(|ui| {
                ui.menu_button(i.tr("New"), |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(300.0)
                        .show(ui, |ui| {
                            for (key, slot) in candidates(d.class, points)
                                .into_iter()
                                .filter(|(key, _)| is_point_property(key) == part)
                            {
                                if ui.button(property_name(i, d.class, &key, slot)).clicked() {
                                    add(d, key, slot);
                                    ui.close();
                                }
                            }
                        });
                });
                if ui
                    .add_enabled(d.selected.is_some(), egui::Button::new(i.tr("Delete")))
                    .clicked()
                    && let Some(k) = d.selected
                {
                    d.arrangement.properties.remove(k);
                    d.selected = d.arrangement.properties.iter().position(shown);
                }
            });
            egui::ScrollArea::vertical()
                .id_salt("arrangement_list")
                .max_height(260.0)
                .show(ui, |ui| {
                    for (k, p) in d.arrangement.properties.iter().enumerate() {
                        if !shown(p) {
                            continue;
                        }
                        let name = property_name(i, d.class, &p.property, p.slot);
                        let value = d.values.get(&(p.property.clone(), p.slot));
                        let label = match value {
                            Some(v) => format!("{name}: {v}"),
                            None => name,
                        };
                        let row = egui::Button::selectable(d.selected == Some(k), label).truncate();
                        if ui.add(row).clicked() {
                            d.selected = Some(k);
                        }
                    }
                });
        });
        // No separator between the columns: a vertical one in a row takes the window's
        // full height and grows it every frame.
        ui.add_space(12.0);
        ui.vertical(|ui| {
            egui::ScrollArea::vertical()
                .id_salt("arrangement_settings_scroll")
                .max_height(360.0)
                .show(ui, |ui| {
                    // The first entry is a main property even when marked docked.
                    if let Some(k) = d.selected
                        && let Some(p) = d.arrangement.properties.get_mut(k)
                    {
                        settings_ui(ui, i, p, k > 0, languages);
                    }
                });
        });
    });
    request
}

/// A new placed property below the last one, its other settings from the "Default
/// setting" where it places the same property (DEV-040).
fn add(d: &mut Display, key: String, slot: u16) {
    let p = d
        .placeholders
        .properties
        .iter()
        .find(|p| p.property == key && p.slot == slot)
        .cloned()
        .unwrap_or_else(|| {
            let last = d.arrangement.properties.last();
            PlacedProperty::of(&seized_core::symbol::Placeholder {
                property: key,
                slot,
                at: last.map_or(Point::new(0.0, 0.0), |p| Point::new(p.at.x, p.at.y - 4.0)),
                align: last.map_or(Alignment::LowerLeft.code(), |p| p.align),
                angle: 0.0,
                rotated: None,
            })
        });
    d.arrangement.properties.push(p);
    d.selected = Some(d.arrangement.properties.len() - 1);
}

/// The settings of one placed property: format, value / unit, position and the boxes
/// (DEV-053). Alignment, angle, docking and centering belong to main properties: they
/// apply to the whole block; `can_dock` is false for the first entry, which has nothing
/// to dock to.
fn settings_ui(
    ui: &mut egui::Ui,
    i: &I18n,
    p: &mut PlacedProperty,
    can_dock: bool,
    languages: &[String],
) {
    let main = !(can_dock && p.docked);
    egui::Grid::new("arrangement_settings")
        .num_columns(2)
        .show(ui, |ui| {
            ui.strong(i.tr("Format"));
            ui.end_row();
            ui.label("");
            ui.checkbox(&mut p.visible, i.tr("Visible"));
            ui.end_row();
            let l = ui.label(i.tr("Alignment"));
            let mut align = Alignment::from_code(p.align);
            ui.add_enabled_ui(main, |ui| {
                egui::ComboBox::from_id_salt("arrangement_alignment")
                    .selected_text(i.tr(align.name()))
                    .show_ui(ui, |ui| {
                        for a in Alignment::ALL {
                            ui.selectable_value(&mut align, *a, i.tr(a.name()));
                        }
                    })
                    .response
                    .labelled_by(l.id);
            });
            p.align = align.code();
            ui.end_row();
            let l = ui.label(i.tr("Angle"));
            ui.add_enabled(
                main,
                egui::DragValue::new(&mut p.angle).speed(1.0).suffix("°"),
            )
            .labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Row spacing"));
            ui.horizontal(|ui| {
                let mut own = p.row_spacing.is_some();
                if ui
                    .checkbox(&mut own, i.tr("Own"))
                    .labelled_by(l.id)
                    .changed()
                {
                    p.row_spacing = own.then_some(1.0);
                }
                if let Some(r) = p.row_spacing.as_mut() {
                    ui.add(egui::DragValue::new(r).speed(0.1).range(0.5..=10.0))
                        .labelled_by(l.id);
                } else {
                    ui.weak(i.tr("From layer"));
                }
            });
            ui.end_row();
            ui.label("");
            ui.checkbox(&mut p.leader, i.tr("Activate leader line"));
            ui.end_row();
            let l = ui.label(i.tr("Text box"));
            let from_layer = i.tr("From layer").to_string();
            let shown = p.text_box.map_or(from_layer.clone(), |c| {
                i.tr(seized_core::layers::TextBox::from_code(c).name())
                    .to_string()
            });
            egui::ComboBox::from_id_salt("arrangement_text_box")
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut p.text_box, None, from_layer.clone());
                    for b in seized_core::layers::TextBox::ALL {
                        ui.selectable_value(&mut p.text_box, Some(b.code()), i.tr(b.name()));
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Text height"));
            ui.horizontal(|ui| {
                let mut own = p.size.is_some();
                if ui
                    .checkbox(&mut own, i.tr("Own"))
                    .labelled_by(l.id)
                    .changed()
                {
                    p.size = own.then_some(2.5);
                }
                if let Some(size) = p.size.as_mut() {
                    ui.add(
                        egui::DragValue::new(size)
                            .speed(0.1)
                            .range(0.5..=100.0)
                            .suffix(" mm"),
                    )
                    .labelled_by(l.id);
                } else {
                    ui.weak(i.tr("From layer"));
                }
            });
            ui.end_row();
            ui.strong(i.tr("Value / unit"));
            ui.end_row();
            crate::widgets::value_unit_rows(
                ui,
                i,
                "arrangement_unit",
                &mut p.unit,
                &mut p.decimals,
                &mut p.variable_decimals,
                &mut p.zero_blank,
            );
            crate::widgets::language_rows(
                ui,
                i,
                "arrangement_language",
                &mut p.language,
                &mut p.languages_horizontal,
                languages,
            );
            ui.strong(i.tr("Position"));
            ui.end_row();
            ui.label("");
            ui.add_enabled(
                can_dock,
                egui::Checkbox::new(&mut p.docked, i.tr("Docked to the main property")),
            );
            ui.end_row();
            if main {
                use seized_core::arrangement::{Centering, Dock};
                let l = ui.label(i.tr("Docking"));
                let mut dock = Dock::from_code(p.dock);
                egui::ComboBox::from_id_salt("arrangement_dock")
                    .selected_text(i.tr(dock.name()))
                    .show_ui(ui, |ui| {
                        for x in Dock::ALL {
                            ui.selectable_value(&mut dock, *x, i.tr(x.name()));
                        }
                    })
                    .response
                    .labelled_by(l.id);
                p.dock = dock.code();
                ui.end_row();
                let l = ui.label(i.tr("Centered"));
                let mut c = Centering::from_code(p.centering);
                egui::ComboBox::from_id_salt("arrangement_centering")
                    .selected_text(i.tr(c.name()))
                    .show_ui(ui, |ui| {
                        for x in Centering::ALL {
                            ui.selectable_value(&mut c, *x, i.tr(x.name()));
                        }
                    })
                    .response
                    .labelled_by(l.id);
                p.centering = c.code();
                ui.end_row();
                let l = ui.label(i.tr("Paragraph spacing"));
                ui.add(
                    egui::DragValue::new(&mut p.paragraph_spacing)
                        .speed(0.1)
                        .range(0.0..=50.0)
                        .suffix(" mm"),
                )
                .labelled_by(l.id);
                ui.end_row();
                let l = ui.label(i.tr("X offset"));
                ui.add(egui::DragValue::new(&mut p.at.x).speed(0.5).suffix(" mm"))
                    .labelled_by(l.id);
                ui.end_row();
                let l = ui.label(i.tr("Y offset"));
                ui.add(egui::DragValue::new(&mut p.at.y).speed(0.5).suffix(" mm"))
                    .labelled_by(l.id);
                ui.end_row();
                ui.label("");
                ui.checkbox(&mut p.auto_x, i.tr("X coordinate automatic (path)"));
                ui.end_row();
                ui.label("");
                ui.checkbox(&mut p.auto_y, i.tr("Y coordinate automatic (path)"));
                ui.end_row();
            }
            ui.strong(i.tr("Alignment box"));
            ui.end_row();
            ui.label("");
            let mut boxed = p.align_box.is_some();
            if ui.checkbox(&mut boxed, i.tr("Active")).changed() {
                p.align_box = boxed.then(|| seized_core::text::BoxRules {
                    width: 20.0,
                    height: 0.0,
                    ..Default::default()
                });
            }
            ui.end_row();
            if let Some(b) = p.align_box.as_mut() {
                for (label, v) in [("Width", &mut b.width), ("Height", &mut b.height)] {
                    let l = ui.label(i.tr(label));
                    ui.add(
                        egui::DragValue::new(v)
                            .speed(0.5)
                            .range(0.0..=1000.0)
                            .suffix(" mm"),
                    )
                    .labelled_by(l.id);
                    ui.end_row();
                }
                for (label, v) in [
                    ("Text width fixed", &mut b.width_fixed),
                    ("Text height fixed", &mut b.height_fixed),
                    ("Remove line breaks", &mut b.remove_breaks),
                    ("Never hyphenate", &mut b.never_hyphenate),
                    ("Text fitting permitted", &mut b.fitting),
                ] {
                    ui.label("");
                    ui.checkbox(v, i.tr(label));
                    ui.end_row();
                }
                // DEV-054: the value as text, a QR code or the image it names, in the box.
                let l = ui.label(i.tr("Display"));
                egui::ComboBox::from_id_salt(("placed_display", &p.property, p.slot))
                    .selected_text(i.tr(p.display().name()))
                    .show_ui(ui, |ui| {
                        for d in seized_core::form::Display::ALL {
                            if *d != seized_core::form::Display::Hyperlink {
                                ui.selectable_value(&mut p.display, d.code(), i.tr(d.name()));
                            }
                        }
                    })
                    .response
                    .labelled_by(l.id);
                ui.end_row();
            }
            // GED-055: a date in its own patterns; empty takes the project's.
            let project = i.tr("Project setting").to_string();
            for (label, value, patterns) in [
                (
                    "Date format",
                    &mut p.date_format,
                    seized_core::datetime::DATE_PATTERNS,
                ),
                (
                    "Time format",
                    &mut p.time_format,
                    seized_core::datetime::TIME_PATTERNS,
                ),
            ] {
                let l = ui.label(i.tr(label));
                egui::ComboBox::from_id_salt(("placed_date", label, &p.property, p.slot))
                    .selected_text(if value.is_empty() {
                        project.clone()
                    } else {
                        value.clone()
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(value, String::new(), &project);
                        for x in patterns {
                            ui.selectable_value(value, x.to_string(), *x);
                        }
                    })
                    .response
                    .labelled_by(l.id);
                ui.end_row();
            }
        });
}

impl AppState {
    /// Moves placed property `index` of the one selected component by `d` (DEV-040).
    pub fn move_property_text(
        &mut self,
        page: seized_core::object::ObjectId,
        index: usize,
        d: Point,
    ) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let [o] = &self.selected_elements(page)[..] else {
            return Err("Select one component".into());
        };
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = seized_core::component::move_placed(doc, o, index, d);
        if changes.is_empty() {
            return Ok(());
        }
        let label = self.i18n.tr("Move property text").to_string();
        self.commit_on_page(page, label, changes)
    }

    /// Saves the arrangement of the Display tab `d` as named arrangement `name` of the
    /// project (DEV-040, DEV-041): one step; the tab then chooses it.
    pub fn save_named_arrangement(
        &mut self,
        d: &mut Display,
        name: &str,
        default: bool,
    ) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let p = self.project.as_ref().ok_or("no project is open")?;
        let changes = seized_core::project_arrangements::save(
            &p.session.doc,
            p.root,
            name,
            &d.symbol,
            &d.arrangement.properties,
            default,
        )?;
        let label = self.i18n.tr("Save property arrangement").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit(&label, changes)
            .map_err(|e| e.to_string())?;
        d.named = seized_core::project_arrangements::for_symbol(&p.session.doc, &d.symbol);
        // A project arrangement shadows the symbol's of the same name (ADR-0028).
        let named = &d.named;
        d.predefined
            .retain(|(n, _)| !named.iter().any(|x| x.name == *n));
        d.choice = ArrangementChoice::Named(name.trim().to_string());
        d.save = None;
        Ok(())
    }

    /// Resets the property arrangement of the selected components to the default (DEV-040).
    pub fn reset_property_arrangements(&mut self) -> Result<usize, String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let selected: Vec<Object> = if self.mouse_space().is_some() {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let items = self.selected_items_3d();
            items
                .iter()
                .filter_map(|id| doc.get(*id))
                .cloned()
                .collect()
        } else {
            let page = self.element_selection.page.ok_or("Select a component")?;
            let selected = self.selected_elements(page).into_iter();
            selected.filter(|o| o.class == function::CLASS).collect()
        };
        // ADR-0019: neither its own nor a chosen arrangement; the default shows.
        let none = Arrangement {
            variant: seized_core::symbol::VariantName::A,
            properties: Vec::new(),
        };
        let per: Vec<Vec<Change>> = selected
            .iter()
            .map(|o| {
                seized_core::component::choice_changes(o, &ArrangementChoice::Automatic, &none)
            })
            .filter(|c| !c.is_empty())
            .collect();
        let n = per.len();
        if n == 0 {
            return Ok(0);
        }
        let changes: Vec<Change> = per.into_iter().flatten().collect();
        let label = self.i18n.tr("Reset property arrangement").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit(&label, changes)
            .map_err(|e| e.to_string())?;
        Ok(n)
    }
}

/// The property arrangements configuration dialog (DEV-041): the project's named
/// arrangements with their symbol variant and default flag; Find filters by name, Check
/// usage counts their components, Remove unused and Delete remove them.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ConfigDialog {
    pub find: String,
    pub selected: Option<seized_core::object::ObjectId>,
    /// Usage per arrangement, once checked.
    pub usage: Option<std::collections::HashMap<seized_core::object::ObjectId, usize>>,
    /// The arrangements ticked for export (DEV-041).
    pub export: std::collections::BTreeSet<seized_core::object::ObjectId>,
    pub error: Option<String>,
}

impl AppState {
    /// Writes the named arrangements `ids` into arrangement container `file` (DEV-041
    /// Export, ADR-0103). Returns how many.
    pub fn export_arrangements(
        &self,
        ids: &std::collections::BTreeSet<seized_core::object::ObjectId>,
        file: &std::path::Path,
    ) -> Result<usize, String> {
        use seized_core::project_arrangements as pa;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let named: Vec<Named> = pa::all(doc)
            .into_iter()
            .filter(|n| ids.contains(&n.id))
            .collect();
        if named.is_empty() {
            return Err("Tick the arrangements to export".into());
        }
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        std::fs::write(file, pa::Container::of(&named).to_text())
            .map_err(|e| format!("{}: {e}", file.display()))?;
        Ok(named.len())
    }

    /// Adds the arrangements of container `file` to the project, one step (DEV-041 Import,
    /// ADR-0103): one of a name the project has for the same symbol variant is replaced; one
    /// whose name another symbol variant has is refused and nothing is imported. Returns how
    /// many. Without `overwrite` arrangements of a name the project has stay (AUTO-024).
    pub fn import_arrangements(
        &mut self,
        file: &std::path::Path,
        overwrite: bool,
    ) -> Result<usize, String> {
        use seized_core::project_arrangements as pa;
        let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let mut container = pa::Container::from_text(&text)?;
        let p = self.project.as_ref().ok_or("no project is open")?;
        let root = p.root;
        if !overwrite {
            let have: std::collections::HashSet<String> = pa::all(&p.session.doc)
                .into_iter()
                .map(|n| n.name)
                .collect();
            container
                .arrangements
                .retain(|e| !have.contains(e.name.trim()));
        }
        // A container comes from one project, its names unique: each is checked against
        // the project as it is.
        let mut changes = Vec::new();
        for e in &container.arrangements {
            changes.extend(pa::import(&p.session.doc, root, e)?);
        }
        let n = container.arrangements.len();
        let label = self.i18n.tr("Import property arrangements").to_string();
        self.commit_arrangements(&label, changes)?;
        Ok(n)
    }

    /// Applies `changes` to the project's arrangements as one step labelled `label`.
    fn commit_arrangements(&mut self, label: &str, changes: Vec<Change>) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        if changes.is_empty() {
            return Ok(());
        }
        let label = self.i18n.tr(label).to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session.commit(&label, changes).map_err(|e| e.to_string())
    }
}

/// Show the dialog; true when it closes.
pub fn config_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut ConfigDialog) -> bool {
    use seized_core::project_arrangements as pa;
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return true;
    };
    let lang = state.lang.clone();
    let find = d.find.to_lowercase();
    let rows: Vec<Named> = pa::all(doc)
        .into_iter()
        .filter(|n| {
            find.is_empty()
                || n.name.to_lowercase().contains(&find)
                || n.label(&lang).to_lowercase().contains(&find)
        })
        .collect();
    let mut changes: Option<(&str, Vec<Change>)> = None;
    let mut insert: Option<Vec<seized_core::object::ObjectId>> = None;
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut d.find).labelled_by(l.id);
    });
    egui::ScrollArea::vertical()
        .max_height(320.0)
        .show(ui, |ui| {
            egui::Grid::new("property_arrangements")
                .num_columns(8)
                .striped(true)
                .show(ui, |ui| {
                    for h in [
                        "Name",
                        "Displayed name",
                        "Symbol",
                        "Variant",
                        "Default",
                        "Default for cable connections",
                        "Usage",
                        "Export",
                    ] {
                        ui.strong(i.tr(h));
                    }
                    ui.end_row();
                    for n in &rows {
                        if ui
                            .selectable_label(d.selected == Some(n.id), &n.name)
                            .clicked()
                        {
                            d.selected = Some(n.id);
                        }
                        ui.label(n.label(&lang));
                        // ADR-0103, ADR-0256: these arrangements name no symbol.
                        let subject = match n.symbol.library.as_str() {
                            seized_core::placeholder::ARRANGEMENT_LIBRARY => {
                                Some("Placeholder object")
                            }
                            seized_core::panel_layout::PLACEMENT_ARRANGEMENT => {
                                Some("Part placement")
                            }
                            seized_core::panel_layout::PANEL_ARRANGEMENT => Some("Mounting panel"),
                            _ => None,
                        };
                        let of_items =
                            seized_core::placement3d::arranged_definition(&n.symbol.library);
                        if let Some(definition) = of_items {
                            ui.label(i.tr("Part placement (3D)"));
                            ui.label(crate::function_definitions_ui::name(i, definition));
                        } else if let Some(subject) = subject {
                            ui.label(i.tr(subject));
                            ui.label("");
                        } else {
                            ui.label(format!("{}: {}", n.symbol.library, n.symbol.number));
                            ui.label(n.symbol.variant.label());
                        }
                        let mut on = n.default;
                        if ui
                            .checkbox(&mut on, "")
                            .on_hover_text(i.tr("Default for the variant"))
                            .changed()
                        {
                            changes = Some(("Property arrangements", pa::set_default(doc, n, on)));
                        }
                        // DEV-041: only connection definition points are placed for cables.
                        let point = seized_core::definition_point::is_symbol(&n.symbol);
                        let mut cable = n.cable_default;
                        if ui
                            .add_enabled(point, egui::Checkbox::without_text(&mut cable))
                            .on_hover_text(i.tr(
                                "Used by connection definition points placed for cables and shields",
                            ))
                            .changed()
                        {
                            changes = Some((
                                "Property arrangements",
                                pa::set_cable_default(doc, n, cable),
                            ));
                        }
                        ui.label(
                            d.usage
                                .as_ref()
                                .and_then(|u| u.get(&n.id))
                                .map_or(String::new(), |u| u.to_string()),
                        );
                        let mut ticked = d.export.contains(&n.id);
                        if ui
                            .checkbox(&mut ticked, "")
                            .on_hover_text(i.tr("Export"))
                            .changed()
                        {
                            if ticked {
                                d.export.insert(n.id);
                            } else {
                                d.export.remove(&n.id);
                            }
                        }
                        ui.end_row();
                    }
                });
        });
    if rows.is_empty() {
        ui.weak(i.tr("No property arrangements saved."));
    }
    ui.horizontal(|ui| {
        if ui.button(i.tr("Check usage")).clicked() {
            d.usage = Some(
                pa::all(doc)
                    .iter()
                    .map(|n| (n.id, pa::usage(doc, n)))
                    .collect(),
            );
        }
        if ui.button(i.tr("Remove unused")).clicked() {
            changes = Some((
                "Remove unused property arrangements",
                pa::remove_unused(doc),
            ));
        }
        if ui
            .add_enabled(d.selected.is_some(), egui::Button::new(i.tr("Delete")))
            .clicked()
            && let Some(id) = d.selected.take()
        {
            changes = Some(("Delete property arrangement", vec![Change::Remove(id)]));
        }
        // DEV-041: the components using it, to locate them graphically.
        if ui
            .add_enabled(
                d.selected.is_some(),
                egui::Button::new(i.tr("Insert into search results")),
            )
            .clicked()
            && let Some(n) = pa::all(doc).into_iter().find(|n| Some(n.id) == d.selected)
        {
            insert = Some(pa::users(doc, &n));
        }
    });
    // DEV-041 Export and Import: arrangement containers (ADR-0103).
    let mut exchange: Option<bool> = None;
    ui.horizontal(|ui| {
        if ui
            .add_enabled(!d.export.is_empty(), egui::Button::new(i.tr("Export…")))
            .clicked()
        {
            exchange = Some(true);
        }
        if ui.button(i.tr("Import…")).clicked() {
            exchange = Some(false);
        }
    });
    if let Some(ids) = insert
        && let Err(e) = state.insert_into_results(&ids)
    {
        state.status = e;
    }
    let start = state.config.root.clone();
    let kind = crate::picker::FileKind::Arrangements;
    let exchanged = match exchange {
        Some(true) => state
            .picker
            .save_file(
                &start,
                &format!(
                    "arrangements.{}",
                    seized_core::project_arrangements::CONTAINER_EXT
                ),
                kind,
            )
            .map(|f| state.export_arrangements(&d.export, &f)),
        Some(false) => state
            .picker
            .open_file(&start, kind)
            .map(|f| state.import_arrangements(&f, true)),
        None => None,
    };
    match exchanged {
        Some(Ok(n)) => {
            state.status = format!("{n} {}", i.tr("property arrangement(s)"));
            d.error = None;
            d.usage = None;
        }
        Some(Err(e)) => d.error = Some(e),
        None => {}
    }
    crate::backstage::show_error(ui, &d.error);
    if let Some((label, c)) = changes {
        if let Err(e) = state.commit_arrangements(label, c) {
            state.status = e;
        }
        // Counts change with the arrangements: check again.
        d.usage = None;
    }
    ui.separator();
    ui.button(i.tr("Close")).clicked()
}
