//! Numbering dialogs (T4.11, T4.12, ADR-0038, ADR-0050; spec NUM-023, NUM-024, NUM-031,
//! NUM-033…037): the device groups' DT formats with their element editor and named schemes,
//! the identifier set, and offline device numbering with its formats and preview.

use std::collections::BTreeMap;

use eframe::egui;
use seized_core::numbering::{self as n, Counter, Element, Format, Group, Padding, Scheme};
use seized_core::numbering_offline as off;
use seized_core::object::ObjectId;
use seized_core::value::Value;

use crate::i18n::I18n;
use crate::state::AppState;

/// The numbering formats dialog (NUM-023, NUM-024): per device group whether it is numbered
/// and its format; one format open in the element editor.
#[derive(Debug, Clone, PartialEq)]
pub struct FormatsDialog {
    pub groups: Vec<(String, Group)>,
    /// The group whose format is being edited, and its selected element.
    pub editing: Option<usize>,
    pub element: Option<usize>,
    pub error: Option<String>,
    /// The project's named schemes (NUM-023) and the one being edited, if any.
    pub schemes: n::Schemes<BTreeMap<String, Group>>,
    pub scheme: Option<String>,
    /// Name and description of a new scheme or copy.
    pub name: String,
    pub description: String,
    /// The Designations tab (NUM-023) instead of the DT tab.
    pub designations_tab: bool,
    /// Per point group whether new points are numbered and their format.
    pub designations: Vec<(String, Group)>,
    /// The point group whose format is being edited.
    pub editing_designation: Option<usize>,
    pub sort_codes: bool,
    pub plc_addresses: bool,
    pub protect_terminals: bool,
    pub protect_pins: bool,
}

/// The identifiers dialog (NUM-031): the identifier sets, shipped and the project's, and the
/// chosen one's identifiers per function definition, `;` between.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct IdentifiersDialog {
    pub filter: String,
    /// Every set by name; the shipped ones cannot change.
    pub sets: n::Schemes<n::IdentifierSet>,
    /// The set chosen: new devices take its identifiers.
    pub scheme: Option<String>,
    /// The chosen set's identifiers, as edited.
    pub values: n::IdentifierSet,
    pub name: String,
    pub description: String,
    pub error: Option<String>,
}

/// The connection point designations dialog (NUM-030): per function definition up to ten
/// sets, each its designations separated by ";".
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DesignationsDialog {
    pub filter: String,
    pub definition: Option<String>,
    /// The project's sets by definition, as edited.
    pub sets: BTreeMap<String, Vec<String>>,
}

/// How many recommended sets a definition has (NUM-030).
pub const SETS: usize = 10;

/// An element's name in the editor (NUM-024: I, C, S, P, R and separators).
fn element_name(i: &I18n, e: &Element) -> String {
    match e {
        Element::Identifier => i.tr("Identifier").to_string(),
        Element::Page(_) => i.tr("Page").to_string(),
        Element::Column(_) => i.tr("Column").to_string(),
        Element::Row(_) => i.tr("Row").to_string(),
        Element::Counter(_) => i.tr("Counter").to_string(),
        Element::Separator { text } => format!("{} \"{text}\"", i.tr("Separator")),
    }
}

/// A preview of `f`: page 2, column 4, row B, the identifier K and counter 3.
fn preview(f: &Format) -> String {
    f.compose(
        &n::Parts {
            identifier: "K",
            page: "2",
            column: "4",
            row: "B",
        },
        3,
    )
}

impl FormatsDialog {
    /// The formats `settings` give a project.
    pub fn of(settings: &seized_core::settings::Settings) -> FormatsDialog {
        let online = n::Online::from_settings(settings);
        FormatsDialog {
            groups: n::GROUPS
                .iter()
                .map(|(key, _)| (key.to_string(), online.group(key)))
                .collect(),
            editing: None,
            element: None,
            error: None,
            schemes: n::read_schemes(&settings.text(n::ONLINE_SCHEMES_SETTING)),
            scheme: None,
            name: String::new(),
            description: String::new(),
            designations_tab: false,
            designations: n::DESIGNATION_GROUPS
                .iter()
                .map(|(key, _)| (key.to_string(), online.designation_group(key)))
                .collect(),
            editing_designation: None,
            sort_codes: online.sort_codes,
            plc_addresses: online.plc_addresses,
            protect_terminals: online.protect_terminals,
            protect_pins: online.protect_pins,
        }
    }

    /// Shows `groups`, those left out with the default.
    pub fn take_groups(&mut self, groups: &BTreeMap<String, Group>) {
        for (key, g) in &mut self.groups {
            *g = groups.get(key).cloned().unwrap_or_default();
        }
    }

    /// The project settings the dialog stands for; each format must pass NUM-021's rules.
    pub fn values(&self) -> Result<Vec<(&'static str, Value)>, String> {
        for (_, g) in &self.groups {
            g.format.check()?;
        }
        // NUM-023: the Designations tab.
        for (_, g) in &self.designations {
            g.format.check_designation()?;
        }
        let groups = groups_map(&self.groups);
        // The scheme being edited takes the edits too.
        let mut schemes = self.schemes.clone();
        if let Some(s) = self.scheme.as_ref().and_then(|k| schemes.get_mut(k)) {
            s.value = groups.clone();
        }
        let toml = |x: &BTreeMap<String, Group>| {
            toml::to_string(x)
                .map(Value::Text)
                .map_err(|e| e.to_string())
        };
        Ok(vec![
            (
                n::DESIGNATION_FORMATS_SETTING,
                toml(&groups_map(&self.designations))?,
            ),
            (n::SORT_CODES_SETTING, Value::Bool(self.sort_codes)),
            (n::PLC_ADDRESSES_SETTING, Value::Bool(self.plc_addresses)),
            (
                n::PROTECT_TERMINALS_SETTING,
                Value::Bool(self.protect_terminals),
            ),
            (n::PROTECT_PINS_SETTING, Value::Bool(self.protect_pins)),
            (
                n::ONLINE_SCHEMES_SETTING,
                Value::Text(n::write_schemes(&schemes)),
            ),
            (n::GROUPS_SETTING, toml(&groups)?),
        ])
    }
}

impl AppState {
    pub fn formats_dialog(&self) -> FormatsDialog {
        FormatsDialog::of(&self.settings)
    }

    /// Stores the groups' formats in the project (NUM-023); each must pass NUM-021's rules.
    pub fn save_formats(&mut self, d: &FormatsDialog) -> Result<(), String> {
        for (key, value) in d.values()? {
            if self.settings.get(key).ok() != Some(&value) {
                self.set_setting(key, value)?;
            }
        }
        Ok(())
    }

    pub fn designations_dialog(&self) -> DesignationsDialog {
        DesignationsDialog {
            sets: toml::from_str(&self.settings.text(n::DESIGNATIONS_SETTING)).unwrap_or_default(),
            ..Default::default()
        }
    }

    /// Stores the designation sets in the project (NUM-030): those that differ from the
    /// function definition's; empty sets at the end go.
    pub fn save_designations(&mut self, d: &DesignationsDialog) -> Result<(), String> {
        let lib = seized_core::function_definitions::library();
        let own = |key: &str| -> Vec<String> {
            lib.get(key).map_or_else(Vec::new, |def| {
                def.designations.iter().map(|set| set.join(";")).collect()
            })
        };
        let sets: BTreeMap<&String, Vec<String>> = d
            .sets
            .iter()
            .map(|(k, v)| {
                let mut v: Vec<String> = v.iter().map(|x| x.trim().to_string()).collect();
                while v.last().is_some_and(String::is_empty) {
                    v.pop();
                }
                (k, v)
            })
            .filter(|(k, v)| *v != own(k))
            .collect();
        let text = toml::to_string(&sets).map_err(|e| e.to_string())?;
        self.set_setting(n::DESIGNATIONS_SETTING, Value::Text(text))
    }

    pub fn identifiers_dialog(&self) -> IdentifiersDialog {
        let (scheme, values) = n::active_identifier_set(&self.settings);
        IdentifiersDialog {
            sets: n::identifier_sets(&self.settings),
            scheme: Some(scheme),
            values,
            ..Default::default()
        }
    }

