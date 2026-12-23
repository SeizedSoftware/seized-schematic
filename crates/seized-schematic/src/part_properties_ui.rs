//! User-defined properties of parts in the parts editor (T5.3; spec PART-020, EDT-054…058):
//! the variant's User-defined properties tab, the property schemes, globally assigning a
//! scheme, and migrating legacy free properties.

use std::collections::BTreeMap;

use seized_core::object::ObjectId;
use seized_core::part_properties::{self as pp, FreeProperty};
use seized_core::scheme::{SameName, SchemeOrigin};
use seized_core::user_properties::{self as up, FieldType, UserProperty};
use seized_core::value::Value;

use crate::i18n::I18n;
use crate::property_panel::GridDoc;
use crate::state::AppState;

/// The property schemes dialog (PART-020 "Configure schemes").
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SchemesDialog {
    pub scheme: String,
    /// The name typed for New.
    pub new_name: String,
    /// The property chosen for Add.
    pub add: String,
    /// A row's value being typed: (property, text).
    pub editing: Option<(String, String)>,
    /// Import replaces schemes of the same name instead of refusing the file.
    pub replace: bool,
    pub error: Option<String>,
    pub message: Option<String>,
}

/// What Migrate free properties does with one free property (PART-020).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Action {
    #[default]
    None,
    Delete,
    Migrate,
}

/// The Migrate free properties dialog (PART-020).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MigrateDialog {
    pub selected: Option<usize>,
    /// Per free property, by its index in the list: the action and the target property.
    pub actions: BTreeMap<usize, (Action, UserProperty)>,
    pub error: Option<String>,
    pub message: Option<String>,
}

impl AppState {
    /// The database's part properties in use, by name.
    pub fn part_properties(&self) -> Vec<UserProperty> {
        self.parts.as_ref().map_or_else(Vec::new, |db| {
            up::all(&db.session.doc)
                .into_iter()
                .filter(|p| p.is_part_property() && !p.do_not_use)
                .collect()
        })
    }

    /// Assigns `props` to `parts`, values they have staying (PART-020): how many values
    /// were added.
    pub fn assign_part_properties(
        &mut self,
        parts: &[ObjectId],
        props: &[(String, Value)],
    ) -> Result<usize, String> {
        let db = self.parts_database()?;
        let changes = pp::assign(&db.session.doc, parts, props);
        let n = changes.len();
        if n > 0 {
            db.session
                .commit("Assign properties", changes)
                .map_err(|e| e.to_string())?;
        }
        Ok(n)
    }

    /// The properties and values scheme `name` assigns.
    pub fn part_property_scheme(&self, name: &str) -> Result<Vec<(String, Value)>, String> {
        self.part_property_schemes
            .get(name)
            .map(pp::entries)
            .ok_or_else(|| format!("There is no scheme {name}"))
    }

    /// Globally assign properties (PART-020): scheme `name` to every part of the database.
    pub fn assign_part_scheme_globally(&mut self, name: &str) -> Result<usize, String> {
        let props = self.part_property_scheme(name)?;
        let db = self.parts_database()?;
        let changes = pp::assign_globally(&db.session.doc, &props);
        let n = changes.len();
        if n > 0 {
            db.session
                .commit("Globally assign properties", changes)
                .map_err(|e| e.to_string())?;
        }
        Ok(n)
    }

    /// Stores the values of scheme `name`, creating it when new.
    pub fn save_part_property_scheme(
        &mut self,
        name: &str,
        values: BTreeMap<String, Value>,
    ) -> Result<(), String> {
        let set = &mut self.part_property_schemes;
        if set.get(name).is_some() {
            set.save(name, values).map_err(|e| e.to_string())?;
        } else {
            set.create(name, "", SchemeOrigin::User, values)
                .map_err(|e| e.to_string())?;
        }
        self.save_user_schemes(&self.part_property_schemes)
    }

    pub fn delete_part_property_scheme(&mut self, name: &str) -> Result<(), String> {
        self.part_property_schemes
            .delete(name)
            .map_err(|e| e.to_string())?;
        self.save_user_schemes(&self.part_property_schemes)
    }

