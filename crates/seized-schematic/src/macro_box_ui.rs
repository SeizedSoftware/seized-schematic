//! Macro boxes in the editor (T6.7, ADR-0087; spec MAC-003, MAC-005, MAC-009): the Macro box
//! tab, opened when a box is drawn or double-clicked; and the box commands Select associated
//! objects, Assign objects to macro box and Discard manual assignment.
//!
//! The macro data are edited only in a macro project on a defining box or one whose usage is
//! not specified (MAC-005); otherwise they show read-only and only the type of usage changes.

use eframe::egui;
use seized_core::command::Change;
use seized_core::format::Choice;
use seized_core::function::Representation;
use seized_core::macro_box::{self as mb, Usage};
use seized_core::object::{Object, ObjectId};
use seized_core::value::Value;

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};

/// The tabs of a macro box's properties.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BoxTab {
    #[default]
    MacroBox,
    Settings,
    Definition,
    PartsData,
}

/// The properties of one macro box: the Macro box, Settings and Macro definition tabs.
#[derive(Debug, Clone, PartialEq)]
pub struct MacroBoxDialog {
    pub tab: BoxTab,
    pub id: ObjectId,
    pub usage: Usage,
    pub name: String,
    /// A code of [`Representation`].
    pub representation: i64,
    pub variant: char,
    pub version: String,
    pub source_project: String,
    pub source_reference: String,
    pub description: String,
    pub manual: bool,
    /// The Settings tab (MAC-006).
    pub settings: mb::Settings,
    /// The Macro definition tab's rows after the first, which is the name and description
    /// (MAC-007).
    pub more_names: Vec<mb::MacroName>,
    /// The Parts data assignment tab (MAC-014), and its window while open.
    pub parts_data: seized_core::parts_data::Assignments,
    pub assigning: Option<crate::parts_data_ui::PartsDataDialog>,
    pub error: Option<String>,
}

impl MacroBoxDialog {
    fn of(o: &Object) -> MacroBoxDialog {
        MacroBoxDialog {
            tab: BoxTab::MacroBox,
            id: o.id,
            usage: mb::usage(o),
            name: o.text(mb::NAME_KEY).to_string(),
            representation: o
                .get(mb::REPRESENTATION_KEY)
                .and_then(Value::as_int)
                .unwrap_or(Representation::MultiLine.code()),
            variant: o.text(mb::VARIANT_KEY).chars().next().unwrap_or('A'),
            version: o.text(mb::VERSION_KEY).to_string(),
            source_project: o.text(mb::SOURCE_PROJECT_KEY).to_string(),
            source_reference: o.text(mb::SOURCE_REFERENCE_KEY).to_string(),
            description: o.text(mb::DESCRIPTION_KEY).to_string(),
            manual: mb::manual(o),
            settings: mb::settings(o),
            more_names: mb::macro_names(o).into_iter().skip(1).collect(),
            parts_data: mb::parts_data(o),
            assigning: None,
            error: None,
        }
    }
}

impl AppState {
    /// Whether the open project is a macro project (MAC-002).
    pub fn is_macro_project(&self) -> bool {
        self.project.is_some() && mb::is_macro_project(&self.settings)
    }

    /// Opens the Macro box tab of box `id`.
    pub fn open_macro_box(&mut self, id: ObjectId) {
        let Some(o) = self
            .session()
            .and_then(|s| s.doc.get(id))
            .filter(|o| mb::is(o))
        else {
            return;
        };
        let mut d = MacroBoxDialog::of(o);
        // MAC-011: a box drawn from the macro navigator's New starts in its folder.
        if let Some(dir) = self.macro_nav.new_dir.take()
            && d.name.trim().is_empty()
            && !dir.is_empty()
        {
            d.name = format!("{dir}/");
        }
        self.dialog = Some(Dialog::MacroBox(d));
    }

    /// Move handle (MAC-006): the dialog waits while the handle is picked on the page.
    pub fn move_macro_box_handle(&mut self, d: MacroBoxDialog) {
        self.macro_box_pending = Some(Box::new(d));
        self.start_tool(crate::tools::Tool::BasePoint);
    }

    /// The point picked for a macro box's handle: the box's dialog returns with it, the
    /// handle active there. False when no box waits for one.
    pub(crate) fn macro_box_handle_picked(&mut self, p: seized_geom::Point) -> bool {
        let Some(mut d) = self.macro_box_pending.take() else {
            return false;
        };
        d.settings.handle = Some((p.x, p.y));
        d.tab = BoxTab::Settings;
        self.dialog = Some(Dialog::MacroBox(*d));
        true
    }

    /// Whether the macro data of a box of usage `usage` are edited here (MAC-005).
    pub fn macro_box_editable(&self, usage: Usage) -> bool {
        self.is_macro_project() && usage.editable()
    }