    /// Stores the project's identifier sets and the one chosen (NUM-031); empty entries go,
    /// and the shipped sets are never stored.
    pub fn save_identifiers(&mut self, d: &IdentifiersDialog) -> Result<(), String> {
        let shipped = n::shipped_identifier_sets();
        let mut own: n::Schemes<n::IdentifierSet> = d
            .sets
            .iter()
            .filter(|(k, _)| !shipped.contains_key(*k))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        if let Some(s) = d.scheme.as_ref().and_then(|k| own.get_mut(k)) {
            s.value = d.values.clone();
        }
        for s in own.values_mut() {
            s.value.retain(|_, v| !v.trim().is_empty());
        }
        let text = n::write_schemes(&own);
        if text != self.settings.text(n::IDENTIFIER_SCHEMES_SETTING) {
            self.set_setting(n::IDENTIFIER_SCHEMES_SETTING, Value::Text(text))?;
        }
        let chosen = d
            .scheme
            .clone()
            .unwrap_or_else(|| n::LEGACY_IDENTIFIER_SET.to_string());
        self.set_setting(n::IDENTIFIER_SET_SETTING, Value::Text(chosen))
    }
}

fn groups_map(groups: &[(String, Group)]) -> BTreeMap<String, Group> {
    groups.iter().cloned().collect()
}

/// What a scheme toolbar asked for (NUM-023, NUM-036).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum SchemeAsk {
    Select(String),
    New,
    Copy,
    Delete,
    /// Import, from the toolbar of this id.
    Import(String),
    /// The scheme an import would have replaced is replaced (NEWS-009).
    Overwrite,
    Export,
}

/// A scheme file whose name the schemes already have (NEWS-009), until the user decided.
#[derive(Debug, Clone, PartialEq)]
pub struct UndecidedImport {
    /// The toolbar asking.
    toolbar: String,
    name: String,
    text: String,
}

/// A scheme selector with its toolbar (NUM-023, NUM-036): New and Copy take the name and
/// description typed beside them; import and export only with `exchange`; `fixed` schemes
/// cannot be deleted.
#[allow(clippy::too_many_arguments)]
pub(crate) fn scheme_toolbar(
    ui: &mut egui::Ui,
    state: &AppState,
    i: &I18n,
    id: &str,
    names: &[String],
    selected: Option<&str>,
    name: &mut String,
    description: &mut String,
    exchange: bool,
    fixed: &[&str],
) -> Option<SchemeAsk> {
    let mut ask = None;
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Scheme"));
        egui::ComboBox::from_id_salt(id)
            .selected_text(selected.unwrap_or(i.tr("(none)")))
            .show_ui(ui, |ui| {
                for n in names {
                    if ui
                        .selectable_label(Some(n.as_str()) == selected, n)
                        .clicked()
                    {
                        ask = Some(SchemeAsk::Select(n.clone()));
                    }
                }
            })
            .response
            .labelled_by(l.id);
        if ui
            .add_enabled(
                selected.is_some_and(|s| !fixed.contains(&s)),
                egui::Button::new(i.tr("Delete scheme")),
            )
            .clicked()
        {
            ask = Some(SchemeAsk::Delete);
        }
        if exchange {
            if ui.button(i.tr("Import…")).clicked() {
                ask = Some(SchemeAsk::Import(id.to_string()));
            }
            if ui
                .add_enabled(selected.is_some(), egui::Button::new(i.tr("Export…")))
                .clicked()
            {
                ask = Some(SchemeAsk::Export);
            }
        }
    });
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Scheme name"));
        ui.add(egui::TextEdit::singleline(name).desired_width(120.0))
            .labelled_by(l.id);
        let l = ui.label(i.tr("Description"));
        ui.add(egui::TextEdit::singleline(description).desired_width(200.0))
            .labelled_by(l.id);
        let free = !name.trim().is_empty() && !names.iter().any(|x| x == name.trim());
        if ui
            .add_enabled(free, egui::Button::new(i.tr("New scheme")))
            .clicked()
        {
            ask = Some(SchemeAsk::New);
        }
        if ui
            .add_enabled(
                free && selected.is_some(),
                egui::Button::new(i.tr("Copy scheme")),
            )
            .clicked()
        {
            ask = Some(SchemeAsk::Copy);
        }
    });
    let undecided = state.undecided_import.borrow().clone();
    if let Some(u) = undecided.filter(|u| u.toolbar == id) {
        match crate::widgets::ask_overwrite(ui, i, &u.name) {
            Some(true) => ask = Some(SchemeAsk::Overwrite),
            Some(false) => *state.undecided_import.borrow_mut() = None,
            None => {}
        }
    }
    ask
}

/// Carries out a scheme toolbar's `ask` on `schemes`; `current` is what the dialog shows,
/// which the selected scheme keeps. The value to show next, when it changes.
#[allow(clippy::too_many_arguments)]
pub(crate) fn scheme_action<T>(
    state: &AppState,
    ask: SchemeAsk,
    schemes: &mut n::Schemes<T>,
    selected: &mut Option<String>,
    name: &mut String,
    description: &mut String,
    current: &T,
    valid: fn(&T) -> Result<(), String>,
) -> Result<Option<T>, String>
where
    T: Clone + serde::Serialize + serde::de::DeserializeOwned,
{
    if let Some(s) = selected.as_ref().and_then(|k| schemes.get_mut(k)) {
        s.value = current.clone();
    }
    fn add<T>(
        schemes: &mut n::Schemes<T>,
        selected: &mut Option<String>,
        key: String,
        s: Scheme<T>,
    ) {
        schemes.insert(key.clone(), s);
        *selected = Some(key);
    }
    match ask {
        SchemeAsk::Select(k) => {
            let v = schemes.get(&k).map(|s| s.value.clone());
            *selected = Some(k);
            Ok(v)
        }
        SchemeAsk::New => {
            let s = Scheme {
                description: std::mem::take(description),
                value: current.clone(),
            };
            add(
                schemes,
                selected,
                std::mem::take(name).trim().to_string(),
                s,
            );
            Ok(None)
        }
        SchemeAsk::Copy => {
            let src = selected
                .as_ref()
                .and_then(|k| schemes.get(k))
                .cloned()
                .ok_or("Choose a scheme")?;
            let d = std::mem::take(description);
            let s = Scheme {
                description: if d.is_empty() { src.description } else { d },
                value: src.value.clone(),
            };
            add(
                schemes,
                selected,
                std::mem::take(name).trim().to_string(),
                s,
            );
            Ok(Some(src.value))
        }
        SchemeAsk::Delete => {
            if let Some(k) = selected.take() {
                schemes.remove(&k);
            }
            Ok(None)
        }
        SchemeAsk::Overwrite => {
            let Some(u) = state.undecided_import.take() else {
                return Ok(None);
            };
            let (key, s) = n::import_scheme::<T>(&u.text)?;
            let v = s.value.clone();
            add(schemes, selected, key, s);
            Ok(Some(v))
        }
        SchemeAsk::Import(toolbar) => {
            *state.undecided_import.borrow_mut() = None;
            let Some(path) = state
                .picker
                .open_file(&state.projects_dir, crate::picker::FileKind::Scheme)
            else {
                return Ok(None);
            };
            let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
            let (key, s) = n::import_scheme::<T>(&text)?;
            valid(&s.value)?;
            if schemes.contains_key(&key) {
                *state.undecided_import.borrow_mut() = Some(UndecidedImport {
                    toolbar,
                    name: key,
                    text,
                });
                return Ok(None);
            }
            let v = s.value.clone();
            add(schemes, selected, key, s);
            Ok(Some(v))
        }
        SchemeAsk::Export => {
            let key = selected.clone().ok_or("Choose a scheme")?;
            let s = schemes.get(&key).ok_or("Choose a scheme")?;
            if let Some(path) = state.picker.save_file(
                &state.projects_dir,
                &format!("{key}.toml"),
                crate::picker::FileKind::Scheme,
            ) {
                std::fs::write(path, n::export_scheme(&key, s)).map_err(|e| e.to_string())?;
            }
            Ok(None)
        }
    }
}

fn valid_groups(groups: &BTreeMap<String, Group>) -> Result<(), String> {
    groups.values().try_for_each(|g| g.format.check())
}