    /// Writes the user's property schemes to a file they name (NEWS-004): how many. The
    /// delivered ones are everywhere already.
    pub fn export_part_property_schemes(&self) -> Result<Option<usize>, String> {
        let set = &self.part_property_schemes;
        let own = set.of_origin(SchemeOrigin::User);
        let names: Vec<&str> = own.iter().map(|s| s.name.as_str()).collect();
        let text = set.export(&names).map_err(|e| e.to_string())?;
        let Some(path) = self.picker.save_file(
            &self.projects_dir,
            "part properties.toml",
            crate::picker::FileKind::Scheme,
        ) else {
            return Ok(None);
        };
        std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Some(names.len()))
    }

    /// Reads property schemes from a file the user names (NEWS-004): how many. A scheme of
    /// the same name is an error unless `replace`.
    pub fn import_part_property_schemes(&mut self, replace: bool) -> Result<Option<usize>, String> {
        let Some(path) = self
            .picker
            .open_file(&self.projects_dir, crate::picker::FileKind::Scheme)
        else {
            return Ok(None);
        };
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let same = if replace {
            SameName::Overwrite
        } else {
            SameName::Refuse
        };
        let names = self
            .part_property_schemes
            .import(&text, SchemeOrigin::User, same)
            .map_err(|e| e.to_string())?;
        self.save_user_schemes(&self.part_property_schemes)?;
        Ok(Some(names.len()))
    }

    /// The free properties of the database's parts.
    pub fn free_properties(&self) -> Vec<FreeProperty> {
        self.parts.as_ref().map_or_else(Vec::new, |db| {
            pp::free_properties(&db.session.doc, &self.lang)
        })
    }

    /// Carries out the actions chosen for `free` (PART-020): migrations, then deletions, one
    /// step. Returns the parts whose value did not fit a migration's field type.
    pub fn migrate_free_properties(
        &mut self,
        free: &[FreeProperty],
        actions: &BTreeMap<usize, (Action, UserProperty)>,
    ) -> Result<Vec<ObjectId>, String> {
        let lang = self.lang.clone();
        let db = self.parts_database()?;
        let root = db.root;
        let mut scratch = db.session.doc.clone();
        let mut changes = Vec::new();
        let mut failed = Vec::new();
        for (n, (action, target)) in actions {
            let Some(f) = free.get(*n) else { continue };
            if *action != Action::Migrate {
                continue;
            }
            let (c, bad) = pp::migrate(&scratch, root, f, target, &lang)?;
            // Later migrations to the same new name find it made.
            for ch in &c {
                if let seized_core::command::Change::Insert(o) = ch {
                    scratch.insert(o.clone());
                }
            }
            changes.extend(c);
            failed.extend(bad);
        }
        for (n, (action, _)) in actions {
            if *action == Action::Delete
                && let Some(f) = free.get(*n)
            {
                changes.extend(pp::delete_free(f));
            }
        }
        if !changes.is_empty() {
            db.session
                .commit("Migrate free properties", changes)
                .map_err(|e| e.to_string())?;
        }
        Ok(failed)
    }
}

