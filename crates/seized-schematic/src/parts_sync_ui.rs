//! Synchronize parts (T5.11; spec FUN-045, MD-008, PART-001): the project's stored parts
//! beside the parts database's, each with its status and last change; arrows move the
//! marked ones either way; Extras: Update current project, Complete current system.

use seized_core::object::ObjectId;
use seized_core::parts_sync::{self as ps, Status};

use crate::i18n::I18n;
use crate::state::AppState;

/// The Synchronize parts dialog (FUN-045).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SyncDialog {
    pub find: String,
    /// Only the parts that differ.
    pub differences: bool,
    /// Marked rows, by number and variant.
    pub marked: Vec<(String, String)>,
    pub error: Option<String>,
    pub message: Option<String>,
}

impl AppState {
    /// The comparison of the project's parts with the database's (FUN-045).
    pub fn parts_sync_rows(&mut self) -> Result<Vec<ps::Row>, String> {
        self.parts_database()?;
        let central = &self
            .parts
            .as_ref()
            .ok_or("No parts database open")?
            .session
            .doc;
        let project = &self.session().ok_or("no project is open")?.doc;
        Ok(ps::rows(project, central))
    }

    /// Database → project for `wanted` (FUN-045); one step. A newer project copy replaced
    /// by an older database part is the caller's warning to give.
    pub fn parts_to_project(&mut self, wanted: &[(String, String)]) -> Result<usize, String> {
        self.parts_database()?;
        let central = &self
            .parts
            .as_ref()
            .ok_or("No parts database open")?
            .session
            .doc;
        let project = &self.session().ok_or("no project is open")?.doc;
        let mut changes = ps::to_project(project, central, wanted)?;
        if changes.is_empty() {
            return Ok(0);
        }
        // FUN-034: the devices whose first part was updated take its data again.
        for f in project.of_class(seized_core::function::CLASS) {
            let Some(first) = seized_core::part_reference::rows(project, f.id)
                .into_iter()
                .next()
            else {
                continue;
            };
            if !wanted
                .iter()
                .any(|(n, v)| *n == first.number && *v == first.variant)
            {
                continue;
            }
            if let Some(part) = seized_core::parts::find(central, &first.number, &first.variant) {
                let t = seized_core::part_reference::transfers(central, f, part);
                changes.extend(seized_core::part_reference::apply_transfers(
                    f.id,
                    &t,
                    |_| seized_core::part_reference::Resolution::Overwrite,
                ));
            }
        }
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit("Synchronize parts", changes)
            .map_err(|e| e.to_string())?;
        Ok(wanted.len())
    }

    /// Update current project (FUN-045, MD-008): every newer database part into the project.
    pub fn update_project_parts(&mut self) -> Result<usize, String> {
        let newer: Vec<(String, String)> = self
            .parts_sync_rows()?
            .into_iter()
            .filter(|r| r.status == Status::SystemNewer)
            .map(|r| (r.number, r.variant))
            .collect();
        self.parts_to_project(&newer)
    }

    /// Project → database for `wanted` (FUN-045: only parts the database lacks); one step in
    /// the database.
    pub fn parts_to_system(&mut self, wanted: &[(String, String)]) -> Result<usize, String> {
        let project = self.session().ok_or("no project is open")?.doc.clone();
        let db = self.parts_database()?;
        let changes = ps::to_system(&project, &db.session.doc, db.root, wanted);
        let n = changes
            .iter()
            .filter(|c| {
                matches!(c, seized_core::command::Change::Insert(o) if o.class == seized_core::parts::CLASS)
            })
            .count();
        if n > 0 {
            db.session
                .commit("Complete system", changes)
                .map_err(|e| e.to_string())?;
        }
        Ok(n)
    }

    /// Generate part (FUN-046): the device of `f` as a part in the database (templates for
    /// all its functions; an existing part's templates replaced), and the project's copy
    /// refreshed from it. Returns the part number.
    pub fn generate_part(&mut self, f: ObjectId) -> Result<String, String> {
        let c = self.completion();
        let main = self.device_main(f);
        let project = self.session().ok_or("no project is open")?.doc.clone();
        let row = seized_core::part_reference::rows(&project, main)
            .into_iter()
            .next()
            .ok_or("The main function needs exactly one part reference")?;
        let db = self.parts_database()?;
        let changes = seized_core::device_insert::part_from_device(
            &project,
            &db.session.doc,
            db.root,
            main,
            &c,
        )?;
        db.session
            .commit("Generate part", changes)
            .map_err(|e| e.to_string())?;
        self.parts_to_project(&[(row.number.clone(), row.variant.clone())])?;
        Ok(row.number)
    }

    /// Complete current system (FUN-045, MD-008): every project-only part into the database.
    pub fn complete_system(&mut self) -> Result<usize, String> {
        let only: Vec<(String, String)> = self
            .parts_sync_rows()?
            .into_iter()
            .filter(|r| r.status == Status::OnlyProject)
            .map(|r| (r.number, r.variant))
            .collect();
        self.parts_to_system(&only)
    }

