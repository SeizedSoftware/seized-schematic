//! Uploading parts data (T14.31; spec PART-038, CLD-038, CLD-065): chosen parts, every part or
//! a whole parts database file into a cloud parts database, new or existing, or chosen parts
//! into the parts library, alone or in a collection. Parts with faults do not go up: they are
//! listed in the Messages of parts management, whose source is then the database they are in.

use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::cloud::{Collection, CollectionEdit, RevisionedFile};
use seized_core::cloud_access::Role;
use seized_core::object::ObjectId;
use seized_core::parts::{self, Part};
use seized_core::parts_exchange::{self as px, Assignment, Behaviour, LengthUnit};
use seized_core::value::Value;
use seized_store::parts_store::PartsDb;

use crate::cloud_parts::{Target, change_cloud_database, upload_cloud_database};
use crate::cloud_ui::{Connection, load_connection};
use crate::i18n::I18n;
use crate::parts_ui::{SOURCE_FILE, SOURCE_SETTING};
use crate::state::AppState;

/// What goes up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum What {
    /// These part variants of parts management's database; every part when there are none.
    Parts(Vec<ObjectId>),
    /// A parts database file as it is.
    File(PathBuf),
}

/// The library collection uploaded parts go into.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Into {
    #[default]
    NoCollection,
    New(String),
    Existing(String),
}

/// Where the dialog sends the parts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Goal {
    #[default]
    Database,
    Library,
}

/// The "Upload parts data" dialog.
#[derive(Debug, Clone)]
pub struct UploadDialog {
    what: What,
    file: String,
    goal: Goal,
    databases: Vec<RevisionedFile>,
    /// The existing database chosen, or none for a new one.
    existing: Option<String>,
    new_name: String,
    /// What the names of the databases shown contain.
    search: String,
    /// Whether the member may write into the library, and its collections.
    designer: bool,
    collections: Vec<Collection>,
    into: Into,
    release: bool,
    message: Option<String>,
}

impl AppState {
    /// Uploads `what` into cloud database `target` (PART-038). An uploaded file's database
    /// becomes the parts source. Returns the database.
    pub fn upload_parts_data(
        &mut self,
        c: &Connection,
        what: &What,
        target: &Target,
    ) -> Result<RevisionedFile, String> {
        let client = self.cloud_client(c)?;
        self.check_before_upload(what)?;
        match what {
            What::Parts(ids) => {
                let pkg = self.in_parts_management(|s| {
                    let doc = &s.parts_database()?.session.doc;
                    let ids = chosen(doc, ids);
                    if ids.is_empty() {
                        return Err("There are no parts to upload".to_string());
                    }
                    Ok(px::export(doc, &ids, true, LengthUnit::Mm))
                })?;
                let (db, ()) = change_cloud_database(&client, target, |db| {
                    let import = px::import(
                        &db.session.doc,
                        &db.session.registry,
                        db.root,
                        &pkg,
                        Behaviour::ReplaceAndAdd,
                        &Assignment::default(),
                    )?;
                    if let Some(w) = import.warnings.first() {
                        return Err(w.clone());
                    }
                    db.session
                        .commit("Upload parts data", import.changes)
                        .map_err(|e| e.to_string())
                })?;
                Ok(db)
            }
            What::File(file) => {
                PartsDb::checkpoint(file).map_err(|e| e.to_string())?;
                let db = upload_cloud_database(&client, target, file)?;
                self.use_cloud_parts(c, &db.id)?;
                Ok(db)
            }
        }
    }

