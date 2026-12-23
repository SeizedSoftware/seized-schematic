//! The configuration of user-defined properties (T3.20; spec EDT-054…058; ADR-0032):
//! Project data > User-defined properties. The properties as a tree by the dots of their
//! identifying names, find and the "do not use anymore" filter; New, Import and Export; the
//! General and Display tabs of the selected one; and the Extras: usage, marking the unused,
//! removing the marked, the users into the search results.
//!
//! The same dialog configures the parts database's properties (T5.3, PART-020, EDT-054):
//! assigned to parts, optionally valid for part references. A project shows the copies its
//! stored parts brought read-only.

use seized_core::object::ObjectId;
use seized_core::props::class;
use seized_core::user_properties::{self as up, CATEGORIES, DisplayType, FieldType, UserProperty};
use seized_core::value::Lang;

use crate::i18n::I18n;
use crate::property_panel::GridDoc;
use crate::state::AppState;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    General,
    Display,
}

/// The dialog's state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct UserPropsDialog {
    /// Whose properties: the project's or the parts database's.
    pub target: GridDoc,
    /// The property being edited: a new one until it is created.
    pub draft: Option<UserProperty>,
    pub is_new: bool,
    pub tab: Tab,
    pub find: String,
    /// Only the properties marked "do not use anymore" (EDT-057).
    pub only_unused: bool,
    /// The usage counts, once checked (EDT-057 Extras).
    pub usage: Option<std::collections::BTreeMap<String, usize>>,
    /// A list value being typed.
    pub new_value: String,
    /// The format editor on the block format.
    pub format_editing: Option<Box<crate::format_editor::FormatEditor>>,
    pub error: Option<String>,
    pub message: Option<String>,
}

fn assignment_label(c: &str) -> &'static str {
    match c {
        class::PROJECT => "Project",
        class::PAGE => "Page",
        seized_core::interruption::CLASS => "Interruption point",
        seized_core::bundle::CLASS => "Bundle connection point",
        seized_core::connection::CLASS => "Connection (with definition points)",
        _ => "Function",
    }
}

impl AppState {
    /// Opens the configuration of user-defined properties of `target`.
    pub fn open_user_properties(&mut self, target: GridDoc) -> Result<(), String> {
        self.grid_session(target).ok_or(match target {
            GridDoc::Project => "no project is open",
            GridDoc::Parts => "no parts database is open",
            GridDoc::Library => "no harness library is open",
        })?;
        self.user_props = Some(UserPropsDialog {
            target,
            ..Default::default()
        });
        Ok(())
    }

    /// The object new properties of `target` go under: the project, or the database root.
    fn user_property_root(&self, target: GridDoc) -> Result<ObjectId, String> {
        match target {
            GridDoc::Project => Ok(self
                .session()
                .ok_or("no project is open")?
                .doc
                .of_class(class::PROJECT)
                .next()
                .ok_or("the project has no project object")?
                .id),
            GridDoc::Parts => Ok(self.parts.as_ref().ok_or("no parts database is open")?.root),
            GridDoc::Library => Ok(self
                .harness_library
                .as_ref()
                .ok_or("no harness library is open")?
                .db
                .root),
        }
    }

    /// Stores the draft: creates a new property, or updates the existing one (EDT-056/057).
    pub fn save_user_property(
        &mut self,
        target: GridDoc,
        p: &UserProperty,
        is_new: bool,
    ) -> Result<(), String> {
        let root = self.user_property_root(target)?;
        let s = self.grid_session(target).ok_or("nothing is open")?;
        let changes = if is_new {
            vec![up::create(&s.doc, root, p)?.1]
        } else {
            up::update(&s.doc, p)?
        };
        self.user_property_step(target, "User-defined property", changes)
    }