/// The numbering formats dialog; true when it closes.
pub fn formats_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut FormatsDialog,
) -> bool {
    match formats_editor(state, ui, i, d) {
        Some(true) => match state.save_formats(d) {
            Ok(()) => true,
            Err(e) => {
                d.error = Some(i.tr(&e).to_string());
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

/// The formats and their schemes; whether OK or Cancel was chosen.
pub(crate) fn formats_editor(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut FormatsDialog,
) -> Option<bool> {
    let names: Vec<String> = d.schemes.keys().cloned().collect();
    if let Some(ask) = scheme_toolbar(
        ui,
        state,
        i,
        "online_scheme",
        &names,
        d.scheme.as_deref(),
        &mut d.name,
        &mut d.description,
        true,
        &[],
    ) {
        let current = groups_map(&d.groups);
        match scheme_action(
            state,
            ask,
            &mut d.schemes,
            &mut d.scheme,
            &mut d.name,
            &mut d.description,
            &current,
            valid_groups,
        ) {
            Ok(Some(groups)) => {
                // Every group, those the scheme leaves out with the default.
                d.take_groups(&groups);
                d.editing = None;
                d.element = None;
            }
            Ok(None) => {}
            Err(e) => d.error = Some(i.tr(&e).to_string()),
        }
    }
    if let Some(desc) = d
        .scheme
        .as_ref()
        .and_then(|k| d.schemes.get(k))
        .map(|s| s.description.clone())
        .filter(|x| !x.is_empty())
    {
        ui.weak(desc);
    }
    ui.separator();
    ui.horizontal(|ui| {
        ui.selectable_value(&mut d.designations_tab, false, i.tr("DT"));
        ui.selectable_value(&mut d.designations_tab, true, i.tr("Designations"));
    });
    if d.designations_tab {
        designations_tab(ui, i, d);
    } else {
        dt_tab(ui, i, d);
    }
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    crate::app::ok_cancel(ui, i, "OK")
}

/// The Designations tab (NUM-023): per point group whether new points are numbered and its
/// format; terminal sort codes and the PE/N/SH protection.
fn designations_tab(ui: &mut egui::Ui, i: &I18n, d: &mut FormatsDialog) {
    egui::Grid::new("designation_groups")
        .num_columns(3)
        .show(ui, |ui| {
            for (k, (key, g)) in d.designations.iter_mut().enumerate() {
                let name = n::DESIGNATION_GROUPS
                    .iter()
                    .find(|(x, _)| x == key)
                    .map_or(key.as_str(), |(_, name)| name);
                ui.checkbox(&mut g.enabled, i.tr(name))
                    .on_hover_text(i.tr("New ones take the next free designation of their device"));
                ui.monospace(designation_preview(&g.format));
                if ui.button(i.tr("Edit…")).clicked() {
                    d.editing_designation = Some(k);
                    d.element = None;
                }
                ui.end_row();
            }
        });
    ui.checkbox(&mut d.plc_addresses, i.tr("PLC addresses"))
        .on_hover_text(i.tr("New PLC connection points take the next free address of their CPU"));
    ui.checkbox(&mut d.sort_codes, i.tr("Terminal sort codes"))
        .on_hover_text(i.tr(
        "New terminals of a strip with sort codes take the next sort code, so they go to its end",
    ));
    ui.checkbox(
        &mut d.protect_terminals,
        i.tr("Do not modify PE, N and SH terminals"),
    );
    ui.checkbox(&mut d.protect_pins, i.tr("Do not modify PE, N and SH pins"));
    if let Some(k) = d.editing_designation
        && let Some((_, g)) = d.designations.get_mut(k)
    {
        ui.separator();
        format_editor_for(ui, i, &mut g.format, &mut d.element, false, true);
    }
}

/// A designation format's preview: page 2, column 4, row B, counter 3.
fn designation_preview(f: &Format) -> String {
    f.compose(
        &n::Parts {
            identifier: "",
            page: "2",
            column: "4",
            row: "B",
        },
        3,
    )
}

/// The DT tab (NUM-023): per device group whether it is numbered and its format.
fn dt_tab(ui: &mut egui::Ui, i: &I18n, d: &mut FormatsDialog) {
    egui::Grid::new("numbering_groups")
        .num_columns(3)
        .show(ui, |ui| {
            for (k, (key, g)) in d.groups.iter_mut().enumerate() {
                let name = n::GROUPS
                    .iter()
                    .find(|(x, _)| x == key)
                    .map_or(key.as_str(), |(_, name)| name);
                ui.checkbox(&mut g.enabled, i.tr(name)).on_hover_text(
                    i.tr("Numbered on insertion; unticked, the counter is not advanced"),
                );
                ui.monospace(preview(&g.format));
                if ui.button(i.tr("Edit…")).clicked() {
                    d.editing = Some(k);
                    d.element = None;
                }
                ui.end_row();
            }
        });
    if let Some(k) = d.editing
        && let Some((_, g)) = d.groups.get_mut(k)
    {
        ui.separator();
        format_editor(ui, i, &mut g.format, &mut d.element, false);
    }
}

/// The DT format editor (NUM-024): the elements in order with add, delete, up and down; the
/// selected one's minimum digits, filler, start value and alphabet; keep prefix and keep
/// letter elements; a preview and the rules' verdict. `offline` adds the offline counters'
/// options (NUM-036): by columns, page counter, subcounter, and keep counter.
fn format_editor(
    ui: &mut egui::Ui,
    i: &I18n,
    f: &mut Format,
    selected: &mut Option<usize>,
    offline: bool,
) {
    format_editor_for(ui, i, f, selected, offline, false);
}

/// The format editor; `designation` checks the rules of designation formats, which need no
/// identifier (NUM-023).
fn format_editor_for(
    ui: &mut egui::Ui,
    i: &I18n,
    f: &mut Format,
    selected: &mut Option<usize>,
    offline: bool,
    designation: bool,
) {
    ui.horizontal(|ui| {
        ui.menu_button(i.tr("Add"), |ui| {
            let add: [(&str, Element); 6] = [
                ("Identifier", Element::Identifier),
                (
                    "Page",
                    Element::Page(Padding {
                        digits: 1,
                        filler: '0',
                    }),
                ),
                (
                    "Column",
                    Element::Column(Padding {
                        digits: 1,
                        filler: '0',
                    }),
                ),
                (
                    "Row",
                    Element::Row(Padding {
                        digits: 1,
                        filler: '0',
                    }),
                ),
                ("Counter", Element::Counter(Counter::default())),
                ("Separator", Element::Separator { text: ".".into() }),
            ];
            for (label, e) in add {
                if ui.button(i.tr(label)).clicked() {
                    // Before the counter, which stays last.
                    let at = f
                        .elements
                        .iter()
                        .position(|x| matches!(x, Element::Counter(_)))
                        .filter(|_| !matches!(e, Element::Counter(_)))
                        .unwrap_or(f.elements.len());
                    f.elements.insert(at, e);
                    *selected = Some(at);
                    ui.close();
                }
            }
        });
        if ui
            .add_enabled(selected.is_some(), egui::Button::new(i.tr("Delete")))
            .clicked()
            && let Some(k) = *selected
            && k < f.elements.len()
        {
            f.elements.remove(k);
            *selected = None;
        }
        if ui
            .add_enabled(
                selected.is_some_and(|k| k > 0),
                egui::Button::new(i.tr("Up")),
            )
            .clicked()
            && let Some(k) = *selected
        {
            f.elements.swap(k, k - 1);
            *selected = Some(k - 1);
        }
        if ui
            .add_enabled(
                selected.is_some_and(|k| k + 1 < f.elements.len()),
                egui::Button::new(i.tr("Down")),
            )
            .clicked()
            && let Some(k) = *selected
        {
            f.elements.swap(k, k + 1);
            *selected = Some(k + 1);
        }
    });
    ui.horizontal_wrapped(|ui| {
        for (k, e) in f.elements.iter().enumerate() {
            if ui
                .selectable_label(*selected == Some(k), element_name(i, e))
                .clicked()
            {
                *selected = Some(k);
            }
        }
    });
    if let Some(e) = selected.and_then(|k| f.elements.get_mut(k)) {
        let padding = |ui: &mut egui::Ui, p: &mut Padding| {
            let l = ui.label(i.tr("Minimum digits"));
            ui.add(egui::DragValue::new(&mut p.digits).range(0..=9))
                .labelled_by(l.id);
            let l = ui.label(i.tr("Filler"));
            let mut text = p.filler.to_string();
            if ui
                .add(egui::TextEdit::singleline(&mut text).desired_width(20.0))
                .labelled_by(l.id)
                .changed()
                && let Some(c) = text.chars().last()
            {
                p.filler = c;
            }
        };
        ui.horizontal(|ui| match e {
            Element::Page(p) | Element::Column(p) | Element::Row(p) => padding(ui, p),
            Element::Counter(c) => {
                padding(ui, &mut c.padding);
                let l = ui.label(i.tr("Start value"));
                ui.add(egui::DragValue::new(&mut c.start).range(0..=99999))
                    .labelled_by(l.id);
                let mut alphanumeric = !c.alphabet.is_empty();
                if ui
                    .checkbox(&mut alphanumeric, i.tr("Alphanumeric counter"))
                    .changed()
                {
                    c.alphabet = if alphanumeric {
                        "ABCDEFGHIJKLMNOPQRSTUVWXYZ".into()
                    } else {
                        String::new()
                    };
                }
                if alphanumeric {
                    let l = ui.label(i.tr("Alphabet"));
                    ui.text_edit_singleline(&mut c.alphabet).labelled_by(l.id);
                }
                if offline {
                    ui.checkbox(&mut c.by_columns, i.tr("By columns"))
                        .on_hover_text(i.tr("Consecutive by columns, else by rows"));
                    ui.checkbox(&mut c.per_page, i.tr("Page counter"))
                        .on_hover_text(i.tr("Restarts at the start value on each page"));
                    ui.checkbox(&mut c.subcounter, i.tr("Counter is a subcounter"))
                        .on_hover_text(
                            i.tr("Restarts at the start value whenever the other parts change"),
                        );
                }
            }
            Element::Separator { text } => {
                let l = ui.label(i.tr("Characters"));
                ui.text_edit_singleline(text).labelled_by(l.id);
            }
            Element::Identifier => {
                ui.weak(i.tr("From the identifier set, else the symbol's letters"));
            }
        });
    }
    ui.checkbox(&mut f.keep_prefix, i.tr("Keep prefix"));
    ui.checkbox(&mut f.keep_letters, i.tr("Keep letter elements of counter"));
    if offline {
        ui.checkbox(&mut f.keep_counter, i.tr("Keep counter"))
            .on_hover_text(i.tr("The old counter stays; only the other parts are renumbered"));
    }
    ui.horizontal(|ui| {
        ui.label(i.tr("Preview"));
        ui.monospace(preview(f));
    });
    let verdict = if designation {
        f.check_designation()
    } else {
        f.check()
    };
    if let Err(e) = verdict {
        ui.colored_label(ui.visuals().error_fg_color, i.tr(&e));
    }
}

/// The identifiers dialog (NUM-031): the function definitions, searchable, each with its
/// identifiers; true when it closes.
pub fn identifiers_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut IdentifiersDialog,
) -> bool {
    let lib = seized_core::function_definitions::library();
    let shipped = n::shipped_identifier_sets();
    let fixed: Vec<&str> = shipped.keys().map(String::as_str).collect();
    let names: Vec<String> = d.sets.keys().cloned().collect();
    if let Some(ask) = scheme_toolbar(
        ui,
        state,
        i,
        "identifier_sets",
        &names,
        d.scheme.as_deref(),
        &mut d.name,
        &mut d.description,
        true,
        &fixed,
    ) {
        match identifier_set_action(state, ask, d, &fixed) {
            Ok(()) => d.error = None,
            Err(e) => d.error = Some(i.tr(&e).to_string()),
        }
    }
    if let Some(desc) = d
        .scheme
        .as_ref()
        .and_then(|k| d.sets.get(k))
        .map(|s| s.description.clone())
        .filter(|x| !x.is_empty())
    {
        ui.weak(i.tr(&desc));
    }
    // A shipped set is shown but not edited: copy it to change it.
    let editable = d.scheme.as_deref().is_some_and(|k| !fixed.contains(&k));
    ui.separator();
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut d.filter).labelled_by(l.id);
    });
    let filter = d.filter.to_lowercase();
    egui::ScrollArea::vertical()
        .max_height(360.0)
        .show(ui, |ui| {
            egui::Grid::new("identifier_set")
                .num_columns(2)
                .striped(true)
                .show(ui, |ui| {
                    let own = state
                        .session()
                        .map(|s| seized_core::own_definitions::in_document(&s.doc))
                        .unwrap_or_default();
                    for def in lib
                        .definitions
                        .iter()
                        .chain(own)
                        .filter(|x| !x.deprecated)
                        .filter(|x| {
                            filter.is_empty() || x.path.join(" ").to_lowercase().contains(&filter)
                        })
                        .take(200)
                    {
                        let l = ui.label(format!("{} – {}", i.tr(&def.path[2]), def.name()));
                        let v = d
                            .values
                            .entry(seized_core::own_definitions::settings_key(&def.key).to_string())
                            .or_default();
                        ui.add_enabled(
                            editable,
                            egui::TextEdit::singleline(v).desired_width(100.0),
                        )
                        .labelled_by(l.id);
                        ui.end_row();
                    }
                });
        });
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            if let Err(e) = state.save_identifiers(d) {
                d.error = Some(i.tr(&e).to_string());
                return false;
            }
            true
        }
        Some(false) => true,
        None => false,
    }
}