    /// Applies the Macro box tab, one step (MAC-005). The type of usage always applies; the
    /// macro data only where they are editable. Clearing manual assignment restores the
    /// spatial content (MAC-009).
    pub fn apply_macro_box(&mut self, d: &MacroBoxDialog) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc.get(d.id).ok_or("the macro box no longer exists")?;
        let page = o.parent.ok_or("the macro box is not on a page")?;
        let mut changes = Vec::new();
        if mb::usage(o) != d.usage {
            changes.extend(mb::set_usage(d.id, d.usage));
        }
        // MAC-006: in a schematic project, or on a box not defining, only the handle is set.
        let mut settings = mb::settings(o);
        if self.macro_box_editable(d.usage) {
            settings = d.settings.clone();
        } else {
            settings.handle = d.settings.handle;
        }
        if settings != mb::settings(o) {
            changes.push(mb::set_settings(d.id, &settings));
        }
        if self.macro_box_editable(d.usage) && d.parts_data != mb::parts_data(o) {
            changes.push(mb::set_parts_data(d.id, &d.parts_data));
        }
        if self.macro_box_editable(d.usage) {
            // MAC-007: the further names; the first is the name and description below.
            let more: Vec<mb::MacroName> = d
                .more_names
                .iter()
                .filter(|r| !r.name.trim().is_empty())
                .cloned()
                .collect();
            if mb::macro_names(o).into_iter().skip(1).collect::<Vec<_>>() != more {
                let mut rows = vec![mb::MacroName::default()];
                rows.extend(more);
                changes.extend(mb::set_macro_names(d.id, &rows).into_iter().filter(
                    |c| matches!(c, Change::SetProp { key, .. } if key == mb::DEFINITION_KEY),
                ));
            }
            let text = |key: &str, v: &str| {
                let v = v.trim();
                (o.text(key) != v).then(|| Change::SetProp {
                    id: d.id,
                    key: key.into(),
                    slot: 0,
                    value: (!v.is_empty()).then(|| Value::Text(v.to_string())),
                })
            };
            changes.extend(
                [
                    text(mb::NAME_KEY, &d.name),
                    text(mb::VARIANT_KEY, &d.variant.to_string()),
                    text(mb::VERSION_KEY, &d.version),
                    text(mb::SOURCE_PROJECT_KEY, &d.source_project),
                    text(mb::SOURCE_REFERENCE_KEY, &d.source_reference),
                    text(mb::DESCRIPTION_KEY, &d.description),
                ]
                .into_iter()
                .flatten(),
            );
            if o.get(mb::REPRESENTATION_KEY).and_then(Value::as_int) != Some(d.representation) {
                changes.push(Change::set(
                    d.id,
                    mb::REPRESENTATION_KEY,
                    Value::Int(d.representation),
                ));
            }
            if mb::manual(o) && !d.manual {
                changes.extend(mb::discard(d.id));
            } else if !mb::manual(o) && d.manual {
                // Manual from what lies inside now: the user assigns from there (MAC-005).
                let now = mb::members(doc, o);
                changes.extend(mb::assign(d.id, &now));
            }
        }
        let label = self.i18n.tr("Macro box").to_string();
        self.commit_on_page(page, label, changes)
    }

    /// The macro boxes among the selected elements.
    fn selected_macro_boxes(&self) -> Vec<ObjectId> {
        self.element_selection
            .page
            .map(|p| self.selected_elements(p))
            .unwrap_or_default()
            .into_iter()
            .filter(mb::is)
            .map(|o| o.id)
            .collect()
    }

    /// Whether a macro box is selected.
    pub fn has_selected_macro_box(&self) -> bool {
        !self.selected_macro_boxes().is_empty()
    }

    /// Select associated objects (MAC-009): the selected boxes' content joins the selection.
    pub fn select_macro_box_objects(&mut self) -> Result<usize, String> {
        let boxes = self.selected_macro_boxes();
        if boxes.is_empty() {
            return Err("Select a macro box".into());
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut ids: Vec<ObjectId> = Vec::new();
        for b in boxes.iter().filter_map(|b| doc.get(*b)) {
            ids.extend(mb::members(doc, b));
        }
        let n = ids.len();
        self.element_selection.ids.extend(ids);
        Ok(n)
    }

    /// Assign objects to macro box (MAC-009): the one selected box takes the other selected
    /// objects as its content, assigned by hand.
    pub fn assign_to_macro_box(&mut self) -> Result<(), String> {
        let [b] = self.selected_macro_boxes()[..] else {
            return Err("Select one macro box and the objects to assign to it".into());
        };
        let page = self
            .element_selection
            .page
            .ok_or("no elements are selected")?;
        let others: Vec<ObjectId> = self
            .selected_elements(page)
            .into_iter()
            .map(|o| o.id)
            .filter(|id| *id != b)
            .collect();
        if others.is_empty() {
            return Err("Select the objects to assign beside the macro box".into());
        }
        let label = self.i18n.tr("Assign objects to macro box").to_string();
        self.commit_on_page(page, label, mb::assign(b, &others))
    }

    /// Create macro (MAC-009): the one selected box and its content saved again through Save
    /// as, preset with the box's name (its extension choosing a symbol macro), variant,
    /// representation type, description and active handle; an existing variant asks before
    /// it is overwritten.
    pub fn save_macro_from_box(&mut self) -> Result<(), String> {
        let [b] = self.selected_macro_boxes()[..] else {
            return Err("Select one macro box".into());
        };
        let o = self
            .session()
            .and_then(|s| s.doc.get(b))
            .cloned()
            .ok_or("the macro box no longer exists")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let content = mb::members(doc, &o);
        self.element_selection.ids = content.into_iter().chain([b]).collect();
        self.ask_save_macro()?;
        let Some(Dialog::SaveMacro(d)) = self.dialog.as_mut() else {
            return Ok(());
        };
        let name = o.text(mb::NAME_KEY).trim();
        let path = std::path::Path::new(name);
        if let Some(kind) = seized_core::macros::Kind::of_path(path)
            .filter(|k| *k != seized_core::macros::Kind::Page)
        {
            d.kind = kind;
        }
        if let Some(stem) = path.file_stem() {
            d.name = stem.to_string_lossy().to_string();
        }
        if let Some(dir) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            d.dir = if dir.is_absolute() {
                dir.display().to_string()
            } else {
                self.macros_dir.join(dir).display().to_string()
            };
        }
        d.letter = o.text(mb::VARIANT_KEY).chars().next().unwrap_or('A');
        if let Some(r) = o.get(mb::REPRESENTATION_KEY).and_then(Value::as_int) {
            d.representation = r;
        }
        d.description = o.text(mb::DESCRIPTION_KEY).to_string();
        // MAC-014: the box's parts data assignment goes into the macro.
        d.parts_data = mb::parts_data(&o);
        if let Some((x, y)) = mb::settings(&o).handle {
            d.handle = seized_geom::Point::new(x, y);
        }
        Ok(())
    }

    /// Discard manual assignment (MAC-009) of the selected boxes.
    pub fn discard_macro_box_assignment(&mut self) -> Result<(), String> {
        let boxes = self.selected_macro_boxes();
        let page = self.element_selection.page.ok_or("Select a macro box")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes: Vec<Change> = boxes
            .iter()
            .filter(|b| doc.get(**b).is_some_and(mb::manual))
            .flat_map(|b| mb::discard(*b))
            .collect();
        let label = self.i18n.tr("Discard manual assignment").to_string();
        self.commit_on_page(page, label, changes)
    }
}