    /// One of the Extras or the deletion stages, committed as one step (EDT-057/058).
    pub fn user_property_step(
        &mut self,
        target: GridDoc,
        label: &str,
        changes: Vec<seized_core::command::Change>,
    ) -> Result<(), String> {
        let label = self.i18n.tr(label).to_string();
        let session = match target {
            GridDoc::Project => &mut self.project.as_mut().ok_or("no project is open")?.session,
            GridDoc::Parts => &mut self.parts_database()?.session,
            GridDoc::Library => {
                &mut self
                    .harness_library
                    .as_mut()
                    .ok_or("no harness library is open")?
                    .db
                    .session
            }
        };
        session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())
    }

    /// `value` joins the list of self-extending property `key` (EDT-057).
    pub fn extend_user_list(&mut self, key: &str, value: &str) {
        let Some(change) = self
            .session()
            .and_then(|s| up::find(&s.doc, key))
            .and_then(|p| up::extend_list(&p, value))
        else {
            return;
        };
        if let Err(e) =
            self.user_property_step(GridDoc::Project, "Extend the selection list", vec![change])
        {
            self.status = e;
        }
    }

    /// Update selection list (UI-032): the list of user-defined property `key` takes the
    /// values in use and drops the unused ones, as one step.
    pub fn update_user_list(&mut self, key: &str) {
        let changes = self
            .session()
            .and_then(|s| Some(up::update_list(&s.doc, &up::find(&s.doc, key)?)))
            .unwrap_or_default();
        if changes.is_empty() {
            return;
        }
        if let Err(e) = self.user_property_step(GridDoc::Project, "Update selection list", changes)
        {
            self.status = e;
        }
    }

    /// Writes the properties in use to XML `file` (EDT-057 Export).
    pub fn export_user_properties(
        &self,
        target: GridDoc,
        file: &std::path::Path,
    ) -> Result<(), String> {
        let doc = &self.grid_session(target).ok_or("nothing is open")?.doc;
        std::fs::write(file, seized_store::user_property_xml::to_xml(&up::all(doc)))
            .map_err(|e| format!("{}: {e}", file.display()))
    }

    /// Adds the properties of XML `file` (EDT-057 Import): how many were added, and the
    /// names skipped because the project has them or they are invalid. With `overwrite`
    /// (API-031) a same-named property takes the file's definition where its identifying
    /// name, assignment and field type allow; it then counts as added.
    pub fn import_user_properties(
        &mut self,
        target: GridDoc,
        file: &std::path::Path,
        overwrite: bool,
    ) -> Result<(usize, Vec<String>), String> {
        let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let props = seized_store::user_property_xml::from_xml(&text)
            .map_err(|e| format!("{}: {e}", file.display()))?;
        let root = self.user_property_root(target)?;
        let s = self.grid_session(target).ok_or("nothing is open")?;
        // A database takes part properties only, a project no part properties.
        let (fit, mut unfit): (Vec<UserProperty>, Vec<UserProperty>) = props
            .into_iter()
            .partition(|p| p.is_part_property() == (target == GridDoc::Parts));
        let (mut changes, mut skipped) = up::import(&s.doc, root, &fit);
        skipped.extend(unfit.drain(..).map(|p| p.name));
        let mut n = changes.len();
        if overwrite {
            let mut kept = Vec::new();
            for name in skipped {
                let updated = up::find(&s.doc, &name).and_then(|old| {
                    let new = fit.iter().find(|p| p.name == name)?;
                    up::update(
                        &s.doc,
                        &UserProperty {
                            id: old.id,
                            ..new.clone()
                        },
                    )
                    .ok()
                });
                match updated {
                    Some(c) => {
                        changes.extend(c);
                        n += 1;
                    }
                    None => kept.push(name),
                }
            }
            skipped = kept;
        }
        self.user_property_step(target, "Import user-defined properties", changes)?;
        Ok((n, skipped))
    }
}