    /// Complete parts in project (AUTO-002): the parts the project's functions refer to
    /// but has no data for, stored from the parts database where it has them. Returns how
    /// many were stored.
    pub fn complete_project_parts(&mut self) -> Result<usize, String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let used: Vec<(String, String)> = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let mut used: Vec<(String, String)> = doc
                .of_class(seized_core::function::CLASS)
                .flat_map(|f| seized_core::part_reference::rows(doc, f.id))
                .filter(|r| !r.number.is_empty())
                .map(|r| (r.number, r.variant))
                .collect();
            used.sort();
            used.dedup();
            used
        };
        let changes = self.store_missing_parts(&used)?;
        let n = changes
            .iter()
            .filter(|c| {
                matches!(c, seized_core::command::Change::Insert(o) if o.class == seized_core::parts::CLASS)
            })
            .count();
        if !changes.is_empty() {
            let p = self.project.as_mut().ok_or("no project is open")?;
            p.session
                .commit("Complete parts in project", changes)
                .map_err(|e| e.to_string())?;
        }
        Ok(n)
    }
}

fn when(t: Option<i64>, fmt: &seized_core::value::DisplayFormat) -> String {
    match t {
        Some(0) | None => String::new(),
        Some(t) => seized_core::value::Value::DateTime(t).display(fmt),
    }
}