/// The variant's User-defined properties tab (PART-020): the scheme to assign, New for a
/// single property, the part's properties and values, and the values without a definition.
pub fn tab(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    ed: &mut crate::parts_editor::PartsEditor,
    part: ObjectId,
) {
    let read_only = ed.read_only || state.parts.as_ref().is_none_or(|p| p.session.read_only);
    let all = state.part_properties();
    let mut result: Option<Result<usize, String>> = None;
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Scheme"));
        egui::ComboBox::from_id_salt("part_prop_scheme")
            .selected_text(&ed.property_scheme)
            .show_ui(ui, |ui| {
                for n in state.part_property_schemes.names() {
                    ui.selectable_value(&mut ed.property_scheme, n.to_string(), n);
                }
            })
            .response
            .labelled_by(l.id);
        if ui
            .button("…")
            .on_hover_text(i.tr("Configure schemes"))
            .clicked()
        {
            ed.property_schemes = Some(SchemesDialog {
                scheme: ed.property_scheme.clone(),
                ..Default::default()
            });
        }
        if ui
            .add_enabled(
                !read_only && !ed.property_scheme.is_empty(),
                egui::Button::new(i.tr("Assign scheme")),
            )
            .clicked()
        {
            result = Some(
                state
                    .part_property_scheme(&ed.property_scheme)
                    .and_then(|props| state.assign_part_properties(&[part], &props)),
            );
        }
    });
    let (has, lacks): (Vec<&UserProperty>, Vec<&UserProperty>) = {
        let doc = state.parts.as_ref().map(|d| &d.session.doc);
        all.iter().partition(|p| {
            doc.and_then(|d| d.get(part))
                .is_some_and(|o| o.props.get(&p.name, 0).is_some())
        })
    };
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Property"));
        let lang = state.lang.clone();
        egui::ComboBox::from_id_salt("part_prop_add")
            .selected_text(&ed.add_property)
            .show_ui(ui, |ui| {
                for p in &lacks {
                    ui.selectable_value(
                        &mut ed.add_property,
                        p.name.clone(),
                        p.label(&lang, &lang),
                    );
                }
            })
            .response
            .labelled_by(l.id);
        if ui
            .add_enabled(
                !read_only && lacks.iter().any(|p| p.name == ed.add_property),
                egui::Button::new(i.tr("New")),
            )
            .clicked()
            && let Some(p) = lacks.iter().find(|p| p.name == ed.add_property)
        {
            let props = [(p.name.clone(), pp::empty_value(p.field))];
            result = Some(state.assign_part_properties(&[part], &props));
            ed.add_property.clear();
        }
    });
    if let Some(Err(e)) = result {
        ed.message = Some(e);
    }
    // The grid of the part's properties and values.
    let names: Vec<String> = has.iter().map(|p| p.name.clone()).collect();
    let rows: Vec<_> = crate::property_panel::rows_for(
        state,
        GridDoc::Parts,
        seized_core::parts::CLASS,
        &[part],
        crate::property_panel::Mode::All,
    )
    .into_iter()
    .filter(|(d, _)| names.contains(&d.key))
    .collect();
    if rows.is_empty() {
        ui.weak(i.tr("The part has no user-defined properties."));
    } else {
        let fmt = state.display_format();
        let edit = crate::property_panel::property_grid(
            state,
            GridDoc::Parts,
            ui,
            "part_user_props",
            seized_core::parts::CLASS,
            &[part],
            &rows,
            "",
        );
        if let Some(e) = edit {
            crate::property_panel::apply_edit(state, GridDoc::Parts, e, &fmt);
        }
    }
    // Values without a definition (older data): Configure properties, prefilled.
    let undefined = state
        .parts
        .as_ref()
        .and_then(|db| {
            db.session
                .doc
                .get(part)
                .map(|o| pp::undefined(&db.session.registry, o))
        })
        .unwrap_or_default();
    for key in undefined {
        ui.horizontal(|ui| {
            ui.weak(format!("{key}: {}", i.tr("no definition")));
            if ui
                .add_enabled(!read_only, egui::Button::new(i.tr("Configure properties")))
                .clicked()
                && state.open_user_properties(GridDoc::Parts).is_ok()
                && let Some(d) = state.user_props.as_mut()
            {
                d.draft = Some(UserProperty::for_parts(&key));
                d.is_new = true;
            }
        });
    }
}