/// Carries out the identifiers dialog's scheme toolbar `ask` (NUM-031); nothing may replace
/// or delete a shipped set.
fn identifier_set_action(
    state: &AppState,
    ask: SchemeAsk,
    d: &mut IdentifiersDialog,
    fixed: &[&str],
) -> Result<(), String> {
    // The shown values belong to the chosen set only when it can change.
    let current = match d.scheme.as_deref() {
        Some(k) if fixed.contains(&k) => d.sets[k].value.clone(),
        _ => d.values.clone(),
    };
    let mut sets = d.sets.clone();
    let mut chosen = d.scheme.clone();
    scheme_action(
        state,
        ask,
        &mut sets,
        &mut chosen,
        &mut d.name,
        &mut d.description,
        &current,
        |_| Ok(()),
    )?;
    let undecided = state
        .undecided_import
        .borrow()
        .as_ref()
        .map(|u| u.name.clone());
    if undecided.is_some_and(|n| fixed.contains(&n.as_str())) {
        *state.undecided_import.borrow_mut() = None;
        return Err("A shipped identifier set cannot change".into());
    }
    if fixed.iter().any(|k| sets.get(*k) != d.sets.get(*k)) {
        return Err("A shipped identifier set cannot change".into());
    }
    d.values = chosen
        .as_ref()
        .and_then(|k| sets.get(k))
        .map(|s| s.value.clone())
        .unwrap_or_default();
    d.sets = sets;
    d.scheme = chosen;
    Ok(())
}

/// The designations dialog: a searchable list of function definitions and the chosen one's
/// ten sets; true when it closes.
pub fn designations_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut DesignationsDialog,
) -> bool {
    let lib = seized_core::function_definitions::library();
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut d.filter).labelled_by(l.id);
    });
    let filter = d.filter.to_lowercase();
    ui.horizontal_top(|ui| {
        egui::ScrollArea::vertical()
            .id_salt("designation_definitions")
            .max_height(320.0)
            .max_width(300.0)
            .show(ui, |ui| {
                for def in lib
                    .definitions
                    .iter()
                    .filter(|x| !x.deprecated && x.point_count().is_some_and(|n| n > 0))
                    .filter(|x| {
                        filter.is_empty() || x.path.join(" ").to_lowercase().contains(&filter)
                    })
                    .take(200)
                {
                    let on = d.definition.as_deref() == Some(def.key.as_str());
                    if ui
                        .selectable_label(on, format!("{} – {}", i.tr(&def.path[2]), def.name()))
                        .clicked()
                    {
                        d.definition = Some(def.key.clone());
                    }
                }
            });
        ui.add_space(12.0);
        ui.vertical(|ui| {
            let Some(key) = d.definition.clone() else {
                ui.weak(i.tr("Choose a function definition"));
                return;
            };
            let def = lib.get(&key);
            let sets = d.sets.entry(key).or_insert_with(|| {
                def.map_or_else(Vec::new, |x| {
                    x.designations.iter().map(|set| set.join(";")).collect()
                })
            });
            sets.resize(SETS, String::new());
            egui::Grid::new("designation_sets")
                .num_columns(2)
                .show(ui, |ui| {
                    for (k, set) in sets.iter_mut().enumerate() {
                        let l = ui.label(format!("{}", k + 1));
                        ui.text_edit_singleline(set).labelled_by(l.id);
                        ui.end_row();
                    }
                });
            ui.weak(i.tr(
                "One set per row, its designations separated by \";\", in connection point order",
            ));
        });
    });
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            if let Err(e) = state.save_designations(d) {
                state.status = e;
                return false;
            }
            true
        }
        Some(false) => true,
        None => false,
    }
}

