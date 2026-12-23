//! Tags in the application (T3.16; spec DEV-007, DEV-008): the Assign tags dialog of the
//! insert center and the tag management. Tags are company settings; both dialogs change the
//! same list, so changes in one show in the other.

use crate::i18n::I18n;
use crate::state::AppState;
use eframe::egui;
use seized_core::tags::{self, Tags};

/// The Assign tags dialog of one symbol (DEV-007).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AssignDialog {
    /// The object's key and how it is named.
    pub key: String,
    pub label: String,
    pub assigned: Vec<String>,
    pub new_tag: String,
    pub error: Option<String>,
}

/// The user setting holding the keys of the favorite parts, one a line.
const FAVORITE_PARTS_SETTING: &str = "user.insert_center.favorite_parts";

/// The tag management dialog (DEV-008).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ManagementDialog {
    pub find: String,
    /// The tags selected in the list.
    pub selected: Vec<String>,
    /// The name field of New, Copy, Rename and Merge.
    pub name: String,
    /// The assignments selected on the right.
    pub chosen: Vec<String>,
    /// The symbol to add to the selected tags, as `library:number`.
    pub add: String,
    pub error: Option<String>,
}

impl AppState {
    /// The company's tags.
    pub fn tags(&self) -> Tags {
        Tags::from_toml(&self.settings.text(tags::SETTING))
    }

    pub fn store_tags(&mut self, t: &Tags) -> Result<(), String> {
        self.set_setting(tags::SETTING, seized_core::value::Value::Text(t.to_toml()))?;
        self.for_each_parts(Self::mark_parts);
        Ok(())
    }

    /// The favorite parts' keys (DEV-006, NEWS-005).
    pub fn favorite_parts(&self) -> std::collections::BTreeSet<String> {
        self.settings
            .text(FAVORITE_PARTS_SETTING)
            .lines()
            .map(str::to_string)
            .collect()
    }

    /// Makes the part of `key` a favorite, or no longer.
    pub fn toggle_favorite_part(&mut self, key: &str) -> Result<(), String> {
        let mut all = self.favorite_parts();
        if !all.remove(key) {
            all.insert(key.to_string());
        }
        let text = all.into_iter().collect::<Vec<_>>().join("\n");
        self.set_setting(
            FAVORITE_PARTS_SETTING,
            seized_core::value::Value::Text(text),
        )?;
        self.for_each_parts(Self::mark_parts);
        Ok(())
    }

    /// Shows the tags and favorites on the parts of the open database (NEWS-005).
    pub(crate) fn mark_parts(&mut self) {
        let (tags, favorites) = (self.tags(), self.favorite_parts());
        if let Some(db) = self.parts.as_mut() {
            seized_core::parts::mark(&mut db.session.doc, &tags, &favorites);
        }
    }

    /// The Assign tags dialog for symbol `number` of `library`.
    pub fn assign_tags_dialog(&self, library: &str, number: u32) -> AssignDialog {
        self.assign_tags_to(
            tags::symbol_key(library, number),
            format!("{library} {number}"),
        )
    }

    /// The Assign tags dialog for the object of `key`, shown as `label`.
    pub fn assign_tags_to(&self, key: String, label: String) -> AssignDialog {
        AssignDialog {
            assigned: self
                .tags()
                .of_object(&key)
                .into_iter()
                .map(str::to_string)
                .collect(),
            label,
            key,
            ..Default::default()
        }
    }

    /// Gives the dialog's object exactly the dialog's tags (DEV-007): new ones are made,
    /// removed ones detached, and a tag left without objects goes.
    pub fn apply_assigned_tags(&mut self, d: &AssignDialog) -> Result<(), String> {
        let mut t = self.tags();
        let before: Vec<String> = t
            .of_object(&d.key)
            .into_iter()
            .map(str::to_string)
            .collect();
        let (now, me) = (self.env.now(), self.editor());
        for name in before.iter().filter(|n| !d.assigned.contains(n)) {
            t.unassign(name, &d.key, true);
        }
        for name in d.assigned.iter().filter(|n| !before.contains(n)) {
            t.assign(name, &d.key, now, &me)?;
        }
        self.store_tags(&t)
    }