/// The property schemes dialog (PART-020); false once closed.
pub fn schemes_dialog(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut SchemesDialog,
) -> bool {
    let lang = state.lang.clone();
    let all = state.part_properties();
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Scheme"));
        egui::ComboBox::from_id_salt("part_prop_schemes")
            .selected_text(&d.scheme)
            .show_ui(ui, |ui| {
                for n in state.part_property_schemes.names() {
                    ui.selectable_value(&mut d.scheme, n.to_string(), n);
                }
            })
            .response
            .labelled_by(l.id);
        if ui
            .add_enabled(!d.scheme.is_empty(), egui::Button::new(i.tr("Delete")))
            .clicked()
        {
            d.error = state.delete_part_property_scheme(&d.scheme).err();
            d.scheme.clear();
        }
    });
    ui.horizontal(|ui| {
        ui.text_edit_singleline(&mut d.new_name);
        if ui.button(i.tr("New")).clicked() {
            let name = d.new_name.trim().to_string();
            d.error = state
                .save_part_property_scheme(&name, BTreeMap::new())
                .err();
            if d.error.is_none() {
                d.scheme = name;
                d.new_name.clear();
            }
        }
    });
    ui.horizontal(|ui| {
        let some = state.part_property_schemes.names().next().is_some();
        let mut done = None;
        if ui
            .add_enabled(some, egui::Button::new(i.tr("Export all…")))
            .clicked()
        {
            done = Some((state.export_part_property_schemes(), "scheme(s) exported"));
        }
        if ui.button(i.tr("Import…")).clicked() {
            done = Some((
                state.import_part_property_schemes(d.replace),
                "scheme(s) imported",
            ));
        }
        ui.checkbox(&mut d.replace, i.tr("Replace schemes of the same name"));
        if let Some((result, text)) = done {
            d.error = None;
            d.message = None;
            match result {
                Ok(Some(n)) => d.message = Some(format!("{n} {}", i.tr(text))),
                Ok(None) => {}
                Err(e) => d.error = Some(e),
            }
        }
    });
    let Some(scheme) = state.part_property_schemes.get(&d.scheme).cloned() else {
        return close_row(ui, i, d);
    };
    let mut values = scheme.values.clone();
    let mut changed = false;
    let mut auto = pp::is_automatic(&scheme);
    if ui
        .checkbox(&mut auto, i.tr("Assign automatically for new parts"))
        .changed()
    {
        if auto {
            values.insert(pp::AUTO_KEY.into(), Value::Bool(true));
        } else {
            values.remove(pp::AUTO_KEY);
        }
        changed = true;
    }
    let fmt = state.display_format();
    egui::Grid::new("part_prop_scheme_rows")
        .striped(true)
        .num_columns(3)
        .show(ui, |ui| {
            ui.strong(i.tr("Identifying name"));
            ui.strong(i.tr("Displayed name"));
            ui.strong(i.tr("Value"));
            ui.end_row();
            for (name, value) in pp::entries(&scheme) {
                let p = all.iter().find(|p| p.name == name);
                ui.label(&name);
                ui.label(p.map_or_else(String::new, |p| p.label(&lang, &lang)));
                let editing = d.editing.as_ref().is_some_and(|(n, _)| *n == name);
                if editing {
                    let (_, text) = d.editing.as_mut().expect("editing");
                    let r = ui.text_edit_singleline(text);
                    if r.lost_focus() {
                        let (_, text) = d.editing.take().expect("editing");
                        match p.map(UserProperty::definition) {
                            Some(def) => match seized_core::props::parse_value(
                                &def,
                                &text,
                                Some(&value),
                                &lang,
                            ) {
                                Ok(v) => {
                                    let v = v.unwrap_or_else(|| {
                                        pp::empty_value(p.map_or(FieldType::Text, |p| p.field))
                                    });
                                    values.insert(name.clone(), v);
                                    changed = true;
                                }
                                Err(e) => d.error = Some(e),
                            },
                            None => d.error = Some(format!("{name} is not defined")),
                        }
                    }
                } else if ui.button(value.display(&fmt)).clicked() {
                    d.editing = Some((
                        name.clone(),
                        crate::property_panel::edit_text(Some(&value), &fmt),
                    ));
                }
                if ui.small_button(i.tr("Remove")).clicked() {
                    values.remove(&name);
                    changed = true;
                }
                ui.end_row();
            }
        });
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("part_prop_scheme_add")
            .selected_text(&d.add)
            .show_ui(ui, |ui| {
                for p in all.iter().filter(|p| !values.contains_key(&p.name)) {
                    ui.selectable_value(&mut d.add, p.name.clone(), p.label(&lang, &lang));
                }
            });
        if ui
            .add_enabled(!d.add.is_empty(), egui::Button::new(i.tr("Add")))
            .clicked()
            && let Some(p) = all.iter().find(|p| p.name == d.add)
        {
            values.insert(p.name.clone(), pp::empty_value(p.field));
            d.add.clear();
            changed = true;
        }
    });
    if changed {
        d.error = state.save_part_property_scheme(&d.scheme, values).err();
    }
    // PART-020 Globally assign properties: irreversible for the parts (EDT-054), so said.
    if ui
        .button(i.tr("Globally assign to all parts"))
        .on_hover_text(i.tr("Values parts have stay; assigned properties stay assigned"))
        .clicked()
    {
        match state.assign_part_scheme_globally(&d.scheme) {
            Ok(n) => d.message = Some(format!("{n} {}", i.tr("value(s) assigned"))),
            Err(e) => d.error = Some(e),
        }
    }
    close_row(ui, i, d)
}

fn close_row(ui: &mut egui::Ui, i: &I18n, d: &SchemesDialog) -> bool {
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    if let Some(m) = &d.message {
        ui.label(m);
    }
    !ui.button(i.tr("Close")).clicked()
}