/// Draws the dialog opened by [`AppState::open_user_properties`].
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.user_props.take() else {
        return;
    };
    let i = state.i18n.clone();
    // The block format's own editor, over the dialog.
    if let Some(mut ed) = d.format_editing.take() {
        match crate::format_editor::editor_ui(state, ctx, &mut ed) {
            Some(true) => {
                if let Some(p) = d.draft.as_mut() {
                    p.format = (!ed.format.elements.is_empty()).then(|| ed.format.clone());
                }
            }
            Some(false) => {}
            None => d.format_editing = Some(ed),
        }
        state.user_props = Some(d);
        return;
    }
    let mut open = true;
    let title = match d.target {
        GridDoc::Project => "User-defined properties",
        GridDoc::Parts => "User-defined properties of parts",
        GridDoc::Library => "User-defined properties of the harness library",
    };
    egui::Window::new(i.tr(title))
        .id(egui::Id::unique("user_properties"))
        .open(&mut open)
        .default_width(780.0)
        .show(ctx, |ui| {
            toolbar(state, ui, &i, &mut d);
            ui.separator();
            ui.columns(2, |cols| {
                tree(state, &mut cols[0], &i, &mut d);
                editor(state, &mut cols[1], &i, &mut d);
            });
            if let Some(e) = &d.error {
                ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
            }
            if let Some(m) = &d.message {
                ui.label(m);
            }
        });
    if open {
        state.user_props = Some(d);
    }
}

fn toolbar(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut UserPropsDialog) {
    ui.horizontal_wrapped(|ui| {
        if ui.button(i.tr("New")).clicked() {
            d.draft = Some(match d.target {
                GridDoc::Project => UserProperty::new(""),
                GridDoc::Parts | GridDoc::Library => UserProperty::for_parts(""),
            });
            d.is_new = true;
            d.tab = Tab::General;
            d.error = None;
        }
        if ui.button(i.tr("Import…")).clicked()
            && let Some(f) = state
                .picker
                .open_file(&state.projects_dir, crate::picker::FileKind::Xml)
        {
            match state.import_user_properties(d.target, &f, false) {
                Ok((n, skipped)) => {
                    d.message = Some(if skipped.is_empty() {
                        format!("{n} {}", i.tr("property(ies) imported"))
                    } else {
                        format!(
                            "{n} {}; {}: {}",
                            i.tr("property(ies) imported"),
                            i.tr("skipped"),
                            skipped.join(", ")
                        )
                    });
                }
                Err(e) => d.error = Some(e),
            }
        }
        if ui.button(i.tr("Export…")).clicked()
            && let Some(f) = state.picker.save_file(
                &state.projects_dir,
                "user_properties.xml",
                crate::picker::FileKind::Xml,
            )
            && let Err(e) = state.export_user_properties(d.target, &f)
        {
            d.error = Some(e);
        }
        ui.separator();
        if ui.button(i.tr("Check usage")).clicked()
            && let Some(s) = state.grid_session(d.target)
        {
            d.usage = Some(
                up::all(&s.doc)
                    .into_iter()
                    .map(|p| {
                        let n = up::usage(&s.doc, &p.name);
                        (p.name, n)
                    })
                    .collect(),
            );
        }
        if ui
            .button(i.tr("Mark the unused as do not use anymore"))
            .clicked()
            && let Some(changes) = state
                .grid_session(d.target)
                .map(|s| up::mark_unused(&s.doc))
        {
            let n = changes.len();
            match state.user_property_step(d.target, "Mark unused properties", changes) {
                Ok(()) => d.message = Some(format!("{n} {}", i.tr("property(ies) marked"))),
                Err(e) => d.error = Some(e),
            }
        }
        if ui.button(i.tr("Remove the marked")).clicked()
            && let Some((changes, kept)) = state
                .grid_session(d.target)
                .map(|s| up::remove_marked(&s.doc))
        {
            let n = changes.len();
            match state.user_property_step(d.target, "Remove marked properties", changes) {
                Ok(()) => {
                    // EDT-058: still used, a marked property stays.
                    let kept: Vec<String> = kept
                        .iter()
                        .map(|(name, n)| format!("{name} ({n})"))
                        .collect();
                    d.message = Some(if kept.is_empty() {
                        format!("{n} {}", i.tr("property(ies) removed"))
                    } else {
                        format!(
                            "{n} {}; {}: {}",
                            i.tr("property(ies) removed"),
                            i.tr("still used"),
                            kept.join(", ")
                        )
                    });
                    if d.draft.as_ref().is_some_and(|p| {
                        state
                            .grid_session(d.target)
                            .is_some_and(|s| s.doc.get(p.id).is_none())
                    }) && !d.is_new
                    {
                        d.draft = None;
                    }
                }
                Err(e) => d.error = Some(e),
            }
        }
    });
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut d.find).labelled_by(l.id);
        ui.checkbox(&mut d.only_unused, i.tr("Only show do not use anymore"));
    });
}