    /// Uploads part variants `ids` of parts management's database, or all, into the library
    /// (CLD-065) as drafts, or released, and into a collection. Returns how many.
    pub fn upload_parts_into_library(
        &mut self,
        c: &Connection,
        ids: &[ObjectId],
        into: &Into,
        release: bool,
    ) -> Result<usize, String> {
        self.check_before_upload(&What::Parts(ids.to_vec()))?;
        let which = self.in_parts_management(|s| {
            let doc = &s.parts_database()?.session.doc;
            Ok::<_, String>(
                chosen(doc, ids)
                    .iter()
                    .filter_map(|id| doc.get(*id))
                    .map(|o| {
                        let p = Part(o);
                        (p.number().to_string(), p.variant().to_string())
                    })
                    .collect::<Vec<_>>(),
            )
        })?;
        let written =
            self.in_parts_management(|s| s.upload_parts_to_library(c, &which, release))?;
        let mut numbers: Vec<String> = which.into_iter().map(|(n, _)| n).collect();
        numbers.dedup();
        let client = self.cloud_client(c)?;
        match into {
            Into::NoCollection => {}
            Into::New(name) => {
                client.create_collection(&CollectionEdit {
                    name: name.trim().to_string(),
                    parts: numbers,
                    ..Default::default()
                })?;
            }
            Into::Existing(id) => {
                let k = client
                    .collections()?
                    .into_iter()
                    .find(|k| &k.id == id)
                    .ok_or("The collection is gone")?;
                let mut parts = k.parts;
                numbers.retain(|n| !parts.contains(n));
                parts.extend(numbers);
                client.edit_collection(
                    id,
                    &CollectionEdit {
                        name: k.name,
                        description: k.description,
                        shared: k.shared,
                        parts,
                    },
                )?;
            }
        }
        Ok(written.len())
    }

    /// Refuses `what` when a part in it has a fault (PART-038). The faults are stored as
    /// messages of the parts database they are in, which becomes parts management's source.
    fn check_before_upload(&mut self, what: &What) -> Result<(), String> {
        let refused = match what {
            What::Parts(ids) => self.in_parts_management(|s| {
                s.parts_database()?;
                let doc = &s.parts.as_ref().ok_or("no parts database")?.session.doc;
                let objects = (!ids.is_empty()).then(|| ids.clone());
                let (n, changes) = s.upload_faults(doc, objects)?;
                if n > 0 {
                    s.store_part_messages(changes)?;
                }
                Ok::<_, String>(n)
            })?,
            What::File(file) => {
                let n = {
                    let db = PartsDb::open(file, true).map_err(|e| e.to_string())?;
                    self.upload_faults(&db.session.doc, None)?.0
                };
                if n > 0 {
                    self.set_setting(SOURCE_SETTING, Value::Text(SOURCE_FILE.into()))?;
                    self.open_parts_database(file)?;
                    return self.check_before_upload(&What::Parts(Vec::new()));
                }
                n
            }
        };
        if refused == 0 {
            return Ok(());
        }
        Err(format!(
            "{refused} {}",
            self.i18n
                .tr("fault(s) found; nothing was uploaded. They are listed in the Messages of parts management.")
        ))
    }

    /// Opens the dialog on part variants `ids`, or on every part.
    pub fn open_parts_upload(&mut self, ids: Vec<ObjectId>) -> Result<(), String> {
        let c = load_connection(&self.config.root)
            .ok_or("Connect to the data management server first")?;
        let client = self.cloud_client(&c)?;
        let designer = client.me()?.account.role >= Some(Role::Designer);
        self.parts_upload = Some(UploadDialog {
            what: What::Parts(ids),
            file: String::new(),
            goal: Goal::Database,
            databases: client.parts_databases()?,
            existing: None,
            new_name: String::new(),
            search: String::new(),
            designer,
            collections: if designer {
                client.collections()?
            } else {
                Vec::new()
            },
            into: Into::NoCollection,
            release: false,
            message: None,
        });
        Ok(())
    }
}

/// The part variants among `ids`, or all of `doc`.
fn chosen(doc: &seized_core::object::Document, ids: &[ObjectId]) -> Vec<ObjectId> {
    if ids.is_empty() {
        parts::parts(doc).map(|o| o.id).collect()
    } else {
        ids.to_vec()
    }
}

impl UploadDialog {
    fn what(&self) -> What {
        match &self.what {
            What::File(_) => What::File(Path::new(self.file.trim()).to_path_buf()),
            w => w.clone(),
        }
    }