/// Migrate free properties (PART-020): the free properties with their action, the target of
/// the selected one, and the parts holding it; false once closed.
pub fn migrate_dialog(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut MigrateDialog,
) -> bool {
    let lang = state.lang.clone();
    let free = state.free_properties();
    if free.is_empty() {
        ui.weak(i.tr("The parts hold no free properties."));
    }
    egui::Grid::new("free_props")
        .striped(true)
        .num_columns(5)
        .show(ui, |ui| {
            for h in ["Displayed name", "Position", "Values", "Unit", "Action"] {
                ui.strong(i.tr(h));
            }
            ui.end_row();
            for (n, f) in free.iter().enumerate() {
                if ui
                    .selectable_label(d.selected == Some(n), &f.name)
                    .clicked()
                {
                    d.selected = Some(n);
                }
                let positions: Vec<String> = f.positions().iter().map(u16::to_string).collect();
                ui.label(positions.join(", "));
                ui.label(f.values(&lang).join(", "));
                ui.label(&f.unit);
                let entry = d
                    .actions
                    .entry(n)
                    .or_insert_with(|| (Action::None, UserProperty::for_parts("")));
                egui::ComboBox::from_id_salt(("free_action", n))
                    .selected_text(i.tr(action_label(entry.0)))
                    .show_ui(ui, |ui| {
                        for a in [Action::None, Action::Delete, Action::Migrate] {
                            ui.selectable_value(&mut entry.0, a, i.tr(action_label(a)));
                        }
                    });
                ui.end_row();
            }
        });
    if let Some(n) = d.selected
        && let Some(f) = free.get(n)
        && let Some((action, target)) = d.actions.get_mut(&n)
    {
        ui.separator();
        // Beyond Action, the fields are for Migrate only.
        let existing = state.part_properties();
        ui.add_enabled_ui(*action == Action::Migrate, |ui| {
            egui::Grid::new("free_target")
                .num_columns(2)
                .show(ui, |ui| {
                    let l = ui.label(i.tr("Identifying name"));
                    ui.text_edit_singleline(&mut target.name).labelled_by(l.id);
                    ui.end_row();
                    let l = ui.label(i.tr("Existing property"));
                    egui::ComboBox::from_id_salt("free_existing")
                        .selected_text(&target.name)
                        .show_ui(ui, |ui| {
                            for p in &existing {
                                if ui
                                    .selectable_label(target.name == p.name, p.label(&lang, &lang))
                                    .clicked()
                                {
                                    *target = p.clone();
                                }
                            }
                        })
                        .response
                        .labelled_by(l.id);
                    ui.end_row();
                    // Field type, unit group and display type: for a new name only.
                    let new = !existing.iter().any(|p| p.name == target.name);
                    let l = ui.label(i.tr("Field type"));
                    ui.add_enabled_ui(new, |ui| {
                        egui::ComboBox::from_id_salt("free_field")
                            .selected_text(i.tr(target.field.label()))
                            .show_ui(ui, |ui| {
                                for t in FieldType::ALL {
                                    ui.selectable_value(&mut target.field, t, i.tr(t.label()));
                                }
                            })
                            .response
                            .labelled_by(l.id);
                    });
                    ui.end_row();
                });
        });
        ui.label(i.tr("Used at"));
        let doc = state.parts.as_ref().map(|db| &db.session.doc);
        egui::Grid::new("free_users").striped(true).show(ui, |ui| {
            for h in ["Part number", "Variant", "Position", "Values", "Unit"] {
                ui.strong(i.tr(h));
            }
            ui.end_row();
            for (id, slot, value) in &f.users {
                let Some(o) = doc.and_then(|d| d.get(*id)) else {
                    continue;
                };
                let p = seized_core::parts::Part(o);
                ui.label(p.number());
                ui.label(p.variant());
                ui.label(slot.to_string());
                ui.label(value.get(&lang, &lang).unwrap_or(""));
                ui.label(&f.unit);
                ui.end_row();
            }
        });
    }
    ui.horizontal(|ui| {
        if ui.button(i.tr("Apply")).clicked() {
            match state.migrate_free_properties(&free, &d.actions) {
                Ok(failed) if failed.is_empty() => {
                    d.message = Some(i.tr("Free properties migrated").to_string());
                    d.actions.clear();
                    d.selected = None;
                    d.error = None;
                }
                Ok(failed) => {
                    d.error = Some(format!(
                        "{} {}",
                        failed.len(),
                        i.tr("value(s) did not fit the field type and were not migrated")
                    ));
                    d.actions.clear();
                }
                Err(e) => d.error = Some(e),
            }
        }
    });
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    if let Some(m) = &d.message {
        ui.label(m);
    }
    !ui.button(i.tr("Close")).clicked()
}