/// The properties as a tree by the levels of their names (EDT-057: dots make sub-levels).
fn tree(state: &AppState, ui: &mut egui::Ui, i: &I18n, d: &mut UserPropsDialog) {
    let Some(s) = state.grid_session(d.target) else {
        return;
    };
    let lang = state.lang.clone();
    let needle = d.find.trim().to_lowercase();
    let props: Vec<UserProperty> = up::all(&s.doc)
        .into_iter()
        .filter(|p| p.do_not_use == d.only_unused || (!d.only_unused && !p.do_not_use))
        .filter(|p| {
            needle.is_empty()
                || p.name.to_lowercase().contains(&needle)
                || p.label(&lang, &lang).to_lowercase().contains(&needle)
        })
        .collect();
    egui::ScrollArea::vertical()
        .id_salt("user_props_tree")
        .max_height(420.0)
        .show(ui, |ui| {
            if props.is_empty() {
                ui.weak(i.tr("No user-defined properties"));
            }
            let mut shown_levels: Vec<String> = Vec::new();
            for p in &props {
                let levels: Vec<&str> = p.name.split('.').collect();
                // The level headings not yet shown, indented by depth.
                for depth in 0..levels.len() - 1 {
                    let prefix = levels[..=depth].join(".");
                    if !shown_levels.contains(&prefix) {
                        ui.horizontal(|ui| {
                            ui.add_space(depth as f32 * 14.0);
                            ui.strong(levels[depth]);
                        });
                        shown_levels.push(prefix);
                    }
                }
                let usage = d
                    .usage
                    .as_ref()
                    .and_then(|u| u.get(&p.name))
                    .map(|n| format!(" ({n})"))
                    .unwrap_or_default();
                let label = format!("{}{usage}", p.label(&lang, &lang));
                let selected = d.draft.as_ref().is_some_and(|x| x.id == p.id) && !d.is_new;
                ui.horizontal(|ui| {
                    ui.add_space((levels.len() - 1) as f32 * 14.0);
                    if ui
                        .selectable_label(selected, label)
                        .on_hover_text(&p.name)
                        .clicked()
                    {
                        d.draft = Some(p.clone());
                        d.is_new = false;
                        d.error = None;
                    }
                });
            }
        });
}

/// The selected property's General and Display tabs, Apply, and its users.
fn editor(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut UserPropsDialog) {
    let lang = state.lang.clone();
    let Some(p) = d.draft.as_mut() else {
        ui.weak(i.tr("Select a property, or make a new one."));
        return;
    };
    ui.horizontal(|ui| {
        ui.selectable_value(&mut d.tab, Tab::General, i.tr("General"));
        ui.selectable_value(&mut d.tab, Tab::Display, i.tr("Display"));
    });
    ui.separator();
    let is_new = d.is_new;
    // EDT-054: a project's copy of a part property is changed in the parts database.
    if p.from_parts {
        ui.weak(i.tr("From the parts database: changed there"));
    }
    let target = d.target;
    match d.tab {
        Tab::General => general_ui(ui, i, &lang, p, is_new, target),
        Tab::Display => {
            if display_ui(ui, i, p) {
                let class = p
                    .assignments
                    .first()
                    .cloned()
                    .unwrap_or_else(|| seized_core::function::CLASS.to_string());
                d.format_editing = Some(Box::new(crate::format_editor::FormatEditor::new(
                    &class,
                    p.format.clone().unwrap_or_default(),
                    None,
                    false,
                )));
            }
            list_ui(ui, i, p, &mut d.new_value);
        }
    }
    let draft = p.clone();
    ui.separator();
    ui.horizontal(|ui| {
        let label = if is_new { "Create" } else { "Apply" };
        if ui
            .add_enabled(!draft.from_parts, egui::Button::new(i.tr(label)))
            .clicked()
        {
            match state.save_user_property(target, &draft, is_new) {
                Ok(()) => {
                    d.error = None;
                    d.is_new = false;
                    // The stored one, with its object.
                    d.draft = state
                        .grid_session(target)
                        .and_then(|s| up::find(&s.doc, &draft.name));
                    d.message = Some(format!("{} {}", i.tr("Saved"), draft.name));
                }
                Err(e) => d.error = Some(e),
            }
            return;
        }
        if !is_new
            && target == GridDoc::Project
            && ui
                .button(i.tr("Insert users into the search results"))
                .clicked()
        {
            let users = state
                .session()
                .map(|s| up::users(&s.doc, &draft.name))
                .unwrap_or_default();
            match state.insert_into_results(&users) {
                Ok(n) => d.message = Some(format!("{n} {}", i.tr("object(s) inserted"))),
                Err(e) => d.error = Some(e),
            }
        }
    });
}