/// Settings: Update macros / Exchange macro variant (MAC-010): the scheme, and the project's
/// choice of it.
#[derive(Debug, Clone, PartialEq)]
pub struct UpdateSettingsDialog {
    pub scheme: String,
    /// Name typed for New, Copy and Import.
    pub name: String,
    pub values: seized_core::macros::UpdateOptions,
    pub error: Option<String>,
}

impl AppState {
    /// Opens Settings: Update macros / Exchange macro variant on the project's scheme.
    pub fn open_macro_update_settings(&mut self) {
        let chosen = self
            .settings
            .text(crate::macro_ui::MACRO_UPDATE_SCHEME_SETTING);
        let scheme = if self.macro_update_schemes.get(&chosen).is_some() {
            chosen
        } else {
            seized_core::scheme::DEFAULT_SCHEME.to_string()
        };
        self.dialog = Some(Dialog::MacroUpdateSettings(UpdateSettingsDialog {
            values: self.macro_update_options(),
            scheme,
            name: String::new(),
            error: None,
        }));
    }

    /// Update macros (MAC-010) over the project: every placed macro whose box is referencing
    /// or not specified (or that has none), each once; subordinate and defining boxes are
    /// skipped. Failures go to the system messages under one message. Returns how many were
    /// updated.
    pub fn update_all_macros(&mut self) -> Result<usize, String> {
        self.update_macros(None, self.macro_update_options())
    }

    /// The placed macros the selected elements belong to, by instance.
    pub fn selected_macro_instances(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .element_selection
            .page
            .map(|p| self.selected_elements(p))
            .unwrap_or_default()
            .into_iter()
            .map(|o| o.text(seized_core::macros::INSTANCE_KEY).to_string())
            .filter(|i| !i.is_empty())
            .collect();
        out.sort();
        out.dedup();
        out
    }

    /// [`Self::update_all_macros`] over the placed macros `only` (none: all), carrying their
    /// data over as `options` say.
    pub fn update_macros(
        &mut self,
        only: Option<&[String]>,
        options: seized_core::macros::UpdateOptions,
    ) -> Result<usize, String> {
        use seized_core::macro_box::Usage;
        let instances: Vec<(ObjectId, Option<Usage>)> = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let mut seen = std::collections::HashSet::new();
            let mut out = Vec::new();
            for o in doc.iter() {
                let instance = o.text(seized_core::macros::INSTANCE_KEY);
                if instance.is_empty()
                    || only.is_some_and(|o| !o.iter().any(|i| i == instance))
                    || !seen.insert(instance.to_string())
                {
                    continue;
                }
                let Some(placed) = seized_core::macros::placed_of(doc, o) else {
                    continue;
                };
                let usage = placed
                    .objects
                    .iter()
                    .filter_map(|id| doc.get(*id))
                    .find(|b| mb::is(b))
                    .map(mb::usage);
                out.push((o.id, usage));
            }
            out
        };
        let mut n = 0;
        let mut errors = Vec::new();
        for (element, usage) in instances {
            if matches!(usage, Some(Usage::Subordinate | Usage::Defining)) {
                continue;
            }
            match self.replace_placed_macro_with(element, None, options) {
                Ok(()) => n += 1,
                Err(e) => errors.push(e),
            }
        }
        if !errors.is_empty() {
            use seized_store::system_log::{Severity, modules};
            let head = format!("{}: {}", self.i18n.tr("Update macros"), errors.len());
            let parent = self.log_message(modules::APPLICATION, 1, Severity::Error, &head, None);
            for e in &errors {
                self.log_message(modules::APPLICATION, 2, Severity::Error, e, parent);
            }
        }
        Ok(n)
    }
}