/// The dialog; true when it closes.
pub fn dialog_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut SyncDialog) -> bool {
    let fmt = state.display_format();
    let rows = match state.parts_sync_rows() {
        Ok(r) => r,
        Err(e) => {
            ui.colored_label(ui.visuals().error_fg_color, e);
            return ui.button(i.tr("Close")).clicked();
        }
    };
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut d.find).labelled_by(l.id);
        ui.checkbox(&mut d.differences, i.tr("Show differences"));
    });
    let needle = d.find.trim().to_lowercase();
    let shown: Vec<&ps::Row> = rows
        .iter()
        .filter(|r| needle.is_empty() || r.number.to_lowercase().contains(&needle))
        .filter(|r| !d.differences || r.status != Status::Identical)
        .collect();
    egui::ScrollArea::vertical()
        .id_salt("parts_sync")
        .max_height(360.0)
        .show(ui, |ui| {
            egui::Grid::new("parts_sync_grid")
                .striped(true)
                .show(ui, |ui| {
                    for h in [
                        "Status",
                        "Part number",
                        "Variant",
                        "Project: last change",
                        "System: last change",
                    ] {
                        ui.strong(i.tr(h));
                    }
                    ui.end_row();
                    for r in shown {
                        let key = (r.number.clone(), r.variant.clone());
                        let marked = d.marked.contains(&key);
                        if ui
                            .selectable_label(marked, i.tr(r.status.label()))
                            .clicked()
                        {
                            if marked {
                                d.marked.retain(|k| *k != key);
                            } else {
                                d.marked.push(key);
                            }
                        }
                        ui.label(&r.number);
                        ui.label(&r.variant);
                        ui.label(when(r.project, &fmt));
                        ui.label(when(r.system, &fmt));
                        ui.end_row();
                    }
                });
        });
    let status = |k: &(String, String)| {
        rows.iter()
            .find(|r| r.number == k.0 && r.variant == k.1)
            .map(|r| r.status)
    };
    // MD-008: a newer project part is never sent to the database; one marked alone keeps
    // the arrow off.
    let to_system_ok = !d.marked.is_empty()
        && !(d.marked.len() == 1 && status(&d.marked[0]) == Some(Status::ProjectNewer));
    let to_project_ok = d
        .marked
        .iter()
        .any(|k| status(k).is_some_and(|s| s != Status::OnlyProject));
    let newer_project = d
        .marked
        .iter()
        .any(|k| status(k) == Some(Status::ProjectNewer));
    let mut open_delete = false;
    ui.horizontal(|ui| {
        let label = if newer_project {
            i.tr("Into the project (replaces newer project parts)")
        } else {
            i.tr("Into the project")
        };
        if ui
            .add_enabled(to_project_ok, egui::Button::new(format!("◀ {label}")))
            .clicked()
        {
            match state.parts_to_project(&d.marked) {
                Ok(n) => d.message = Some(format!("{n} {}", i.tr("part(s) stored in the project"))),
                Err(e) => d.error = Some(e),
            }
            d.marked.clear();
        }
        if ui
            .add_enabled(
                to_system_ok,
                egui::Button::new(format!("{} ▶", i.tr("Into the system"))),
            )
            .clicked()
        {
            match state.parts_to_system(&d.marked) {
                Ok(n) => d.message = Some(format!("{n} {}", i.tr("part(s) added to the system"))),
                Err(e) => d.error = Some(e),
            }
            d.marked.clear();
        }
        ui.separator();
        if ui.button(i.tr("Update current project")).clicked() {
            match state.update_project_parts() {
                Ok(0) => d.message = Some(i.tr("The project's parts are up to date").to_string()),
                Ok(n) => d.message = Some(format!("{n} {}", i.tr("part(s) updated"))),
                Err(e) => d.error = Some(e),
            }
        }
        if ui.button(i.tr("Delete stored properties…")).clicked() {
            open_delete = true;
        }
        if ui.button(i.tr("Complete current system")).clicked() {
            match state.complete_system() {
                Ok(n) => d.message = Some(format!("{n} {}", i.tr("part(s) added to the system"))),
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
    if open_delete {
        // FUN-047: the project's stored parts, so from here; this dialog gives way to it.
        state.dialog = Some(crate::state::Dialog::DeleteStoredProperties(
            crate::stored_properties_ui::DeleteDialog::of(state),
        ));
        return true;
    }
    ui.button(i.tr("Close")).clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::value::Value;

    #[test]
    fn parts_go_both_ways_through_the_app() {
        // FUN-045 acceptance: a project-only part sent to the system appears there; MD-008:
        // Update current project takes newer database parts.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let db = s.parts.as_mut().unwrap();
        let (a, c) = seized_core::parts::new_part(&db.session.doc, db.root, "A", "").unwrap();
        db.session.commit("a", vec![c]).unwrap();
        assert_eq!(
            s.parts_to_project(&[("A".into(), String::new())]).unwrap(),
            1
        );
        let rows = s.parts_sync_rows().unwrap();
        assert_eq!(rows[0].status, Status::Identical);
        // A newer database part: the stamp moves on with the next change.
        let db = s.parts.as_mut().unwrap();
        let stamp = |db: &seized_store::parts_store::PartsDb| {
            db.session
                .doc
                .get(a)
                .unwrap()
                .get(seized_core::parts::MODIFIED_KEY)
                .cloned()
        };
        let before = stamp(db);
        assert!(before.is_some(), "the database stamps its parts");
        // The database's part changes later (read-only to users: moved as the system).
        db.session
            .commit_system(
                "newer",
                vec![seized_core::command::Change::set(
                    a,
                    seized_core::parts::MODIFIED_KEY,
                    seized_core::value::Value::DateTime(i64::MAX / 2),
                )],
            )
            .unwrap();
        assert_eq!(s.parts_sync_rows().unwrap()[0].status, Status::SystemNewer);
        assert_eq!(s.update_project_parts().unwrap(), 1);
        assert_eq!(s.parts_sync_rows().unwrap()[0].status, Status::Identical);
        // A project-only part goes to the system.
        let doc = &s.session().unwrap().doc;
        let store = seized_core::part_reference::store(doc).unwrap().id;
        let mut only = seized_core::object::Object::new(seized_core::parts::CLASS);
        only.parent = Some(store);
        only.props.insert_raw(
            seized_core::parts::NUMBER_KEY,
            0,
            seized_core::value::Value::Text("P".into()),
        );
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit_system("only", vec![seized_core::command::Change::Insert(only)])
            .unwrap();
        assert_eq!(s.complete_system().unwrap(), 1);
        let db = s.parts.as_ref().unwrap();
        assert!(seized_core::parts::find(&db.session.doc, "P", "").is_some());
        // P carried no stamp, so the database stamped it on arrival; A kept the stamp
        // synchronization copied and agrees.
        let rows = s.parts_sync_rows().unwrap();
        let status = |n: &str| rows.iter().find(|r| r.number == n).unwrap().status;
        assert_eq!(status("A"), Status::Identical);
        assert_eq!(status("P"), Status::SystemNewer);
    }

    #[test]
    fn generate_part_files_the_device_as_templates() {
        // FUN-046 acceptance: a placed coil with part K gives K a template for the coil,
        // filed under function group NEW; the project's copy follows.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let db = s.parts.as_mut().unwrap();
        let (k, c) = seized_core::parts::new_part(&db.session.doc, db.root, "K", "").unwrap();
        db.session.commit("p", vec![c]).unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let at = seized_geom::Point::new(100.0, 200.0);
        let coil = s
            .place_symbol(
                page,
                at,
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        assert!(s.generate_part(coil).is_err(), "no part yet");
        // The placed coil is general; templates need an exact definition.
        let def = {
            let lib = seized_core::function_definitions::library();
            let doc = &s.session().unwrap().doc;
            let general = doc
                .get(coil)
                .unwrap()
                .text(seized_core::function::DEFINITION_KEY);
            let parent = general.rsplit_once('/').unwrap().0;
            lib.definitions
                .iter()
                .find(|d| d.key.starts_with(parent) && d.main && !d.general)
                .unwrap()
                .key
                .clone()
        };
        s.set_property(
            &[coil],
            seized_core::function::DEFINITION_KEY,
            0,
            Some(Value::Text(def.clone())),
        )
        .unwrap();
        s.start_tool(crate::tools::Tool::AssignPart {
            part: ("K".into(), String::new()),
        });
        s.pick_with(page, at, 2.0, false).unwrap();
        assert_eq!(s.generate_part(coil).unwrap(), "K");
        let db = s.parts.as_ref().unwrap();
        let templates = seized_core::function_template::templates(&db.session.doc, k);
        assert_eq!(templates.len(), 1);
        assert_eq!(
            templates[0].text(seized_core::function_template::DEFINITION_KEY),
            def
        );
        assert_eq!(s.parts_sync_rows().unwrap()[0].status, Status::Identical);
    }
}