    fn ready(&self) -> bool {
        let source = !matches!(self.what, What::File(_)) || !self.file.trim().is_empty();
        source
            && match self.goal {
                Goal::Database => self.existing.is_some() || !self.new_name.trim().is_empty(),
                Goal::Library => {
                    !matches!(&self.into, Into::New(n) if n.trim().is_empty())
                        && !matches!(&self.into, Into::Existing(id) if id.is_empty())
                }
            }
    }

    fn source(&mut self, state: &AppState, ui: &mut egui::Ui, i: &I18n, ids: &[ObjectId]) {
        ui.strong(i.tr("Parts data"));
        if !ids.is_empty() {
            ui.radio_value(
                &mut self.what,
                What::Parts(ids.to_vec()),
                format!("{} ({})", i.tr("The selected parts"), ids.len()),
            );
        }
        ui.radio_value(
            &mut self.what,
            What::Parts(Vec::new()),
            i.tr("Every part of the parts database"),
        );
        let file = matches!(self.what, What::File(_));
        if ui
            .radio(file, i.tr("A parts database file, whole"))
            .on_hover_text(i.tr("The uploaded database becomes the parts source"))
            .clicked()
        {
            self.what = What::File(PathBuf::new());
            self.goal = Goal::Database;
        }
        if file {
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("File"));
                ui.add(egui::TextEdit::singleline(&mut self.file).desired_width(280.0))
                    .labelled_by(l.id);
                if ui.button(i.tr("Browse…")).clicked()
                    && let Some(p) = state
                        .picker
                        .open_file(&state.projects_dir, crate::picker::FileKind::PartsDatabase)
                {
                    self.file = p.display().to_string();
                }
            });
        }
    }

    fn database(&mut self, ui: &mut egui::Ui, i: &I18n) {
        ui.radio_value(&mut self.existing, None, i.tr("New parts database"));
        if self.existing.is_none() {
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Name"));
                ui.text_edit_singleline(&mut self.new_name)
                    .labelled_by(l.id);
            });
        }
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Search"));
            ui.text_edit_singleline(&mut self.search).labelled_by(l.id);
        });
        let search = self.search.trim().to_lowercase();
        egui::ScrollArea::vertical()
            .id_salt("cloud_databases")
            .max_height(160.0)
            .show(ui, |ui| {
                for db in &self.databases {
                    if db.name.to_lowercase().contains(&search) {
                        ui.radio_value(&mut self.existing, Some(db.id.clone()), &db.name);
                    }
                }
            });
        if self.existing.is_some() {
            ui.label(i.tr(match self.what {
                What::File(_) => "The file replaces the content of the database.",
                What::Parts(_) => "Parts of the same number and variant are replaced.",
            }));
        }
    }

    fn library(&mut self, ui: &mut egui::Ui, i: &I18n) {
        ui.radio_value(&mut self.into, Into::NoCollection, i.tr("As parts"));
        let mut new = matches!(self.into, Into::New(_));
        if ui.radio(new, i.tr("Into a new collection")).clicked() {
            self.into = Into::New(String::new());
            new = true;
        }
        if new && let Into::New(name) = &mut self.into {
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Name"));
                ui.text_edit_singleline(name).labelled_by(l.id);
            });
        }
        if !self.collections.is_empty() {
            let existing = matches!(self.into, Into::Existing(_));
            if ui
                .radio(existing, i.tr("Into an existing collection"))
                .clicked()
            {
                self.into = Into::Existing(String::new());
            }
            if let Into::Existing(id) = &mut self.into {
                let name = self.collections.iter().find(|k| &k.id == id);
                egui::ComboBox::from_id_salt("upload_collection")
                    .selected_text(name.map_or("", |k| k.name.as_str()))
                    .show_ui(ui, |ui| {
                        for k in &self.collections {
                            ui.selectable_value(id, k.id.clone(), &k.name);
                        }
                    });
            }
        }
        ui.checkbox(&mut self.release, i.tr("Release after the upload"));
        ui.label(i.tr("Accessories and documents of the parts go along."));
    }

    fn run(&self, state: &mut AppState) -> Result<String, String> {
        let c = load_connection(&state.config.root)
            .ok_or("Connect to the data management server first")?;
        let what = self.what();
        match (self.goal, &what) {
            (Goal::Library, What::Parts(ids)) => {
                let n = state.upload_parts_into_library(&c, ids, &self.into, self.release)?;
                Ok(format!(
                    "{n} {}",
                    state.i18n.tr("parts uploaded to the library")
                ))
            }
            _ => {
                let target = match &self.existing {
                    Some(id) => Target::Existing(id.clone()),
                    None => Target::New(self.new_name.clone()),
                };
                let db = state.upload_parts_data(&c, &what, &target)?;
                Ok(format!("{}: {}", state.i18n.tr("Uploaded into"), db.name))
            }
        }
    }
}