/// The offline numbering dialog (NUM-033…037): per identifier of the range its format,
/// whether it is numbered, only marked devices, start value, increment and group; the
/// offline formats; then the editable preview.
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceNumberingDialog {
    /// The functions of the range as chosen (NUM-033).
    pub range: Vec<ObjectId>,
    /// "Apply to entire project": every function instead.
    pub entire_project: bool,
    /// How many devices the range holds.
    pub devices: usize,
    pub rows: Vec<off::Row>,
    /// "Preview of result": OK shows the preview before numbering.
    pub preview: bool,
    /// Leave the devices numbered using PLC data as they are (NUM-035, NUM-039).
    pub skip_plc: bool,
    /// The preview once shown (NUM-037).
    pub proposals: Option<Vec<off::Proposal>>,
    /// The offline formats (NUM-036), the one being edited, its element, and a new one's name.
    pub formats: n::Schemes<Format>,
    pub format: Option<String>,
    pub element: Option<usize>,
    pub name: String,
    pub description: String,
    pub error: Option<String>,
    /// A new DT copied from the preview, to paste into others (NUM-037).
    pub copied_dt: Option<String>,
}

impl AppState {
    /// The range offline numbering takes from the selection (NUM-033): the components
    /// selected in the editor, else the pages selected in the page navigator, else (the
    /// project selected, or nothing) the whole project.
    pub fn numbering_range(&self) -> Vec<ObjectId> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        if self.has_element_selection() && self.editor_has_keys() {
            return off::functions(
                doc,
                off::Range::Functions(
                    &self
                        .element_selection
                        .ids
                        .iter()
                        .copied()
                        .collect::<Vec<_>>(),
                ),
            );
        }
        let pages: Vec<ObjectId> = self
            .selection()
            .into_iter()
            .filter(|id| {
                doc.get(*id)
                    .is_some_and(|o| o.class == seized_core::props::class::PAGE)
            })
            .collect();
        if pages.is_empty() {
            off::functions(doc, off::Range::Project)
        } else {
            off::functions(doc, off::Range::Pages(&pages))
        }
    }

    /// The numbering dialog for `range` (NUM-035): a row per identifier of its devices, as
    /// last used.
    pub fn device_numbering_dialog(
        &self,
        range: Vec<ObjectId>,
    ) -> Result<DeviceNumberingDialog, String> {
        let mut d = DeviceNumberingDialog {
            range,
            entire_project: false,
            devices: 0,
            rows: Vec::new(),
            preview: true,
            skip_plc: true,
            proposals: None,
            formats: off::formats(&self.settings),
            format: None,
            element: None,
            name: String::new(),
            description: String::new(),
            error: None,
            copied_dt: None,
        };
        self.numbering_rows(&mut d)?;
        Ok(d)
    }

    fn numbering_devices(&self, d: &DeviceNumberingDialog) -> Result<Vec<off::Device>, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let range = if d.entire_project {
            off::functions(doc, off::Range::Project)
        } else {
            d.range.clone()
        };
        let c = self.completion();
        // A cable named after its source and target has no counter of its own: a number would
        // land in one of the two device tags. The cable numbering names it.
        let by_ends = self.cables_named_by_ends();
        // NUM-035: the function filter applies to main functions.
        Ok(off::devices(doc, &range, &c)
            .into_iter()
            .filter(|x| {
                by_ends.is_empty()
                    || !doc.get(x.main).is_some_and(|o| {
                        by_ends.contains(&seized_core::function::Function(o).device_tag(&c.syntax))
                    })
            })
            .filter(|x| doc.get(x.main).is_some_and(|o| self.function_visible(o)))
            // PRJ-076: the user's working section, as wide as the project is asked for.
            .filter(|x| self.in_section(x.main))
            // NUM-039: what PLC-data numbering numbered stays, unless asked otherwise.
            .filter(|x| {
                !d.skip_plc
                    || !x
                        .functions
                        .iter()
                        .filter_map(|f| doc.get(*f))
                        .any(seized_core::plc_numbering::numbered)
            })
            .collect())
    }

    /// FLU-020: whether the project tags fluid devices after ISO 1219-2, whose items the
    /// numbering then counts.
    fn iso_fluid_tags(&self) -> bool {
        self.settings
            .bool(seized_core::fluid_tag::MEDIA_CODE_SETTING)
    }

    /// The rows for the dialog's range, keeping those already edited.
    pub(crate) fn numbering_rows(&self, d: &mut DeviceNumberingDialog) -> Result<(), String> {
        let devices = self.numbering_devices(d)?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut rows = off::rows(&self.settings, doc, &devices, self.iso_fluid_tags());
        for r in &mut rows {
            if let Some(old) = d
                .rows
                .iter()
                .find(|x| (x.fluid, &x.identifier) == (r.fluid, &r.identifier))
            {
                *r = old.clone();
            }
            if !d.formats.contains_key(&r.format) {
                r.format = off::DEFAULT_FORMAT.into();
            }
        }
        d.devices = devices.len();
        d.rows = rows;
        Ok(())
    }

    /// Numbers every device of the project with the online formats of its device group
    /// (TRN-038); groups not numbered online keep their numbers. How many changed.
    pub fn renumber_as_online(&mut self) -> Result<usize, String> {
        use seized_core::device_structure::DeviceCategory;
        let mut d = self.device_numbering_dialog(Vec::new())?;
        d.entire_project = true;
        self.numbering_rows(&mut d)?;
        let online = n::Online::from_settings(&self.settings);
        let devices = self.numbering_devices(&d)?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        // Offline numbering goes by identifier: the letters say which group a device is of.
        let iso_fluid = self.iso_fluid_tags();
        let mut group_of = BTreeMap::new();
        for x in &devices {
            let Some(o) = doc.get(x.main) else { continue };
            let group = n::group_of(DeviceCategory::of_function(o));
            for r in off::rows(&self.settings, doc, std::slice::from_ref(x), iso_fluid) {
                group_of.entry((r.fluid, r.identifier)).or_insert(group);
            }
        }
        for row in &mut d.rows {
            let key = group_of
                .get(&(row.fluid, row.identifier.clone()))
                .copied()
                .unwrap_or("general");
            let group = online.group(key);
            let label = n::GROUPS
                .iter()
                .find(|(k, _)| *k == key)
                .map_or(key, |(_, label)| *label);
            let name = format!("{label} (online)");
            let new = if row.fluid {
                // Items after ISO 1219-2 are counted, not formatted (FLU-020).
                off::Row::fluid(&row.identifier)
            } else {
                off::Row {
                    // Offline numbering takes the start value from its row.
                    start: group.format.counter().map_or(1, |c| c.start),
                    ..off::Row::new(&row.identifier)
                }
            };
            *row = off::Row {
                format: name.clone(),
                enabled: group.enabled,
                ..new
            };
            d.formats.insert(
                name,
                n::Scheme {
                    description: String::new(),
                    value: group.format,
                },
            );
        }
        let proposals = self.numbering_preview(&d)?;
        self.apply_device_numbering(&d, &proposals)
    }

    /// The preview of the dialog's numbering (NUM-037).
    pub fn numbering_preview(
        &self,
        d: &DeviceNumberingDialog,
    ) -> Result<Vec<off::Proposal>, String> {
        let devices = self.numbering_devices(d)?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        Ok(off::plan(
            doc,
            &devices,
            &d.rows,
            &d.formats,
            &self.page_structure,
            self.iso_fluid_tags(),
        ))
    }

    /// Numbers the devices as `proposals` say, in one step; nested devices and adopting
    /// functions follow (NUM-034). The dialog's rows and formats are kept for next time.
    pub fn apply_device_numbering(
        &mut self,
        d: &DeviceNumberingDialog,
        proposals: &[off::Proposal],
    ) -> Result<usize, String> {
        if let Some(e) = proposals.iter().find_map(|p| p.error.as_ref()) {
            return Err(e.clone());
        }
        let formats: n::Schemes<Format> = d
            .formats
            .iter()
            .filter(|(k, s)| k.as_str() != off::DEFAULT_FORMAT || s.value != Format::default())
            .map(|(k, s)| (k.clone(), s.clone()))
            .collect();
        for (k, s) in &d.formats {
            s.value.check().map_err(|e| format!("{k}: {e}"))?;
        }
        let text = n::write_schemes(&formats);
        if text != self.settings.text(off::FORMATS_SETTING) {
            self.set_setting(off::FORMATS_SETTING, Value::Text(text))?;
        }
        let rows = off::rows_text(&self.settings, &d.rows);
        if rows != self.settings.text(off::ROWS_SETTING) {
            self.set_setting(off::ROWS_SETTING, Value::Text(rows))?;
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = off::changes(doc, proposals, &self.completion().inheritance);
        let pages = off::pages(doc, proposals);
        let n = proposals.iter().filter(|p| p.new != p.old).count();
        if n > 0 {
            self.commit_page_structure_edit(
                &format!("Number {n} device(s)"),
                seized_core::command::Edit {
                    user: changes,
                    system: Vec::new(),
                },
                &pages,
            )?;
        }
        self.status = format!("{n} {}", self.i18n.tr("device(s) numbered"));
        Ok(n)
    }
}