/// Settings: Update macros / Exchange macro variant; true when it closes. OK makes the
/// scheme the project's.
pub fn update_settings_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut UpdateSettingsDialog,
) -> bool {
    use crate::widgets::{SchemeTarget, run_scheme_cmd, scheme_bar};
    use seized_core::scheme::SchemeOrigin;
    if let Some(cmd) = scheme_bar(
        ui,
        i,
        "macro_update_scheme",
        &state.macro_update_schemes,
        &d.scheme,
    ) {
        let current = d.values.to_values();
        let config_root = state.config.root.clone();
        let result = run_scheme_cmd(
            cmd,
            SchemeTarget {
                set: &mut state.macro_update_schemes,
                selected: &d.scheme,
                origin: SchemeOrigin::User,
                config_root: &config_root,
            },
            &mut d.name,
            || current,
            i,
        )
        .and_then(|out| {
            if let Some(n) = out.selected {
                d.values = state
                    .macro_update_schemes
                    .get(&n)
                    .map(|s| seized_core::macros::UpdateOptions::from_values(&s.values))
                    .unwrap_or_default();
                d.scheme = n;
            }
            if let Some(m) = out.status {
                state.status = m;
            }
            if out.changed {
                state.save_user_schemes(&state.macro_update_schemes)?;
            }
            Ok(())
        });
        d.error = result.err();
    }
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Name"));
        ui.text_edit_singleline(&mut d.name).labelled_by(l.id);
    });
    ui.separator();
    ui.checkbox(
        &mut d.values.graphical,
        i.tr("Perform assignment preferably graphically"),
    );
    ui.checkbox(&mut d.values.keep_dt_only, i.tr("Keep DT only"));
    ui.checkbox(&mut d.values.reassign_sets, i.tr("Assign value sets again"));
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            // A shipped scheme cannot change: changed values need a scheme of one's own.
            let stored = state.macro_update_schemes.get(&d.scheme).map(|s| {
                (
                    s.origin,
                    seized_core::macros::UpdateOptions::from_values(&s.values),
                )
            });
            let result = match stored {
                None => Err(format!("There is no scheme named '{}'", d.scheme)),
                Some((origin, v)) if origin.read_only() && v != d.values => {
                    Err("Save the changed values in a scheme of your own first".to_string())
                }
                Some((origin, _)) if origin.read_only() => Ok(()),
                Some(_) => state
                    .macro_update_schemes
                    .save(&d.scheme, d.values.to_values())
                    .map_err(|e| e.to_string())
                    .and_then(|_| state.save_user_schemes(&state.macro_update_schemes)),
            };
            match result.and_then(|_| {
                state.set_setting(
                    crate::macro_ui::MACRO_UPDATE_SCHEME_SETTING,
                    Value::Text(d.scheme.clone()),
                )
            }) {
                Ok(()) => true,
                Err(e) => {
                    d.error = Some(e);
                    false
                }
            }
        }
        Some(false) => true,
        None => false,
    }
}