/// The dialog "Upload parts data".
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.parts_upload.take() else {
        return;
    };
    let i = state.i18n.clone();
    let ids = match &d.what {
        What::Parts(ids) => ids.clone(),
        What::File(_) => Vec::new(),
    };
    let mut open = true;
    let (mut upload, mut close) = (false, false);
    egui::Window::new(i.tr("Upload parts data"))
        .open(&mut open)
        .collapsible(false)
        .show(ctx, |ui| {
            d.source(state, ui, &i, &ids);
            ui.separator();
            ui.strong(i.tr("Target"));
            ui.horizontal(|ui| {
                ui.radio_value(&mut d.goal, Goal::Database, i.tr("Cloud parts database"));
                ui.add_enabled_ui(d.designer && !matches!(d.what, What::File(_)), |ui| {
                    ui.radio_value(&mut d.goal, Goal::Library, i.tr("Parts library"))
                        .on_disabled_hover_text(
                            i.tr("Designers upload chosen parts into the library"),
                        );
                });
            });
            match d.goal {
                Goal::Database => d.database(ui, &i),
                Goal::Library => d.library(ui, &i),
            }
            if let Some(m) = &d.message {
                ui.separator();
                ui.label(m);
            }
            ui.horizontal(|ui| {
                upload = ui
                    .add_enabled(d.ready(), egui::Button::new(i.tr("Upload")))
                    .clicked();
                close = ui.button(i.tr("Close")).clicked();
            });
        });
    if upload {
        match d.run(state) {
            Ok(told) => {
                state.status = told;
                close = true;
            }
            Err(e) => d.message = Some(e),
        }
    }
    if open && !close {
        state.parts_upload = Some(d);
    }
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError};
    r.register(
        ActionDef::new(
            "parts.cloud_upload",
            "Upload parts data…",
            "Upload parts or a parts database file into a cloud parts database or the parts library",
        )
        .ui_only(),
        |s: &mut AppState, _| s.open_parts_upload(Vec::new()).map_err(ActionError::Failed),
    );
    r.register(
        ActionDef::new(
            "parts.cloud_sync",
            "Synchronize cloud parts…",
            "Compare the local copy of the cloud parts database with the cloud and ask what to transfer",
        )
        .ui_only(),
        |s: &mut AppState, _| s.synchronize_cloud_parts().map_err(ActionError::Failed),
    );
    r.register(
        ActionDef::new(
            "data.cloud_delete_local",
            "Delete local cloud data…",
            "Delete the local copies of cloud parts databases and cloud master data",
        )
        .ui_only(),
        |s: &mut AppState, _| {
            s.cloud_delete_local = Some(s.unsent_cloud_parts().map_err(ActionError::Failed)?);
            Ok(())
        },
    );
}