    /// Changes the tags through `f` and stores them (DEV-008).
    fn change_tags(
        &mut self,
        f: impl FnOnce(&mut Tags, i64, &str) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut t = self.tags();
        let (now, me) = (self.env.now(), self.editor());
        f(&mut t, now, &me)?;
        self.store_tags(&t)
    }

    /// Writes the tags as XML to `file` (DEV-008).
    pub fn export_tags(&mut self, file: &std::path::Path) -> Result<(), String> {
        std::fs::write(file, seized_store::tag_xml::to_xml(&self.tags()))
            .map_err(|e| format!("{}: {e}", file.display()))
    }

    /// Reads tags from XML `file`, overwriting tags of the same name (DEV-008).
    pub fn import_tags(&mut self, file: &std::path::Path) -> Result<(), String> {
        let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let other = seized_store::tag_xml::from_xml(&text)
            .map_err(|e| format!("{}: {e}", file.display()))?;
        self.change_tags(|t, _, _| {
            t.import(other);
            Ok(())
        })
    }
}

/// The Assign tags dialog; true when it closes.
pub fn assign_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut AssignDialog) -> bool {
    ui.strong(&d.label);
    let mut remove = None;
    for (k, name) in d.assigned.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.label(name);
            if ui.small_button(i.tr("Delete")).clicked() {
                remove = Some(k);
            }
        });
    }
    if let Some(k) = remove {
        d.assigned.remove(k);
    }
    // New tag: existing tags not yet assigned are offered, filtered by what is typed.
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("New tag"));
        let r = ui.text_edit_singleline(&mut d.new_tag).labelled_by(l.id);
        let add = ui
            .add_enabled(!d.new_tag.trim().is_empty(), egui::Button::new(i.tr("Add")))
            .clicked()
            || (r.lost_focus() && ui.input(|inp| inp.key_pressed(egui::Key::Enter)));
        if add && !d.new_tag.trim().is_empty() {
            let name = d.new_tag.trim().to_string();
            if !d.assigned.contains(&name) {
                d.assigned.push(name);
            }
            d.new_tag.clear();
        }
    });
    let typed = d.new_tag.trim().to_lowercase();
    let offered: Vec<String> = state
        .tags()
        .all()
        .iter()
        .map(|t| t.name.clone())
        .filter(|n| !d.assigned.contains(n) && n.to_lowercase().starts_with(&typed))
        .collect();
    if !offered.is_empty() {
        ui.horizontal_wrapped(|ui| {
            for name in offered {
                if ui.small_button(&name).clicked() {
                    d.assigned.push(name);
                    d.new_tag.clear();
                }
            }
        });
    }
    if ui.button(i.tr("Tag management…")).clicked() {
        // The tag management takes the dialog's place.
        state.dialog = Some(crate::state::Dialog::TagManagement(Box::new(
            ManagementDialog {
                selected: d.assigned.last().cloned().into_iter().collect(),
                ..Default::default()
            },
        )));
    }
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.apply_assigned_tags(d) {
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

/// A change of the tags, given the time and the user (DEV-008's toolbar commands).
type TagChange = Box<dyn FnOnce(&mut Tags, i64, &str) -> Result<(), String>>;

/// The tag management dialog; true when it closes.
pub fn management_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut ManagementDialog,
) -> bool {
    let all = state.tags();
    let fmt = state.display_format();
    let mut action: Option<TagChange> = None;
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut d.find).labelled_by(l.id);
        if ui.small_button("×").clicked() {
            d.find.clear();
        }
    });
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Name"));
        ui.text_edit_singleline(&mut d.name).labelled_by(l.id);
        let name = d.name.trim().to_string();
        let one = (d.selected.len() == 1).then(|| d.selected[0].clone());
        if ui
            .add_enabled(!name.is_empty(), egui::Button::new(i.tr("New")))
            .clicked()
        {
            let n = name.clone();
            action = Some(Box::new(move |t, now, me| t.create(&n, now, me)));
        }
        if ui
            .add_enabled(
                !name.is_empty() && one.is_some(),
                egui::Button::new(i.tr("Copy")),
            )
            .clicked()
            && let Some(from) = one.clone()
        {
            let n = name.clone();
            action = Some(Box::new(move |t, now, me| t.copy(&from, &n, now, me)));
        }
        if ui
            .add_enabled(
                !name.is_empty() && one.is_some(),
                egui::Button::new(i.tr("Rename")),
            )
            .clicked()
            && let Some(from) = one
        {
            let n = name.clone();
            action = Some(Box::new(move |t, _, _| t.rename(&from, &n)));
        }
        if ui
            .add_enabled(d.selected.len() >= 2, egui::Button::new(i.tr("Merge")))
            .on_hover_text(i.tr("Merge the selected tags into the name, or the first of them"))
            .clicked()
        {
            let names = d.selected.clone();
            let into = if name.is_empty() {
                names[0].clone()
            } else {
                name.clone()
            };
            action = Some(Box::new(move |t, now, me| t.merge(&names, &into, now, me)));
        }
        if ui
            .add_enabled(!d.selected.is_empty(), egui::Button::new(i.tr("Delete")))
            .clicked()
        {
            let names = d.selected.clone();
            action = Some(Box::new(move |t, _, _| {
                t.delete(&names);
                Ok(())
            }));
        }
    });
    ui.horizontal(|ui| {
        if ui.button(i.tr("Import…")).clicked()
            && let Some(f) = state
                .picker
                .open_file(&state.projects_dir, crate::picker::FileKind::Xml)
            && let Err(e) = state.import_tags(&f)
        {
            d.error = Some(e);
        }
        if ui.button(i.tr("Export…")).clicked()
            && let Some(f) = state.picker.save_file(
                &state.projects_dir,
                "tags.xml",
                crate::picker::FileKind::Xml,
            )
            && let Err(e) = state.export_tags(&f)
        {
            d.error = Some(e);
        }
    });
    ui.separator();
    ui.columns(2, |cols| {
        // Left: the tags with their count, creation date and creator.
        egui::ScrollArea::vertical()
            .id_salt("tag_list")
            .max_height(300.0)
            .show(&mut cols[0], |ui| {
                egui::Grid::new("tags")
                    .striped(true)
                    .num_columns(4)
                    .show(ui, |ui| {
                        for h in ["Tag", "Objects", "Created", "Creator"] {
                            ui.strong(i.tr(h));
                        }
                        ui.end_row();
                        for t in all.find(&d.find) {
                            let on = d.selected.contains(&t.name);
                            if ui.selectable_label(on, &t.name).clicked() {
                                // Ctrl adds to the selection (Merge, Delete).
                                if ui.input(|inp| inp.modifiers.command) {
                                    if on {
                                        d.selected.retain(|n| *n != t.name);
                                    } else {
                                        d.selected.push(t.name.clone());
                                    }
                                } else {
                                    d.selected = vec![t.name.clone()];
                                    d.name = t.name.clone();
                                }
                                d.chosen.clear();
                            }
                            ui.label(t.count().to_string());
                            ui.label(seized_core::value::Value::DateTime(t.created).display(&fmt));
                            ui.label(&t.creator);
                            ui.end_row();
                        }
                    });
            });
        // Right: the symbols of the selected tags.
        let ui = &mut cols[1];
        let mut objects: Vec<String> = all
            .all()
            .iter()
            .filter(|t| d.selected.contains(&t.name))
            .flat_map(|t| t.symbols.iter().cloned())
            .collect();
        objects.sort();
        objects.dedup();
        ui.strong(format!("{} ({})", i.tr("Symbols"), objects.len()));
        egui::ScrollArea::vertical()
            .id_salt("tag_objects")
            .max_height(240.0)
            .show(ui, |ui| {
                for key in &objects {
                    let on = d.chosen.contains(key);
                    if ui.selectable_label(on, key).clicked() {
                        if on {
                            d.chosen.retain(|k| k != key);
                        } else {
                            d.chosen.push(key.clone());
                        }
                    }
                }
            });
        ui.horizontal(|ui| {
            let symbols: Vec<String> = state
                .session()
                .map(|s| {
                    seized_core::project_symbols::libraries(&s.doc)
                        .into_iter()
                        .flat_map(|l| {
                            seized_core::project_symbols::symbols(&s.doc, l.id)
                                .unwrap_or_default()
                                .into_iter()
                                .map(move |x| tags::symbol_key(&l.name, x.number))
                        })
                        .collect()
                })
                .unwrap_or_default();
            egui::ComboBox::from_id_salt("tag_add_symbol")
                .selected_text(if d.add.is_empty() {
                    i.tr("Symbol…")
                } else {
                    d.add.as_str()
                })
                .height(240.0)
                .show_ui(ui, |ui| {
                    for k in symbols {
                        ui.selectable_value(&mut d.add, k.clone(), k);
                    }
                });
            if ui
                .add_enabled(
                    !d.add.is_empty() && !d.selected.is_empty(),
                    egui::Button::new(i.tr("Add")),
                )
                .clicked()
            {
                let (names, key) = (d.selected.clone(), d.add.clone());
                action = Some(Box::new(move |t, now, me| {
                    names.iter().try_for_each(|n| t.assign(n, &key, now, me))
                }));
            }
            if ui
                .add_enabled(!d.chosen.is_empty(), egui::Button::new(i.tr("Remove")))
                .clicked()
            {
                let (names, keys) = (d.selected.clone(), std::mem::take(&mut d.chosen));
                action = Some(Box::new(move |t, _, _| {
                    for n in &names {
                        for k in &keys {
                            t.unassign(n, k, false);
                        }
                    }
                    Ok(())
                }));
            }
        });
    });
    if let Some(f) = action {
        match state.change_tags(f) {
            Ok(()) => {
                d.error = None;
                // Names that went are no longer selected.
                let now = state.tags();
                d.selected.retain(|n| now.get(n).is_some());
                if d.selected.is_empty() && now.get(d.name.trim()).is_some() {
                    d.selected = vec![d.name.trim().to_string()];
                }
            }
            Err(e) => d.error = Some(e),
        }
    }
    crate::backstage::show_error(ui, &d.error);
    ui.button(i.tr("Close")).clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn tags_are_assigned_in_the_dialog_and_managed() {
        // DEV-007: the dialog's tags become the symbol's; a tag left without objects goes.
        // DEV-008: export and import through XML.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let mut d = s.assign_tags_dialog("IEC_Symbol", 19);
        assert!(d.assigned.is_empty());
        d.assigned = vec!["Motor".into(), "Drive".into()];
        s.apply_assigned_tags(&d).unwrap();
        assert_eq!(s.tags().of_object("IEC_Symbol:19"), ["Drive", "Motor"]);
        let mut d = s.assign_tags_dialog("IEC_Symbol", 19);
        d.assigned.retain(|n| n != "Drive");
        s.apply_assigned_tags(&d).unwrap();
        assert!(s.tags().get("Drive").is_none(), "no objects left: gone");
        let file = tmp.path().join("tags.xml");
        s.export_tags(&file).unwrap();
        s.store_tags(&Tags::default()).unwrap();
        assert!(s.tags().all().is_empty());
        s.import_tags(&file).unwrap();
        assert_eq!(s.tags().get("Motor").unwrap().count(), 1);
    }
}