/// The Macro box tab; true when it closes.
pub fn dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut MacroBoxDialog,
) -> bool {
    let editable = state.macro_box_editable(d.usage);
    if !state.is_macro_project() {
        ui.weak(i.tr("In a schematic project the macro data show read-only."));
    }
    ui.horizontal(|ui| {
        ui.selectable_value(&mut d.tab, BoxTab::MacroBox, i.tr("Macro box"));
        ui.selectable_value(&mut d.tab, BoxTab::Settings, i.tr("Settings"));
        // MAC-007: hidden for referencing and subordinate boxes and in schematic projects.
        if editable {
            ui.selectable_value(&mut d.tab, BoxTab::Definition, i.tr("Macro definition"));
            ui.selectable_value(&mut d.tab, BoxTab::PartsData, i.tr("Parts data assignment"));
        } else if matches!(d.tab, BoxTab::Definition | BoxTab::PartsData) {
            d.tab = BoxTab::MacroBox;
        }
    });
    ui.separator();
    match d.tab {
        BoxTab::MacroBox => box_tab(ui, i, d, editable),
        BoxTab::Settings => {
            if settings_tab(state, ui, i, d, editable) {
                return true;
            }
        }
        BoxTab::Definition => definition_tab(ui, i, d),
        BoxTab::PartsData => {
            // MAC-014: the box's content, with its properties' assignments.
            ui.label(format!(
                "{} {}",
                i.tr("Assignments:"),
                d.parts_data.rows.len()
            ));
            if ui.button(i.tr("Assign parts data…")).clicked() {
                d.assigning = Some(Default::default());
            }
            let objects: Vec<Object> = state
                .session()
                .map(|s| {
                    let doc = &s.doc;
                    doc.get(d.id)
                        .map(|b| {
                            mb::members(doc, b)
                                .into_iter()
                                .filter_map(|id| doc.get(id).cloned())
                                .collect()
                        })
                        .unwrap_or_default()
                })
                .unwrap_or_default();
            if let Some(mut a) = d.assigning.take()
                && crate::parts_data_ui::window(
                    state,
                    ui.ctx(),
                    i,
                    &mut a,
                    &mut d.parts_data,
                    &objects,
                )
            {
                d.assigning = Some(a);
            }
        }
    }
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.apply_macro_box(d) {
            Ok(()) => true,
            Err(e) => {
                d.error = Some(e);
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

/// The Settings tab (MAC-006); true when the dialog closes to pick the handle.
fn settings_tab(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut MacroBoxDialog,
    editable: bool,
) -> bool {
    // MAC-004: the protected group only for defining boxes or those not specified.
    ui.add_enabled(
        editable,
        egui::Checkbox::new(
            &mut d.settings.protected_group,
            i.tr("Generate protected group during insertion"),
        ),
    );
    egui::Grid::new("macro_box_settings")
        .num_columns(2)
        .show(ui, |ui| {
            for (label, salt, v) in [
                (
                    "Also insert macro box",
                    "insert_box",
                    &mut d.settings.insert_box,
                ),
                (
                    "Take connection point designations into account",
                    "designations",
                    &mut d.settings.designations,
                ),
            ] {
                let l = ui.label(i.tr(label));
                ui.add_enabled_ui(editable, |ui| {
                    egui::ComboBox::from_id_salt(("macro_box_choice", salt))
                        .selected_text(i.tr(v.label()))
                        .show_ui(ui, |ui| {
                            for c in mb::Choice3::ALL {
                                ui.selectable_value(v, c, i.tr(c.label()));
                            }
                        })
                        .response
                        .labelled_by(l.id);
                });
                ui.end_row();
            }
        });
    ui.separator();
    ui.strong(i.tr("Handle"));
    // MAC-006: activating sets the default position, the upper left corner.
    let mut active = d.settings.handle.is_some();
    if ui.checkbox(&mut active, i.tr("Active")).changed() {
        d.settings.handle = if active {
            state
                .session()
                .and_then(|s| s.doc.get(d.id))
                .and_then(mb::default_handle)
                .map(|p| (p.x, p.y))
        } else {
            None
        };
    }
    let mut pick = false;
    if let Some((x, y)) = d.settings.handle.as_mut() {
        ui.horizontal(|ui| {
            let l = ui.label("X");
            ui.add(egui::DragValue::new(x).speed(1.0)).labelled_by(l.id);
            let l = ui.label("Y");
            ui.add(egui::DragValue::new(y).speed(1.0)).labelled_by(l.id);
            pick = ui
                .button(i.tr("Move handle"))
                .on_hover_text(i.tr("Pick the handle on the page"))
                .clicked();
        });
    }
    if pick {
        state.move_macro_box_handle(d.clone());
        return true;
    }
    false
}

/// The Macro definition tab (MAC-007): the first row is the box's name and description.
fn definition_tab(ui: &mut egui::Ui, i: &I18n, d: &mut MacroBoxDialog) {
    names_table(ui, i, (&mut d.name, &mut d.description), &mut d.more_names);
}

fn name_field(text: &mut String) -> egui::TextEdit<'_> {
    egui::TextEdit::singleline(text).min_size(egui::vec2(200.0, 0.0))
}

/// The macro names of a box or a layout space: `first`, then the rows of `more`.
pub(crate) fn names_table(
    ui: &mut egui::Ui,
    i: &I18n,
    first: (&mut String, &mut String),
    more: &mut Vec<mb::MacroName>,
) {
    let mut remove = None;
    egui::Grid::new("macro_box_names")
        .num_columns(3)
        .striped(true)
        .show(ui, |ui| {
            ui.strong(i.tr("Macro name"));
            ui.strong(i.tr("Macro description"));
            ui.label("");
            ui.end_row();
            ui.add(name_field(first.0));
            ui.add(name_field(first.1));
            ui.label("");
            ui.end_row();
            for (n, r) in more.iter_mut().enumerate() {
                ui.add(name_field(&mut r.name));
                ui.add(name_field(&mut r.description));
                if ui.small_button(i.tr("Delete")).clicked() {
                    remove = Some(n);
                }
                ui.end_row();
            }
        });
    if let Some(n) = remove {
        more.remove(n);
    }
    if ui.button(i.tr("New")).clicked() {
        more.push(mb::MacroName::default());
    }
}

/// The Macro box tab (MAC-005).
fn box_tab(ui: &mut egui::Ui, i: &I18n, d: &mut MacroBoxDialog, editable: bool) {
    egui::Grid::new("macro_box").num_columns(2).show(ui, |ui| {
        let l = ui.label(i.tr("Type of usage"));
        egui::ComboBox::from_id_salt("macro_box_usage")
            .selected_text(i.tr(d.usage.name()))
            .show_ui(ui, |ui| {
                for u in Usage::ALL {
                    ui.selectable_value(&mut d.usage, *u, i.tr(u.name()));
                }
            })
            .response
            .labelled_by(l.id);
        ui.end_row();
        ui.add_enabled_ui(editable, |ui| {
            let l = ui.label(i.tr("Name"));
            ui.text_edit_singleline(&mut d.name).labelled_by(l.id);
        });
        ui.end_row();
        let l = ui.label(i.tr("Representation type"));
        let mut r =
            Representation::from_code(d.representation).unwrap_or(Representation::MultiLine);
        ui.add_enabled_ui(editable, |ui| {
            egui::ComboBox::from_id_salt("macro_box_representation")
                .selected_text(i.tr(r.label()))
                .show_ui(ui, |ui| {
                    for x in Representation::ALL {
                        ui.selectable_value(&mut r, x, i.tr(x.label()));
                    }
                })
                .response
                .labelled_by(l.id);
        });
        d.representation = r.code();
        ui.end_row();
        let l = ui.label(i.tr("Variant"));
        ui.add_enabled_ui(editable, |ui| {
            egui::ComboBox::from_id_salt("macro_box_variant")
                .selected_text(d.variant.to_string())
                .show_ui(ui, |ui| {
                    for c in seized_core::macros::LETTERS {
                        ui.selectable_value(&mut d.variant, c, c.to_string());
                    }
                })
                .response
                .labelled_by(l.id);
        });
        ui.end_row();
        for (label, v) in [
            ("Version", &mut d.version),
            ("Source project", &mut d.source_project),
            ("Source / reference", &mut d.source_reference),
            ("Description", &mut d.description),
        ] {
            let l = ui.label(i.tr(label));
            ui.add_enabled(editable, egui::TextEdit::singleline(v))
                .labelled_by(l.id);
            ui.end_row();
        }
        ui.label("");
        ui.add_enabled(
            editable,
            egui::Checkbox::new(&mut d.manual, i.tr("Manual object assignment")),
        );
        ui.end_row();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::build_registry;
    use crate::actions::tests::test_state;
    use seized_core::action::ActionContext;
    use seized_geom::{Point, Shape};

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Shape {
        Shape::Rectangle {
            corner: Point::new(x, y),
            width: w,
            height: h,
            angle: 0.0,
        }
    }

    #[test]
    fn macro_boxes_in_a_macro_project() {
        // MAC-002 AC: switching to a macro project offers the insert-macro-box command.
        // MAC-005 AC: a subordinate box keeps its macro data read-only. MAC-009 AC: an
        // outside object assigned to a box is selected with it; discarding restores the
        // spatial content.
        let tmp = tempfile::tempdir().unwrap();
        let reg = build_registry();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.open_page(page);
        assert!(!reg.is_enabled(&s, "insert.macro_box"));
        s.set_setting(
            mb::PROJECT_TYPE_SETTING,
            Value::Text(mb::MACRO_PROJECT.into()),
        )
        .unwrap();
        assert!(s.is_macro_project());
        assert!(reg.is_enabled(&s, "insert.macro_box"));
        reg.execute(&mut s, "insert.macro_box", &mut ActionContext::new())
            .unwrap();
        assert!(matches!(
            s.tools.active,
            crate::tools::Tool::PlaceBox {
                kind: crate::tools::BoxKind::Macro,
                ..
            }
        ));
        s.tools.cancel();
        s.insert_box(
            page,
            crate::tools::BoxKind::Macro,
            rect(0.0, 0.0, 100.0, 100.0),
        )
        .unwrap();
        let Some(Dialog::MacroBox(mut d)) = s.dialog.take() else {
            panic!("the Macro box tab opens")
        };
        assert_eq!(d.usage, Usage::Defining);
        d.name = "Starter".into();
        d.description = "Motor starter".into();
        s.apply_macro_box(&d).unwrap();
        let b = d.id;
        let text =
            |s: &AppState, k: &str| s.session().unwrap().doc.get(b).unwrap().text(k).to_string();
        assert_eq!(text(&s, mb::NAME_KEY), "Starter");
        // Subordinate: only the usage changes.
        d.usage = Usage::Subordinate;
        d.name = "Other".into();
        assert!(!s.macro_box_editable(d.usage));
        s.apply_macro_box(&d).unwrap();
        assert_eq!(text(&s, mb::NAME_KEY), "Starter");
        // Content: inside by anchor, or assigned.
        let add = |s: &mut AppState, x: f64| {
            let (id, c) = seized_core::graphics::new_element(
                page,
                Shape::Point {
                    at: Point::new(x, 50.0),
                },
            );
            s.commit_on_page(page, "e".into(), vec![c]).unwrap();
            id
        };
        let inside = add(&mut s, 50.0);
        let outside = add(&mut s, 150.0);
        s.element_selection.page = Some(page);
        s.element_selection.ids = [b, outside].into_iter().collect();
        reg.execute(&mut s, "edit.macro_box_assign", &mut ActionContext::new())
            .unwrap();
        s.element_selection.ids = [b].into_iter().collect();
        reg.execute(&mut s, "edit.macro_box_select", &mut ActionContext::new())
            .unwrap();
        assert!(s.element_selection.ids.contains(&outside));
        assert!(!s.element_selection.ids.contains(&inside));
        s.element_selection.ids = [b].into_iter().collect();
        reg.execute(&mut s, "edit.macro_box_discard", &mut ActionContext::new())
            .unwrap();
        reg.execute(&mut s, "edit.macro_box_select", &mut ActionContext::new())
            .unwrap();
        assert!(s.element_selection.ids.contains(&inside));
        assert!(!s.element_selection.ids.contains(&outside));
        // A copy of a box with its assigned object holds the object's copy.
        s.element_selection.ids = [b, outside].into_iter().collect();
        reg.execute(&mut s, "edit.macro_box_assign", &mut ActionContext::new())
            .unwrap();
        s.duplicate_elements(page, Point::new(0.0, -200.0), 2)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let copy = doc
            .children(page)
            .find(|o| mb::is(o) && o.id != b)
            .expect("the box's copy")
            .clone();
        let held = mb::members(doc, &copy);
        assert_eq!(held.len(), 1);
        assert_ne!(held[0], outside, "the copy of the assigned object");
    }

    #[test]
    fn a_box_saved_and_inserted_with_its_settings() {
        // MAC-009 Create macro: Save as preset from the box. MAC-006 AC: the active handle
        // holds the macro where it was set. MAC-004: the box leaves it to the project whether
        // it goes in; its protected group refuses moving one symbol. MAC-002/003: a box that
        // goes into a schematic project is referencing, naming its source project.
        let tmp = tempfile::tempdir().unwrap();
        let reg = build_registry();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.open_page(page);
        s.set_setting(
            mb::PROJECT_TYPE_SETTING,
            Value::Text(mb::MACRO_PROJECT.into()),
        )
        .unwrap();
        s.insert_box(
            page,
            crate::tools::BoxKind::Macro,
            rect(40.0, 150.0, 120.0, 80.0),
        )
        .unwrap();
        let Some(Dialog::MacroBox(mut d)) = s.dialog.take() else {
            panic!()
        };
        d.name = "Starter".into();
        d.settings.protected_group = true;
        d.settings.handle = Some((40.0, 230.0));
        s.apply_macro_box(&d).unwrap();
        let b = d.id;
        let a = seized_core::symbol::VariantName::A;
        let k1 = s
            .place_symbol(page, Point::new(60.0, 200.0), "IEC_Symbol", 1, a)
            .unwrap();
        s.place_symbol(page, Point::new(120.0, 200.0), "IEC_Symbol", 1, a)
            .unwrap();
        s.element_selection.page = Some(page);
        s.element_selection.ids = [b].into_iter().collect();
        reg.execute(&mut s, "edit.macro_box_save", &mut ActionContext::new())
            .unwrap();
        let Some(Dialog::SaveMacro(mut m)) = s.dialog.take() else {
            panic!("Save as opens")
        };
        assert_eq!(m.name, "Starter");
        assert_eq!(m.handle, Point::new(40.0, 230.0));
        assert!(
            s.element_selection.ids.contains(&k1),
            "the content goes along"
        );
        m.dir = tmp.path().join("macros").display().to_string();
        s.save_macro(&m, false).unwrap();
        let file = tmp.path().join("macros").join("Starter.sschwm");
        // Into a schematic project page, the box left to the project.
        s.set_setting(
            mb::PROJECT_TYPE_SETTING,
            Value::Text(mb::SCHEMATIC_PROJECT.into()),
        )
        .unwrap();
        let other = s
            .create_page("2", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.open_page(other);
        let insert = |s: &mut AppState, at: Point| {
            s.insert_macro(&file, 'A').unwrap();
            s.pick_point(other, at, false).unwrap();
            s.inserting = None;
            s.tools.cancel();
        };
        let boxes = |s: &AppState| -> Vec<Object> {
            s.session()
                .unwrap()
                .doc
                .children(other)
                .filter(|o| mb::is(o))
                .cloned()
                .collect()
        };
        insert(&mut s, Point::new(0.0, 100.0));
        assert!(boxes(&s).is_empty(), "the project says no");
        let doc = &s.session().unwrap().doc;
        let placed: Vec<ObjectId> = doc
            .children(other)
            .filter(|o| o.class == seized_core::function::CLASS)
            .map(|o| o.id)
            .collect();
        assert_eq!(placed.len(), 2);
        // The handle went to the picked point: the first symbol 20 mm right, 30 mm below.
        let at = seized_core::component::insertion_point(doc.get(placed[0]).unwrap()).unwrap();
        assert!(
            [Point::new(20.0, 70.0), Point::new(80.0, 70.0)].contains(&at),
            "{at:?}"
        );
        let moved = seized_core::command::Change::set(
            placed[0],
            seized_core::graphics::GEOMETRY_KEY,
            Value::Shape(Shape::Point {
                at: Point::new(0.0, 0.0),
            }),
        );
        assert!(
            s.commit_on_page(other, "move".into(), vec![moved]).is_err(),
            "a protected group moves whole"
        );
        s.set_setting(mb::INSERT_BOXES_SETTING, Value::Bool(true))
            .unwrap();
        insert(&mut s, Point::new(200.0, 100.0));
        let kept = boxes(&s);
        assert_eq!(kept.len(), 1);
        assert_eq!(mb::usage(&kept[0]), Usage::Referencing);
        assert!(!kept[0].text(mb::SOURCE_PROJECT_KEY).is_empty());
    }

    #[test]
    fn updates_follow_the_box_usage_and_keep_the_schematics_data() {
        // MAC-010: a referencing box's macro is updated keeping its DT and logical data (the
        // default scheme); a subordinate one asks first and is left out of Update all; a
        // defining one is refused. DEV-063: device protection travels in the macro, change
        // protection does not (DEV-062).
        use seized_core::protection;
        let tmp = tempfile::tempdir().unwrap();
        let reg = build_registry();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.open_page(page);
        s.set_setting(
            mb::PROJECT_TYPE_SETTING,
            Value::Text(mb::MACRO_PROJECT.into()),
        )
        .unwrap();
        s.insert_box(
            page,
            crate::tools::BoxKind::Macro,
            rect(40.0, 150.0, 80.0, 80.0),
        )
        .unwrap();
        let Some(Dialog::MacroBox(mut d)) = s.dialog.take() else {
            panic!()
        };
        d.name = "Coil".into();
        s.apply_macro_box(&d).unwrap();
        let b = d.id;
        let k = s
            .place_symbol(
                page,
                Point::new(60.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        let protect = {
            let doc = &s.session().unwrap().doc;
            vec![
                protection::set_device(k, true),
                protection::set_source(doc.get(page).unwrap(), protection::Source::Manual, false),
            ]
        };
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit_system("protect", protect)
            .unwrap();
        s.element_selection.page = Some(page);
        s.element_selection.ids = [b].into_iter().collect();
        reg.execute(&mut s, "edit.macro_box_save", &mut ActionContext::new())
            .unwrap();
        let Some(Dialog::SaveMacro(mut m)) = s.dialog.take() else {
            panic!()
        };
        m.dir = tmp.path().join("macros").display().to_string();
        s.save_macro(&m, false).unwrap();
        let file = tmp.path().join("macros").join("Coil.sschwm");
        s.set_setting(
            mb::PROJECT_TYPE_SETTING,
            Value::Text(mb::SCHEMATIC_PROJECT.into()),
        )
        .unwrap();
        s.set_setting(mb::INSERT_BOXES_SETTING, Value::Bool(true))
            .unwrap();
        let other = s
            .create_page("2", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.open_page(other);
        s.insert_macro(&file, 'A').unwrap();
        s.pick_point(other, Point::new(0.0, 100.0), false).unwrap();
        s.inserting = None;
        s.tools.cancel();
        let coil = |s: &AppState| {
            s.session()
                .unwrap()
                .doc
                .children(other)
                .find(|o| o.class == seized_core::function::CLASS)
                .unwrap()
                .clone()
        };
        let placed = coil(&s);
        assert!(protection::device(&placed), "device protection travels");
        assert!(protection::sources(&placed).is_empty());
        s.element_selection.page = Some(other);
        s.element_selection.ids = [placed.id].into_iter().collect();
        assert!(
            reg.execute(&mut s, "edit.update_macro", &mut ActionContext::new())
                .is_err(),
            "not while device-protected"
        );
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit_system("lift", vec![protection::set_device(placed.id, false)])
            .unwrap();
        let text = seized_core::function::FUNCTION_TEXT_KEY;
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit(
                "text",
                vec![seized_core::command::Change::set(
                    placed.id,
                    text,
                    Value::MlText(seized_core::value::MlText::single(
                        seized_core::value::Lang::new("en"),
                        "Pump",
                    )),
                )],
            )
            .unwrap();
        let dt = seized_core::device_tag::blocks_of(&placed);
        s.element_selection.page = Some(other);
        s.element_selection.ids = [placed.id].into_iter().collect();
        reg.execute(&mut s, "edit.update_macro", &mut ActionContext::new())
            .unwrap();
        let updated = coil(&s);
        assert_ne!(updated.id, placed.id, "replaced from the file");
        assert_eq!(seized_core::device_tag::blocks_of(&updated), dt);
        assert!(updated.get(text).is_some(), "the logical data stay");
        assert!(protection::device(&updated), "the file's protection again");
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit_system("lift", vec![protection::set_device(updated.id, false)])
            .unwrap();
        assert_eq!(s.update_all_macros().unwrap(), 1);
        // Subordinate: asks first, and Update all leaves it out.
        let inserted_box = s
            .session()
            .unwrap()
            .doc
            .children(other)
            .find(|o| mb::is(o))
            .unwrap()
            .id;
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("sub", mb::set_usage(inserted_box, Usage::Subordinate))
            .unwrap();
        assert_eq!(s.update_all_macros().unwrap(), 0);
        s.element_selection.ids = [coil(&s).id].into_iter().collect();
        reg.execute(&mut s, "edit.update_macro", &mut ActionContext::new())
            .unwrap();
        assert!(matches!(
            s.dialog,
            Some(Dialog::ConfirmSubordinateUpdate { .. })
        ));
        s.dialog = None;
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("def", mb::set_usage(inserted_box, Usage::Defining))
            .unwrap();
        let id = coil(&s).id;
        assert!(s.exchange_macro_variant(id, None).is_err());
        reg.execute(&mut s, "settings.macro_update", &mut ActionContext::new())
            .unwrap();
        assert!(matches!(s.dialog, Some(Dialog::MacroUpdateSettings(_))));
    }

    #[test]
    fn a_boxs_parts_data_assignment_goes_into_its_macro() {
        // MAC-014: the Parts data assignment tab of a macro box; Create macro takes it into
        // the macro saved from the box.
        use seized_core::parts_data::{Assignments, Element};
        let tmp = tempfile::tempdir().unwrap();
        let reg = build_registry();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.open_page(page);
        s.set_setting(
            mb::PROJECT_TYPE_SETTING,
            Value::Text(mb::MACRO_PROJECT.into()),
        )
        .unwrap();
        s.insert_box(
            page,
            crate::tools::BoxKind::Macro,
            rect(40.0, 150.0, 80.0, 80.0),
        )
        .unwrap();
        let Some(Dialog::MacroBox(mut d)) = s.dialog.take() else {
            panic!()
        };
        let k = s
            .place_symbol(
                page,
                Point::new(60.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        let mut a = Assignments::default();
        a.set(
            k,
            seized_core::function::FUNCTION_TEXT_KEY,
            0,
            vec![Element::part("part.description")],
        );
        d.name = "Coil".into();
        d.parts_data = a.clone();
        s.apply_macro_box(&d).unwrap();
        s.open_macro_box(d.id);
        let Some(Dialog::MacroBox(again)) = s.dialog.take() else {
            panic!()
        };
        assert_eq!(again.parts_data, a);
        s.element_selection.page = Some(page);
        s.element_selection.ids = [d.id].into_iter().collect();
        reg.execute(&mut s, "edit.macro_box_save", &mut ActionContext::new())
            .unwrap();
        let Some(Dialog::SaveMacro(m)) = s.dialog.take() else {
            panic!()
        };
        assert_eq!(m.parts_data, a);
    }
}