/// The question before the local cloud data go (PART-038).
pub fn delete_question(state: &mut AppState, ctx: &egui::Context) {
    let Some(unsent) = state.cloud_delete_local.clone() else {
        return;
    };
    let i = state.i18n.clone();
    let mut answer = None;
    egui::Window::new(i.tr("Delete local cloud data"))
        .collapsible(false)
        .show(ctx, |ui| {
            ui.label(i.tr(
                "The local copies of cloud parts databases and cloud master data are deleted; the cloud keeps its own. Master data changed here and not synchronized are lost.",
            ));
            if !unsent.is_empty() {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    format!(
                        "{} {}",
                        i.tr("These parts databases have changes the cloud lacks:"),
                        unsent.join(", ")
                    ),
                );
            }
            ui.horizontal(|ui| {
                if ui.button(i.tr("Delete")).clicked() {
                    answer = Some(true);
                }
                if ui.button(i.tr("Cancel")).clicked() {
                    answer = Some(false);
                }
            });
        });
    if answer.is_some() {
        state.cloud_delete_local = None;
    }
    if answer == Some(true) {
        match state.delete_local_cloud_data() {
            Ok(()) => state.status = i.tr("The local cloud data are deleted").to_string(),
            Err(e) => state.report_error(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::cloud::{ElementState, Transport};
    use seized_core::command::Change;
    use seized_core::part_structure::{ACC_PART_KEY, ACC_VARIANT_KEY, ACCESSORIES};
    use seized_core::settings::index_key;

    fn erp(id: ObjectId, number: &str) -> Change {
        Change::SetProp {
            id,
            key: parts::ERP_KEY.into(),
            slot: 1,
            value: Some(Value::Text(number.into())),
        }
    }

    fn part(s: &mut AppState, number: &str, erp_number: &str) -> ObjectId {
        let db = s.parts_database().unwrap();
        let (id, insert) = parts::new_part(&db.session.doc, db.root, number, "1").unwrap();
        let mut changes = vec![insert];
        if !erp_number.is_empty() {
            changes.push(erp(id, erp_number));
        }
        db.session.commit("part", changes).unwrap();
        id
    }

    #[test]
    fn chosen_parts_go_up_faulty_ones_do_not_and_a_file_becomes_the_source() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("server");
        let token = seized_server::init(&data, "Acme", "a@example.com", "Ada")
            .unwrap()
            .secret;
        let server: Arc<dyn Transport> = Arc::new(seized_server::InProcess::new(&data).unwrap());
        let client = seized_cloud::Client::with(server.clone(), &token);
        let conn = Connection {
            url: "https://cloud.example.com".into(),
            token,
        };
        let mut s = test_state(tmp.path());
        s.cloud_transport = Some(server);
        let local = tmp.path().join("Local.spdb");
        s.create_parts_database(&local).unwrap();
        let a = part(&mut s, "A.1", "100");
        let b = part(&mut s, "B.1", "200");
        // PART-038: selected records into a new and an existing cloud database.
        let db = s
            .upload_parts_data(&conn, &What::Parts(vec![a]), &Target::New("Shared".into()))
            .unwrap();
        let there = |id: &str| {
            client
                .cloud_parts(id)
                .unwrap()
                .into_iter()
                .map(|p| p.number)
                .collect::<Vec<_>>()
        };
        assert_eq!(there(&db.id), ["A.1"]);
        s.upload_parts_data(
            &conn,
            &What::Parts(Vec::new()),
            &Target::Existing(db.id.clone()),
        )
        .unwrap();
        assert_eq!(there(&db.id), ["A.1", "B.1"]);
        // A duplicate ERP number aborts the upload and stands in the messages. Within one slot
        // the database refuses it; across the slots only the check finds it.
        let c = part(&mut s, "C.1", "");
        let mut twice = erp(c, "200");
        if let Change::SetProp { slot, .. } = &mut twice {
            *slot = 2;
        }
        let db = s.parts_database().unwrap();
        db.session.commit("erp", vec![twice]).unwrap();
        let refused = s
            .upload_parts_data(&conn, &What::Parts(vec![c]), &Target::New("Bad".into()))
            .unwrap_err();
        assert!(refused.contains("fault"), "{refused}");
        assert_eq!(client.parts_databases().unwrap().len(), 1);
        let doc = &s.parts_database().unwrap().session.doc;
        assert!(
            seized_core::check::messages(doc)
                .iter()
                .any(|m| m.number == 28003 && m.object == Some(c))
        );
        // The same from a file: the file is preset as the source.
        let other = tmp.path().join("Other.spdb");
        s.create_parts_database(&other).unwrap();
        s.upload_parts_data(
            &conn,
            &What::File(local.clone()),
            &Target::New("Bad".into()),
        )
        .unwrap_err();
        assert_eq!(
            s.settings.text(crate::parts_ui::DATABASE_SETTING),
            local.display().to_string()
        );
        let p = s.parts_database().unwrap();
        p.session.commit("erp", vec![erp(b, "300")]).unwrap();
        // A whole file: its cloud database becomes the source.
        let db = s
            .upload_parts_data(&conn, &What::File(local), &Target::New("Whole".into()))
            .unwrap();
        assert_eq!(s.cloud_parts_id(), Some(db.id.clone()));
        assert_eq!(there(&db.id).len(), 3);
        // PART-038: changes not sent are named, then the local data go.
        assert!(s.unsent_cloud_parts().unwrap().is_empty());
        part(&mut s, "D.1", "");
        assert_eq!(s.unsent_cloud_parts().unwrap(), ["Whole"]);
        s.synchronize_cloud_parts().unwrap_err(); // no kept connection
        s.delete_local_cloud_data().unwrap();
        assert!(s.cloud_parts_id().is_none());
        assert!(!s.cloud_parts_copy(&db.id).exists());
    }

    #[test]
    fn parts_go_into_the_library_with_what_belongs_to_them() {
        // CLD-065: released after the upload, in a collection, accessories and documents along.
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("server");
        let token = seized_server::init(&data, "Acme", "a@example.com", "Ada")
            .unwrap()
            .secret;
        let server: Arc<dyn Transport> = Arc::new(seized_server::InProcess::new(&data).unwrap());
        let client = seized_cloud::Client::with(server.clone(), &token);
        let conn = Connection {
            url: "https://cloud.example.com".into(),
            token,
        };
        let mut s = test_state(tmp.path());
        s.cloud_transport = Some(server);
        s.create_parts_database(&tmp.path().join("Local.spdb"))
            .unwrap();
        let sheet = tmp.path().join("motor.pdf");
        std::fs::write(&sheet, b"%PDF").unwrap();
        let main = part(&mut s, "M.1", "");
        let acc = part(&mut s, "ACC.1", "");
        let db = s.parts_database().unwrap();
        let (_, row) = ACCESSORIES.add(
            &db.session.doc,
            main,
            &[
                (ACC_PART_KEY, Value::Text("ACC.1".into())),
                (ACC_VARIANT_KEY, Value::Text("1".into())),
            ],
        );
        let key = seized_core::part_data::DOCUMENT_KEY;
        db.session
            .commit(
                "rows",
                vec![
                    row,
                    Change::set(
                        acc,
                        seized_core::part_structure::IS_ACCESSORY_KEY,
                        Value::Bool(true),
                    ),
                    Change::SetProp {
                        id: main,
                        key: key.into(),
                        slot: 1,
                        value: Some(Value::Text(sheet.display().to_string())),
                    },
                ],
            )
            .unwrap();
        let n = s
            .upload_parts_into_library(&conn, &[main], &Into::New("Motors".into()), true)
            .unwrap();
        assert_eq!(n, 2, "the part and its accessory");
        let all = client.search_library(&Default::default()).unwrap();
        assert_eq!(all.len(), 3);
        for e in &all {
            assert_eq!(e.state, ElementState::Released, "{}", e.key);
        }
        let m = all.iter().find(|e| e.key == "M.1").unwrap();
        assert_eq!(m.content.properties[&index_key(key, 1)], "motor.pdf");
        assert_eq!(client.collections().unwrap()[0].parts, ["M.1"]);
        let k = client.collections().unwrap().remove(0);
        s.upload_parts_into_library(&conn, &[acc], &Into::Existing(k.id), false)
            .unwrap();
        assert_eq!(client.collections().unwrap()[0].parts, ["ACC.1", "M.1"]);
    }
}