fn general_ui(
    ui: &mut egui::Ui,
    i: &I18n,
    lang: &Lang,
    p: &mut UserProperty,
    is_new: bool,
    target: GridDoc,
) {
    egui::Grid::new("user_prop_general")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Identifying name"));
            if is_new {
                ui.text_edit_singleline(&mut p.name).labelled_by(l.id);
            } else {
                ui.label(&p.name).labelled_by(l.id);
            }
            ui.end_row();
            for (label, m) in [
                ("Displayed name", &mut p.displayed),
                ("Description", &mut p.description),
            ] {
                let l = ui.label(i.tr(label));
                let mut text = m.get_exact(lang).unwrap_or("").to_string();
                if ui
                    .text_edit_singleline(&mut text)
                    .labelled_by(l.id)
                    .changed()
                {
                    m.set(lang.clone(), text);
                }
                ui.end_row();
            }
            // Fixed once the property exists (EDT-057).
            ui.label(i.tr("Assignment"));
            ui.horizontal_wrapped(|ui| {
                // A database's properties are the parts' (EDT-057: "part - parts only").
                if target == GridDoc::Parts || p.is_part_property() {
                    ui.label(i.tr("Part"));
                    ui.add_enabled(
                        is_new,
                        egui::Checkbox::new(
                            &mut p.part_references,
                            i.tr("Also valid for part references"),
                        ),
                    );
                    return;
                }
                for c in up::ASSIGNABLE {
                    let mut on = p.assignments.iter().any(|a| a == c);
                    if ui
                        .add_enabled(
                            is_new,
                            egui::Checkbox::new(&mut on, i.tr(assignment_label(c))),
                        )
                        .changed()
                    {
                        if on {
                            p.assignments.push(c.to_string());
                        } else {
                            p.assignments.retain(|a| a != c);
                        }
                    }
                }
            });
            ui.end_row();
            let l = ui.label(i.tr("Field type"));
            ui.add_enabled_ui(is_new, |ui| {
                egui::ComboBox::from_id_salt("user_prop_field")
                    .selected_text(i.tr(p.field.label()))
                    .show_ui(ui, |ui| {
                        for f in FieldType::ALL {
                            ui.selectable_value(&mut p.field, f, i.tr(f.label()));
                        }
                    })
                    .response
                    .labelled_by(l.id);
            });
            ui.end_row();
            if p.field == FieldType::ValueWithUnit {
                let l = ui.label(i.tr("Unit group"));
                let shown = seized_core::units::UnitGroup::from_key(&p.unit_group).map_or_else(
                    || i.tr("None").to_string(),
                    |g| g.display_name().to_string(),
                );
                egui::ComboBox::from_id_salt("user_prop_unit")
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut p.unit_group, String::new(), i.tr("None"));
                        for g in seized_core::units::UnitGroup::ALL {
                            ui.selectable_value(
                                &mut p.unit_group,
                                g.key().to_string(),
                                g.display_name(),
                            );
                        }
                    })
                    .response
                    .labelled_by(l.id);
                ui.end_row();
            }
            ui.label("");
            ui.add_enabled(
                p.field == FieldType::MlText,
                egui::Checkbox::new(&mut p.translate, i.tr("Translate the value")),
            );
            ui.end_row();
            ui.label("");
            ui.checkbox(&mut p.do_not_use, i.tr("Do not use anymore"));
            ui.end_row();
        });
}