fn valid_format(f: &Format) -> Result<(), String> {
    f.check()
}

/// The cells every row has: numbered, only marked devices, start value and increment.
fn row_values(ui: &mut egui::Ui, i: &I18n, r: &mut off::Row, label: &egui::Response) {
    ui.checkbox(&mut r.enabled, "").labelled_by(label.id);
    ui.checkbox(&mut r.only_marked, "")
        .labelled_by(label.id)
        .on_hover_text(i.tr("Only the devices flagged \"?\""));
    ui.add(egui::DragValue::new(&mut r.start).range(0..=999_999))
        .labelled_by(label.id);
    ui.add(egui::DragValue::new(&mut r.increment).range(1..=999_999))
        .labelled_by(label.id);
}

/// The offline numbering dialog; true when it closes.
pub fn device_numbering_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut DeviceNumberingDialog,
) -> bool {
    if d.proposals.is_some() {
        return preview_ui(state, ui, i, d);
    }
    ui.horizontal(|ui| {
        ui.label(format!("{} {}", d.devices, i.tr("device(s) in the range")));
        if ui
            .checkbox(&mut d.entire_project, i.tr("Apply to entire project"))
            .changed()
            && let Err(e) = state.numbering_rows(d)
        {
            d.error = Some(e);
        }
    });
    // NUM-035: the function filter, shared with the device navigator.
    let out = crate::filter_ui::selector(ui, i, "numbering", &mut state.function_filter);
    let refilter = out.activate.is_some() || out.quick;
    crate::filter_ui::apply_selector(state, crate::filter_ui::FilterTarget::Functions, out);
    if refilter && let Err(e) = state.numbering_rows(d) {
        d.error = Some(e);
    }
    let names: Vec<String> = d.formats.keys().cloned().collect();
    egui::ScrollArea::vertical()
        .id_salt("numbering_rows")
        .max_height(260.0)
        .show(ui, |ui| {
            egui::Grid::new("numbering_rows")
                .num_columns(7)
                .striped(true)
                .show(ui, |ui| {
                    for h in [
                        "Identifier",
                        "Format",
                        "Number",
                        "Only marked",
                        "Start value",
                        "Increment",
                        "Group",
                    ] {
                        ui.strong(i.tr(h));
                    }
                    ui.end_row();
                    for (k, r) in d.rows.iter_mut().enumerate() {
                        if r.fluid {
                            continue;
                        }
                        let l = ui.label(&r.identifier);
                        egui::ComboBox::from_id_salt(("numbering_format", k))
                            .selected_text(&r.format)
                            .show_ui(ui, |ui| {
                                for n in &names {
                                    ui.selectable_value(&mut r.format, n.clone(), n);
                                }
                            })
                            .response
                            .labelled_by(l.id);
                        row_values(ui, i, r, &l);
                        ui.checkbox(&mut r.group, "")
                            .labelled_by(l.id)
                            .on_hover_text(
                                i.tr("Every identifier starting with this one shares its counter"),
                            );
                        ui.end_row();
                    }
                });
            // FLU-020: fluid devices after ISO 1219-2 number their items, circuit by circuit.
            if d.rows.iter().any(|r| r.fluid) {
                ui.separator();
                ui.strong(i.tr("Fluid power"));
                egui::Grid::new("numbering_fluid_rows")
                    .num_columns(5)
                    .striped(true)
                    .show(ui, |ui| {
                        for h in [
                            "Media code",
                            "Number",
                            "Only marked",
                            "Start value",
                            "Increment",
                        ] {
                            ui.strong(i.tr(h));
                        }
                        ui.end_row();
                        for r in d.rows.iter_mut().filter(|r| r.fluid) {
                            let l = ui.label(&r.identifier);
                            row_values(ui, i, r, &l);
                            ui.end_row();
                        }
                    });
                ui.weak(i.tr("Start value and increment number the items of each circuit"));
            }
            if d.rows.is_empty() {
                ui.weak(i.tr("No devices to number in the range"));
            }
        });
    egui::CollapsingHeader::new(i.tr("Offline numbering formats"))
        .id_salt("offline_formats")
        .show(ui, |ui| {
            let current = d
                .format
                .as_ref()
                .and_then(|k| d.formats.get(k))
                .map_or_else(Format::default, |s| s.value.clone());
            if let Some(ask) = scheme_toolbar(
                ui,
                state,
                i,
                "offline_format",
                &names,
                d.format.as_deref(),
                &mut d.name,
                &mut d.description,
                false,
                &[off::DEFAULT_FORMAT],
            ) {
                match scheme_action(
                    state,
                    ask,
                    &mut d.formats,
                    &mut d.format,
                    &mut d.name,
                    &mut d.description,
                    &current,
                    valid_format,
                ) {
                    Ok(_) => d.element = None,
                    Err(e) => d.error = Some(i.tr(&e).to_string()),
                }
                // Rows keep only formats that exist.
                for r in &mut d.rows {
                    if !d.formats.contains_key(&r.format) {
                        r.format = off::DEFAULT_FORMAT.into();
                    }
                }
            }
            if let Some(f) = d.format.as_ref().and_then(|k| d.formats.get_mut(k)) {
                if !f.description.is_empty() {
                    ui.weak(&f.description);
                }
                format_editor(ui, i, &mut f.value, &mut d.element, true);
            }
        });
    if ui
        .checkbox(
            &mut d.skip_plc,
            i.tr("Leave devices numbered using PLC data"),
        )
        .changed()
        && let Err(e) = state.numbering_rows(d)
    {
        d.error = Some(e);
    }
    ui.checkbox(&mut d.preview, i.tr("Preview of result"));
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            if let Some(e) = d.formats.values().find_map(|s| s.value.check().err()) {
                d.error = Some(i.tr(&e).to_string());
                return false;
            }
            let proposals = match state.numbering_preview(d) {
                Ok(p) => p,
                Err(e) => {
                    d.error = Some(e);
                    return false;
                }
            };
            if d.preview {
                d.proposals = Some(proposals);
                false
            } else {
                finish(state, d, &proposals)
            }
        }
        Some(false) => true,
        None => false,
    }
}

/// Numbers as `proposals` say; true (closing) unless it failed.
fn finish(
    state: &mut AppState,
    d: &mut DeviceNumberingDialog,
    proposals: &[off::Proposal],
) -> bool {
    match state.apply_device_numbering(d, proposals) {
        Ok(_) => true,
        Err(e) => {
            d.error = Some(state.i18n.tr(&e).to_string());
            false
        }
    }
}

/// The preview's table, for its layout and the columns the user adds (NUM-037).
const PREVIEW_TABLE: &str = "numbering_preview";