fn action_label(a: Action) -> &'static str {
    match a {
        Action::None => "None",
        Action::Delete => "Delete",
        Action::Migrate => "Migrate",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::part_properties::{FREE_NAME_KEY, FREE_UNIT_KEY, FREE_VALUE_KEY};
    use seized_core::value::MlText;

    #[test]
    fn schemes_travel_in_a_file() {
        // NEWS-004: all schemes to one file and back; one of the same name is replaced only
        // when asked.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.picker = Box::new(crate::picker::NoPicker {
            file: Some(tmp.path().join("schemes.toml")),
            ..Default::default()
        });
        let blue = BTreeMap::from([("Acme.Color".to_string(), Value::Text("blue".into()))]);
        s.save_part_property_scheme("A", blue.clone()).unwrap();
        s.save_part_property_scheme("B", BTreeMap::new()).unwrap();
        assert_eq!(s.export_part_property_schemes(), Ok(Some(2)));
        s.delete_part_property_scheme("B").unwrap();
        s.save_part_property_scheme("A", BTreeMap::new()).unwrap();
        assert!(s.import_part_property_schemes(false).is_err());
        assert!(
            s.part_property_schemes.get("B").is_none(),
            "nothing half read"
        );
        assert_eq!(s.import_part_property_schemes(true), Ok(Some(2)));
        assert_eq!(s.part_property_schemes.get("A").unwrap().values, blue);
        assert!(s.part_property_schemes.get("B").is_some());
    }

    #[test]
    fn schemes_are_assigned_to_new_parts_and_globally() {
        // PART-020: a scheme assigned automatically gives new parts its properties;
        // Globally assign reaches every part, values staying.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        s.open_user_properties(GridDoc::Parts).unwrap();
        let p = UserProperty::for_parts("Acme.Color");
        s.save_user_property(GridDoc::Parts, &p, true).unwrap();
        let values = BTreeMap::from([
            ("Acme.Color".to_string(), Value::Text("blue".into())),
            (pp::AUTO_KEY.to_string(), Value::Bool(true)),
        ]);
        s.save_part_property_scheme("Std", values).unwrap();
        s.open_parts_editor().unwrap();
        let mut ed = s.parts_editor.take().unwrap();
        ed.sel = Some(crate::parts_editor::Sel::Main(0));
        s.parts_new(&mut ed).unwrap();
        let Some(crate::parts_editor::Sel::Record(id)) = ed.sel.clone() else {
            panic!()
        };
        let color = |s: &AppState, id: ObjectId| {
            s.parts
                .as_ref()
                .unwrap()
                .session
                .doc
                .get(id)
                .unwrap()
                .text("Acme.Color")
                .to_string()
        };
        assert_eq!(color(&s, id), "blue", "assigned automatically");
        s.set_part_property(&[id], "Acme.Color", 0, Some(Value::Text("red".into())))
            .unwrap();
        assert_eq!(s.assign_part_scheme_globally("Std").unwrap(), 0);
        assert_eq!(color(&s, id), "red", "kept");
        // A free property migrated through the app, one step.
        let ml = |t: &str| Some(Value::MlText(MlText::single(s.lang.clone(), t)));
        let (name, value) = (ml("Weight"), ml("3"));
        s.set_part_property(&[id], FREE_NAME_KEY, 1, name).unwrap();
        s.set_part_property(&[id], FREE_VALUE_KEY, 1, value)
            .unwrap();
        s.set_part_property(&[id], FREE_UNIT_KEY, 1, Some(Value::Text("kg".into())))
            .unwrap();
        let free = s.free_properties();
        assert_eq!(free.len(), 1);
        let target = UserProperty {
            field: FieldType::Integer,
            ..UserProperty::for_parts("Acme.Weight")
        };
        let actions = BTreeMap::from([(0, (Action::Migrate, target))]);
        assert!(
            s.migrate_free_properties(&free, &actions)
                .unwrap()
                .is_empty()
        );
        let o = s
            .parts
            .as_ref()
            .unwrap()
            .session
            .doc
            .get(id)
            .unwrap()
            .clone();
        assert_eq!(o.get("Acme.Weight"), Some(&Value::Int(3)));
        let actions = BTreeMap::from([(0, (Action::Delete, UserProperty::for_parts("")))]);
        s.migrate_free_properties(&free, &actions).unwrap();
        assert!(s.free_properties().is_empty());
    }
}