/// The Display tab; true when the block format's editor is asked for.
fn display_ui(ui: &mut egui::Ui, i: &I18n, p: &mut UserProperty) -> bool {
    let mut edit_format = false;
    egui::Grid::new("user_prop_display")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Display type"));
            egui::ComboBox::from_id_salt("user_prop_display_type")
                .selected_text(i.tr(p.display.label()))
                .show_ui(ui, |ui| {
                    for t in DisplayType::ALL.into_iter().filter(|t| t.fits(p.field)) {
                        ui.selectable_value(&mut p.display, t, i.tr(t.label()));
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Category"));
            egui::ComboBox::from_id_salt("user_prop_category")
                .selected_text(i.tr(CATEGORIES.get(p.category).unwrap_or(&CATEGORIES[0])))
                .show_ui(ui, |ui| {
                    for (k, c) in CATEGORIES.iter().enumerate() {
                        ui.selectable_value(&mut p.category, k, i.tr(c));
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
            ui.label("");
            ui.checkbox(&mut p.write_protected, i.tr("Write-protected"));
            ui.end_row();
            if p.display == DisplayType::BlockProperty {
                let l = ui.label(i.tr("Block format"));
                ui.horizontal(|ui| {
                    if ui
                        .button("…")
                        .labelled_by(l.id)
                        .on_hover_text(i.tr("Edit the format"))
                        .clicked()
                    {
                        edit_format = true;
                    }
                    let class = p
                        .assignments
                        .first()
                        .map_or(seized_core::function::CLASS, String::as_str);
                    ui.label(
                        p.format
                            .as_ref()
                            .map(|f| crate::format_editor::summary(f, class, i))
                            .unwrap_or_default(),
                    );
                });
                ui.end_row();
                ui.label("");
                ui.checkbox(
                    &mut p.local_format,
                    i.tr("Block format at the object rewritable"),
                );
                ui.end_row();
            }
        });
    edit_format
}

/// The list values (EDT-057: default values with new, delete and order).
fn list_ui(ui: &mut egui::Ui, i: &I18n, p: &mut UserProperty, new_value: &mut String) {
    if !matches!(
        p.display,
        DisplayType::List | DisplayType::FreeWithList | DisplayType::SelfExtendingList
    ) {
        return;
    }
    ui.strong(i.tr("Selection list"));
    let mut action: Option<(usize, i8)> = None;
    for (k, v) in p.list.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.label(v);
            if ui.small_button(i.tr("Up")).clicked() {
                action = Some((k, -1));
            }
            if ui.small_button(i.tr("Down")).clicked() {
                action = Some((k, 1));
            }
            if ui.small_button("×").on_hover_text(i.tr("Remove")).clicked() {
                action = Some((k, 0));
            }
        });
    }
    match action {
        Some((k, 0)) => {
            p.list.remove(k);
        }
        Some((k, -1)) if k > 0 => p.list.swap(k, k - 1),
        Some((k, 1)) if k + 1 < p.list.len() => p.list.swap(k, k + 1),
        _ => {}
    }
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("New value"));
        ui.add(egui::TextEdit::singleline(new_value).desired_width(160.0))
            .labelled_by(l.id);
        if ui.button(i.tr("Add")).clicked() && !new_value.trim().is_empty() {
            p.list.push(new_value.trim().to_string());
            new_value.clear();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::{Checked, test_state};
    use seized_core::value::MlText;

    fn state(dir: &std::path::Path) -> Checked {
        std::fs::create_dir_all(dir).unwrap();
        let mut s = test_state(dir);
        s.create_project(dir, "P").unwrap();
        s
    }

    #[test]
    fn update_selection_list_takes_the_values_in_use() {
        // UI-032: Update selection list adds the values in use and drops unused ones.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path());
        let mut p = UserProperty::new("Acme.Maker");
        p.assignments = vec![class::PAGE.into()];
        p.display = DisplayType::FreeWithList;
        p.list = vec!["Old".into()];
        s.save_user_property(GridDoc::Project, &p, true).unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.set_property(
            &[page],
            "Acme.Maker",
            0,
            Some(seized_core::value::Value::Text("Used".into())),
        )
        .unwrap();
        s.update_user_list("Acme.Maker");
        let list = up::find(&s.session().unwrap().doc, "Acme.Maker")
            .unwrap()
            .list;
        assert_eq!(list, ["Used"]);
    }

    #[test]
    fn properties_are_made_saved_exported_and_imported() {
        // EDT-056 acceptance: the new property appears on assigned objects.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path());
        let mut p = UserProperty::new("Acme.Rating");
        p.displayed = MlText::single(s.lang.clone(), "Rating");
        p.assignments = vec![class::PAGE.into()];
        s.save_user_property(GridDoc::Project, &p, true).unwrap();
        let reg = &s.session().unwrap().registry;
        assert_eq!(reg.get(class::PAGE, "Acme.Rating").unwrap().name, "Rating");
        // Changing it keeps the identity; its name is fixed.
        let mut stored = up::find(&s.session().unwrap().doc, "Acme.Rating").unwrap();
        stored.display = DisplayType::List;
        stored.list = vec!["A".into()];
        s.save_user_property(GridDoc::Project, &stored, false)
            .unwrap();
        assert!(matches!(
            &s.session()
                .unwrap()
                .registry
                .get(class::PAGE, "Acme.Rating")
                .unwrap()
                .editor,
            seized_core::props::Editor::Choice(_)
        ));
        stored.name = "Acme.Other".into();
        assert!(
            s.save_user_property(GridDoc::Project, &stored, false)
                .is_err()
        );
        // Export, and import into a project without it.
        let file = tmp.path().join("props.xml");
        s.export_user_properties(GridDoc::Project, &file).unwrap();
        let mut t = state(&tmp.path().join("second"));
        assert_eq!(
            t.import_user_properties(GridDoc::Project, &file, false)
                .unwrap(),
            (1, Vec::new())
        );
        assert_eq!(
            t.import_user_properties(GridDoc::Project, &file, false)
                .unwrap(),
            (0, vec!["Acme.Rating".into()])
        );
    }

    #[test]
    fn the_harness_library_has_its_own_user_defined_properties() {
        use seized_core::harness_library::ItemType;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        s.open_user_properties(GridDoc::Library).unwrap();
        // HLIB-022 AC: "a.b" is accepted; ".a", "ab" and "a." are refused.
        let p = |n: &str| UserProperty {
            field: FieldType::Text,
            ..UserProperty::for_parts(n)
        };
        s.save_user_property(GridDoc::Library, &p("a.b"), true)
            .unwrap();
        for bad in [".a", "ab", "a."] {
            assert!(
                s.save_user_property(GridDoc::Library, &p(bad), true)
                    .is_err(),
                "{bad}"
            );
        }
        // The property is the library's own: on a part, used, it is kept when the marked
        // ones are removed, and reported.
        let data = seized_core::harness_part::NewItem {
            number: "C-1".into(),
            category: "Connectors".into(),
            ..Default::default()
        };
        let part = s.create_harness_item(ItemType::Connector, &data).unwrap();
        s.set_harness_text(part, "a.b", "red").unwrap();
        let doc = s.library_doc().unwrap();
        let id = up::find(doc, "a.b").unwrap().id;
        let marked = up::mark(&[id], true);
        s.user_property_step(GridDoc::Library, "Mark", marked)
            .unwrap();
        let (changes, kept) = up::remove_marked(s.library_doc().unwrap());
        assert!(changes.is_empty());
        assert_eq!(kept, vec![("a.b".to_string(), 1)]);
    }
}