/// The editable preview (NUM-037): a row per device with its error, old DT, its main
/// function's connection point designations, new DT (changed ones highlighted), function
/// text, page and number of functions; "Use original DT" in the
/// row's context menu.
fn preview_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut DeviceNumberingDialog,
) -> bool {
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return true;
    };
    let mut edited = false;
    let proposals = d.proposals.as_mut().expect("the preview is shown");
    let changed = ui.visuals().warn_fg_color;
    let error = ui.visuals().error_fg_color;
    // NUM-037: the fixed columns, then the main function's properties the user adds.
    let mut memory = state.table_memory(PREVIEW_TABLE);
    let extra = memory.extra.clone();
    let mut titles: Vec<String> = [
        "Error",
        "DT",
        "Connection point designations",
        "New DT",
        "Function text",
        "Page",
        "Functions",
    ]
    .iter()
    .map(|h| i.tr(h).to_string())
    .collect();
    let registry = state.session().map(|s| &s.registry);
    titles.extend(extra.iter().map(|k| {
        registry
            .and_then(|r| r.get(seized_core::function::CLASS, k))
            .map_or_else(|| k.clone(), |p| i.tr(&p.name).to_string())
    }));
    let fixed: Vec<[String; 4]> = proposals
        .iter()
        .map(|p| {
            let main = doc.get(p.device.main);
            let page = main
                .and_then(|o| o.parent)
                .and_then(|id| doc.get(id))
                .filter(|o| o.class == seized_core::props::class::PAGE)
                .map_or_else(
                    || format!("({})", i.tr("unplaced")),
                    |o| seized_core::page::PageRef(o).name().to_string(),
                );
            [
                main.map_or_else(String::new, |o| {
                    seized_core::xref::designations(o).join(", ")
                }),
                main.map_or("", |o| o.text(seized_core::function::FUNCTION_TEXT_KEY))
                    .to_string(),
                page,
                p.device.functions.len().to_string(),
            ]
        })
        .collect();
    let extra_cells: Vec<Vec<String>> = {
        let ctx = state.derived();
        proposals
            .iter()
            .map(|p| {
                let main = doc.get(p.device.main);
                extra
                    .iter()
                    .map(|k| {
                        main.zip(ctx.as_ref())
                            .and_then(|(o, c)| {
                                seized_core::derived::value(c, o, k, 0)
                                    .or_else(|| o.get(k).cloned())
                                    .map(|v| v.display(&c.display))
                            })
                            .unwrap_or_default()
                    })
                    .collect()
            })
            .collect()
    };
    let mut status: Option<String> = None;
    let mut copied = d.copied_dt.clone();
    // The table takes the height it is given; the buttons stay below it.
    let height = ui.available_height().min(360.0);
    let out = ui
        .allocate_ui(egui::vec2(ui.available_width(), height), |ui| {
            crate::table::show(
                ui,
                i,
                PREVIEW_TABLE,
                &titles,
                None,
                &mut memory,
                proposals.len(),
                None,
                crate::table::Features {
                    configurable: true,
                    keyboard: false,
                    ..Default::default()
                },
                |ui, r, c| {
                    let p = &mut proposals[r];
                    match c {
                        0 => {
                            if let Some(e) = &p.error {
                                // NUM-037: selecting the error cell writes its text to the
                                // message area.
                                if ui
                                    .colored_label(error, "!")
                                    .on_hover_text(i.tr(e))
                                    .clicked()
                                {
                                    status = Some(i.tr(e).to_string());
                                }
                            }
                        }
                        1 => {
                            ui.label(&p.old);
                        }
                        3 => {
                            let differs = p.new != p.old;
                            let mut edit =
                                egui::TextEdit::singleline(&mut p.new).desired_width(120.0);
                            if differs {
                                edit = edit.text_color(changed);
                            }
                            let r = ui.add(edit);
                            edited |= r.changed();
                            r.context_menu(|ui| {
                                if ui.button(i.tr("Use original DT")).clicked() {
                                    p.new = p.old.clone();
                                    edited = true;
                                    ui.close();
                                }
                                // NUM-037: DT cells copied and pasted.
                                if ui.button(i.tr("Copy")).clicked() {
                                    ui.ctx().copy_text(p.new.clone());
                                    copied = Some(p.new.clone());
                                    ui.close();
                                }
                                if ui
                                    .add_enabled(copied.is_some(), egui::Button::new(i.tr("Paste")))
                                    .clicked()
                                {
                                    p.new = copied.clone().unwrap_or_default();
                                    edited = true;
                                    ui.close();
                                }
                            });
                        }
                        2 => {
                            ui.label(&fixed[r][0]);
                        }
                        4..=6 => {
                            ui.label(&fixed[r][c - 3]);
                        }
                        _ => {
                            ui.label(extra_cells[r].get(c - 7).cloned().unwrap_or_default());
                        }
                    }
                },
            )
        })
        .inner;
    d.copied_dt = copied;
    if let Some(s) = status {
        state.status = s;
    }
    if out.memory_changed {
        state.set_table_memory(PREVIEW_TABLE, memory);
    }
    if out.configure {
        state.nav_columns = Some(crate::nav_list::ColumnsDialog {
            table: PREVIEW_TABLE.to_string(),
            class: seized_core::function::CLASS.to_string(),
            keys: extra,
        });
    }
    if proposals.is_empty() {
        ui.weak(i.tr("No devices to number in the range"));
    }
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return true;
    };
    let proposals = d.proposals.as_mut().expect("the preview is shown");
    if edited {
        seized_core::numbering_offline::check(doc, proposals);
    }
    if let Some(e) = proposals.iter().find_map(|p| p.error.as_ref()) {
        ui.colored_label(error, i.tr(e));
    }
    if let Some(e) = &d.error {
        ui.colored_label(error, e);
    }
    ui.separator();
    let mut close = false;
    ui.horizontal(|ui| {
        if ui.button(i.tr("Apply")).clicked() {
            let proposals = d.proposals.clone().unwrap_or_default();
            close = finish(state, d, &proposals);
        }
        if ui.button(i.tr("Back")).clicked() {
            d.proposals = None;
        }
        if ui.button(i.tr("Cancel")).clicked() {
            close = true;
        }
    });
    close
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn formats_and_identifiers_are_stored_in_the_project() {
        // NUM-023 acceptance (model): unticking terminal strips stores it; NUM-031 acceptance:
        // Motor set to MTR makes a new motor's identifier MTR.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let mut d = s.formats_dialog();
        let strips = d
            .groups
            .iter_mut()
            .find(|(k, _)| k == "terminal_strips")
            .unwrap();
        strips.1.enabled = false;
        s.save_formats(&d).unwrap();
        let online = n::Online::from_settings(&s.settings);
        assert!(!online.group("terminal_strips").enabled);
        assert!(online.group("general").enabled);
        // A format breaking the rules is refused.
        let mut bad = s.formats_dialog();
        bad.groups[0].1.format.elements.reverse();
        assert!(s.save_formats(&bad).is_err());
        let mut ids = s.identifiers_dialog();
        let motor = "motor_key".to_string();
        ids.name = "Mine".into();
        identifier_set_action(&s, SchemeAsk::New, &mut ids, &[]).unwrap();
        ids.values.insert(motor.clone(), "MTR;M".into());
        s.save_identifiers(&ids).unwrap();
        let online = n::Online::from_settings(&s.settings);
        assert_eq!(online.identifier(&motor, "M"), "MTR");
        assert_eq!(online.identifier("other", "Q"), "Q");
        // NUM-030 acceptance: 13 and 23 in the first two sets of a NO contact are offered
        // (and the first is a new contact's).
        let lib = seized_core::function_definitions::library();
        let no = lib
            .definitions
            .iter()
            .find(|d| d.key.contains("/no_contact/") && d.point_count() == Some(2))
            .unwrap();
        let mut d = s.designations_dialog();
        d.sets
            .insert(no.key.clone(), vec!["13;14".into(), "23;24".into()]);
        s.save_designations(&d).unwrap();
        let online = n::Online::from_settings(&s.settings);
        assert_eq!(online.designations(no)[..2], [["13", "14"], ["23", "24"]]);
    }

    #[test]
    fn identifier_sets_are_exported_and_imported_into_another_project() {
        // NUM-031, T6.23 acceptance: an identifier set exported and imported into another
        // project gives the same identifiers; the shipped sets stay as they are.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let fixed: Vec<String> = n::shipped_identifier_sets().keys().cloned().collect();
        let fixed: Vec<&str> = fixed.iter().map(String::as_str).collect();
        let mut d = s.identifiers_dialog();
        assert_eq!(d.scheme.as_deref(), Some(n::LEGACY_IDENTIFIER_SET));
        // A shipped set is copied, then changed.
        identifier_set_action(&s, SchemeAsk::Select("NFPA 79".into()), &mut d, &fixed).unwrap();
        let motor = d
            .values
            .iter()
            .find(|(_, v)| *v == "MTR")
            .map(|(k, _)| k.clone())
            .expect("NFPA 79 names motors MTR");
        d.name = "Customer".into();
        identifier_set_action(&s, SchemeAsk::Copy, &mut d, &fixed).unwrap();
        d.values.insert(motor.clone(), "MOT;MTR".into());
        s.save_identifiers(&d).unwrap();
        let online = n::Online::from_settings(&s.settings);
        assert_eq!(online.identifier(&motor, "M"), "MOT");
        let exported = n::active_identifier_set(&s.settings);
        // Export it.
        let file = tmp.path().join("customer.toml");
        s.picker = Box::new(crate::picker::NoPicker {
            file: Some(file.clone()),
            ..Default::default()
        });
        let mut d = s.identifiers_dialog();
        identifier_set_action(&s, SchemeAsk::Export, &mut d, &fixed).unwrap();
        // Another project imports it and chooses it.
        s.create_project(tmp.path(), "Q").unwrap();
        assert_eq!(
            n::Online::from_settings(&s.settings).identifier(&motor, "M"),
            "M"
        );
        let mut d = s.identifiers_dialog();
        identifier_set_action(&s, SchemeAsk::Import(String::new()), &mut d, &fixed).unwrap();
        assert_eq!(d.scheme.as_deref(), Some("Customer"));
        s.save_identifiers(&d).unwrap();
        assert_eq!(n::active_identifier_set(&s.settings), exported);
        assert_eq!(
            n::Online::from_settings(&s.settings).identifier(&motor, "M"),
            "MOT"
        );
        // A file naming a shipped set is refused.
        std::fs::write(
            &file,
            n::export_scheme(
                "NFPA 79",
                &n::Scheme {
                    description: String::new(),
                    value: n::IdentifierSet::new(),
                },
            ),
        )
        .unwrap();
        let mut d = s.identifiers_dialog();
        assert!(
            identifier_set_action(&s, SchemeAsk::Import(String::new()), &mut d, &fixed).is_err()
        );
        assert!(!d.sets["NFPA 79"].value.is_empty());
    }

    #[test]
    fn online_schemes_are_created_exported_and_imported() {
        // NUM-023: named schemes with a description; selecting one shows its formats; export
        // and import carry it to another project.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let mut d = s.formats_dialog();
        d.groups[0]
            .1
            .format
            .elements
            .insert(1, Element::Separator { text: ".".into() });
        d.name = "Dotted".into();
        d.description = "K.1".into();
        let current = groups_map(&d.groups);
        scheme_action(
            &s,
            SchemeAsk::New,
            &mut d.schemes,
            &mut d.scheme,
            &mut d.name,
            &mut d.description,
            &current,
            valid_groups,
        )
        .unwrap();
        assert_eq!(d.scheme.as_deref(), Some("Dotted"));
        s.save_formats(&d).unwrap();
        let back = s.formats_dialog();
        assert_eq!(back.schemes["Dotted"].description, "K.1");
        assert_eq!(back.schemes["Dotted"].value, groups_map(&d.groups));
        // Export, then import under the same name into a fresh dialog.
        let file = tmp.path().join("dotted.toml");
        s.picker = Box::new(crate::picker::NoPicker {
            file: Some(file.clone()),
            ..Default::default()
        });
        let mut d2 = back.clone();
        scheme_action(
            &s,
            SchemeAsk::Export,
            &mut d2.schemes,
            &mut Some("Dotted".into()),
            &mut String::new(),
            &mut String::new(),
            &groups_map(&back.groups),
            valid_groups,
        )
        .unwrap();
        assert!(std::fs::read_to_string(&file).unwrap().contains("Dotted"));
        let mut d3 = s.formats_dialog();
        d3.schemes.clear();
        let mut chosen = None;
        let loaded = scheme_action(
            &s,
            SchemeAsk::Import(String::new()),
            &mut d3.schemes,
            &mut chosen,
            &mut String::new(),
            &mut String::new(),
            &groups_map(&d3.groups),
            valid_groups,
        )
        .unwrap();
        assert_eq!(chosen.as_deref(), Some("Dotted"));
        assert_eq!(loaded, Some(back.schemes["Dotted"].value.clone()));
        // NEWS-009: with a changed scheme of that name, importing asks; only "Overwrite"
        // replaces it.
        let changed = BTreeMap::new();
        d3.schemes.get_mut("Dotted").unwrap().value = changed.clone();
        let mut run = |ask| {
            scheme_action(
                &s,
                ask,
                &mut d3.schemes,
                &mut None,
                &mut String::new(),
                &mut String::new(),
                &changed,
                valid_groups,
            )
            .unwrap();
            d3.schemes["Dotted"].value.clone()
        };
        assert_eq!(run(SchemeAsk::Import("t".into())), changed, "kept");
        assert!(s.undecided_import.borrow().is_some(), "the toolbar asks");
        assert_eq!(run(SchemeAsk::Overwrite), back.schemes["Dotted"].value);
        assert!(s.undecided_import.borrow().is_none());
    }

    #[test]
    fn devices_are_numbered_through_the_preview() {
        // NUM-033: the page selected is the range; NUM-037 acceptance: "use original" restores
        // the old value; applying numbers the rest; rows are remembered.
        use seized_core::identifier::Block;
        use seized_core::symbol::VariantName;
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_page(
            "1",
            seized_core::page::PageType::SchematicMultiLine,
            "",
            "A1",
            "",
        )
        .unwrap();
        let page = s.open_pages()[0];
        let mut ids = Vec::new();
        for (x, dt) in [(100.0, "K7"), (200.0, "K3"), (300.0, "K5")] {
            let id = s
                .place_symbol(page, pt(x, 200.0), "IEC_Symbol", 1, VariantName::A)
                .unwrap();
            let p = s.project.as_mut().unwrap();
            p.session
                .commit(
                    "dt",
                    vec![seized_core::command::Change::set(
                        id,
                        Block::Device.key(),
                        Value::Text(dt.into()),
                    )],
                )
                .unwrap();
            ids.push(id);
        }
        s.selected_page = Some(page);
        s.extra_selection.clear();
        let range = s.numbering_range();
        let mut d = s.device_numbering_dialog(range).unwrap();
        assert_eq!(d.devices, 3);
        assert_eq!(d.rows.len(), 1);
        d.rows[0].start = 10;
        let mut p = s.numbering_preview(&d).unwrap();
        let news: Vec<&str> = p.iter().map(|p| p.new.as_str()).collect();
        assert_eq!(news, ["K10", "K11", "K12"]);
        p[2].new = p[2].old.clone();
        s.apply_device_numbering(&d, &p).unwrap();
        let dt = |s: &AppState, id| {
            s.session()
                .unwrap()
                .doc
                .get(id)
                .unwrap()
                .text(Block::Device.key())
                .to_string()
        };
        assert_eq!(
            [dt(&s, ids[0]), dt(&s, ids[1]), dt(&s, ids[2])],
            ["K10", "K11", "K5"]
        );
        let again = s.device_numbering_dialog(s.numbering_range()).unwrap();
        assert_eq!(again.rows[0].start, 10, "the row as last used");
        // NUM-035: the function filter limits the main functions.
        use seized_core::filter::{Criterion, Filter, Operator, Row};
        s.function_filter.active = Some((
            "K5".into(),
            Filter {
                rows: vec![Row::Criterion(Criterion::new(
                    Block::Device.key(),
                    Operator::Equal,
                    "K5",
                ))],
            },
        ));
        let filtered = s.device_numbering_dialog(s.numbering_range()).unwrap();
        assert_eq!(filtered.devices, 1);
        s.function_filter.active = None;
        // NUM-039: a device numbered using PLC data stays, unless the run is told not to.
        let p2 = s.project.as_mut().unwrap();
        p2.session
            .commit(
                "plc",
                vec![seized_core::command::Change::set(
                    ids[0],
                    seized_core::plc_numbering::NUMBERED_KEY,
                    Value::Bool(true),
                )],
            )
            .unwrap();
        let mut skipping = s.device_numbering_dialog(s.numbering_range()).unwrap();
        assert_eq!(skipping.devices, 2);
        skipping.skip_plc = false;
        s.numbering_rows(&mut skipping).unwrap();
        assert_eq!(skipping.devices, 3);
        // A clash is refused.
        p[0].new = "K5".into();
        p[2].new = "K5".into();
        seized_core::numbering_offline::check(&s.session().unwrap().doc, &mut p);
        assert!(s.apply_device_numbering(&d, &p).is_err());
    }
}
