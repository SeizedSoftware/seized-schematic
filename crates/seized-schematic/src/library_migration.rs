//! Migrating a parts library collection into data management (T9.12, ADR-0150; spec CLD-067):
//! the four-step dialog: the collection, the target parts database (existing or new), the
//! master data scheme for the library's documents, and the overview before migrating.
//!
//! The newest content of every part migrates whatever its state: a draft beats the release it
//! was edited from (CLD-067), so only Designers, who see drafts, migrate.

use eframe::egui;
use seized_core::cloud::{
    CloudScheme, Collection, ElementKind, LibrarySearch, NewRevisionedFile, RevisionedFile,
};
use seized_core::cloud_access::Role;
use seized_store::parts_store::PartsDb;

use crate::cloud_ui::{Connection, load_connection};
use crate::state::AppState;

/// Where the parts go (step 2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Existing(String),
    New(String),
}

/// What a migration did (step 4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Migrated {
    pub database: RevisionedFile,
    pub parts: usize,
    pub documents: usize,
}

/// The migration dialog (CLD-067).
#[derive(Debug, Clone, PartialEq)]
pub struct MigrationDialog {
    pub collection: Collection,
    /// 1 to 4.
    pub step: u8,
    pub databases: Vec<RevisionedFile>,
    pub schemes: Vec<CloudScheme>,
    /// The existing database chosen, or none for a new one.
    pub existing: Option<String>,
    pub new_name: String,
    /// The master data scheme for documents; none leaves them in the library.
    pub scheme: Option<String>,
    pub message: Option<String>,
}

impl AppState {
    /// Migrates collection `collection` into `target` (CLD-067); with `scheme`, the library's
    /// documents go into that master data scheme under `documents/`.
    pub fn migrate_collection(
        &mut self,
        c: &Connection,
        collection: &str,
        target: &Target,
        scheme: Option<&str>,
    ) -> Result<Migrated, String> {
        let client = self.cloud_client(c)?;
        if client.me()?.account.role < Some(Role::Designer) {
            return Err("Only Designers migrate: they see the drafts that migrate".into());
        }
        let parts = client.search_library(&LibrarySearch {
            kind: Some(ElementKind::Part),
            collection: Some(collection.to_string()),
            ..Default::default()
        })?;
        let db = match target {
            Target::Existing(id) => client
                .parts_databases()?
                .into_iter()
                .find(|d| &d.id == id)
                .ok_or("The parts database is gone")?,
            Target::New(name) => client.create_parts_database(&NewRevisionedFile {
                name: name.trim().to_string(),
                description: String::new(),
            })?,
        };
        // The database is changed in a copy of its current revision and uploaded against it,
        // so a change made meanwhile is never overwritten unseen (ADR-0149).
        let work = crate::cloud_ui::WorkDir::new()?;
        let file = work.path().join("target.spdb");
        client.download_parts_database(&db.id, db.revision, &file)?;
        let written = {
            let mut p = PartsDb::open(&file, false).map_err(|e| e.to_string())?;
            crate::cloud_library::write_parts(&mut p, &parts)?
        };
        PartsDb::checkpoint(&file).map_err(|e| e.to_string())?;
        let database = client.upload_parts_database(&db.id, db.revision, &file)?;
        let mut documents = 0;
        if let Some(scheme) = scheme {
            let docs = client.search_library(&LibrarySearch {
                kind: Some(ElementKind::Document),
                ..Default::default()
            })?;
            for d in &docs {
                let local = work.path().join(format!("document-{documents}"));
                client.download_document(&d.id, &local)?;
                client.upload_scheme_file(
                    scheme,
                    &format!("documents/{}", d.key),
                    d.modified,
                    &local,
                )?;
                documents += 1;
            }
        }
        Ok(Migrated {
            database,
            parts: written,
            documents,
        })
    }

    /// Opens the migration dialog on `collection` (step 1: the collection is fixed).
    pub fn open_library_migration(&mut self, collection: Collection) -> Result<(), String> {
        let c = load_connection(&self.config.root)
            .ok_or("Connect to the data management server first")?;
        let client = self.cloud_client(&c)?;
        self.library_migration = Some(MigrationDialog {
            new_name: collection.name.clone(),
            collection,
            step: 1,
            databases: client.parts_databases()?,
            schemes: client.schemes()?,
            existing: None,
            scheme: None,
            message: None,
        });
        Ok(())
    }
}

/// The migration dialog.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.library_migration.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut migrate = false;
    egui::Window::new(i.tr("Migrate to data management"))
        .open(&mut open)
        .collapsible(false)
        .show(ctx, |ui| {
            ui.label(format!("{} {}/4", i.tr("Step"), d.step));
            ui.separator();
            match d.step {
                1 => {
                    ui.label(format!("{}: {}", i.tr("Collection"), d.collection.name));
                    ui.label(format!("{} {}", d.collection.parts.len(), i.tr("parts")));
                }
                2 => {
                    ui.radio_value(&mut d.existing, None, i.tr("New parts database"));
                    if d.existing.is_none() {
                        ui.text_edit_singleline(&mut d.new_name);
                    }
                    for db in &d.databases {
                        ui.radio_value(&mut d.existing, Some(db.id.clone()), &db.name);
                    }
                    ui.label(i.tr(
                        "The newest content of every part migrates, also a draft; parts of the same number are overwritten.",
                    ));
                }
                3 => {
                    ui.radio_value(&mut d.scheme, None, i.tr("Leave the documents in the library"));
                    for s in &d.schemes {
                        ui.radio_value(&mut d.scheme, Some(s.name.clone()), &s.name);
                    }
                    if d.schemes.is_empty() {
                        ui.label(i.tr("Upload a scheme from the directory settings"));
                    }
                }
                _ => {
                    let target = match &d.existing {
                        Some(id) => d
                            .databases
                            .iter()
                            .find(|x| &x.id == id)
                            .map_or_else(String::new, |x| x.name.clone()),
                        None => format!("{} ({})", d.new_name.trim(), i.tr("new")),
                    };
                    ui.label(format!("{}: {}", i.tr("Collection"), d.collection.name));
                    ui.label(format!("{}: {target}", i.tr("Parts database")));
                    ui.label(format!(
                        "{}: {}",
                        i.tr("Master data scheme"),
                        d.scheme.clone().unwrap_or_else(|| i.tr("none").to_string())
                    ));
                    if ui.button(i.tr("Migrate")).clicked() {
                        migrate = true;
                    }
                }
            }
            if let Some(m) = &d.message {
                ui.label(m);
            }
            ui.horizontal(|ui| {
                if d.step > 1 && ui.button(i.tr("Back")).clicked() {
                    d.step -= 1;
                }
                let ready = d.step != 2 || d.existing.is_some() || !d.new_name.trim().is_empty();
                if d.step < 4 && ui.add_enabled(ready, egui::Button::new(i.tr("Next"))).clicked() {
                    d.step += 1;
                }
            });
        });
    if migrate {
        let target = match &d.existing {
            Some(id) => Target::Existing(id.clone()),
            None => Target::New(d.new_name.clone()),
        };
        let result = load_connection(&state.config.root)
            .ok_or_else(|| "Connect to the data management server first".to_string())
            .and_then(|c| {
                state.migrate_collection(&c, &d.collection.id, &target, d.scheme.as_deref())
            });
        d.message = Some(match result {
            Ok(m) => format!(
                "{} {} {}; {} {}",
                m.parts,
                i.tr("parts migrated into"),
                m.database.name,
                m.documents,
                i.tr("documents into the scheme")
            ),
            Err(e) => e,
        });
    }
    if open {
        state.library_migration = Some(d);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::cloud::{CollectionEdit, ElementContent, NewElement, Transport};

    #[test]
    fn the_newest_content_migrates_also_from_a_draft() {
        // CLD-067 AC: a part with Released 1.0 and Draft 1.1 migrates as 1.1.
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("server");
        let token = seized_server::init(&data, "Acme", "a@example.com", "Ada")
            .unwrap()
            .secret;
        let server: Arc<dyn Transport> = Arc::new(seized_server::InProcess::new(&data).unwrap());
        let lib = seized_cloud::Client::with(server.clone(), &token);
        let content = |t: &str| ElementContent {
            properties: [("part.type_number".to_string(), t.to_string())].into(),
            ..Default::default()
        };
        let p = lib
            .create_element(&NewElement {
                kind: ElementKind::Part,
                key: "SIE.1".into(),
                variant: String::new(),
                content: content("1.0"),
            })
            .unwrap();
        lib.release_element(&p.id, false).unwrap();
        lib.edit_element(&p.id, &content("1.1")).unwrap();
        let k = lib
            .create_collection(&CollectionEdit {
                name: "Contactors".into(),
                parts: vec!["SIE.1".into()],
                ..Default::default()
            })
            .unwrap();
        let sheet = tmp.path().join("sheet.pdf");
        std::fs::write(&sheet, b"%PDF").unwrap();
        let doc = lib.upload_document("motor.pdf", &sheet).unwrap();
        lib.release_element(&doc.id, false).unwrap();
        let conn = Connection {
            url: "https://cloud.example.com".into(),
            token,
        };
        let mut s = test_state(tmp.path());
        s.cloud_transport = Some(server.clone());
        // A scheme to receive the documents.
        lib.upload_scheme_file("Company (cloud)", "forms/x.fmt", 0, &sheet)
            .unwrap();
        let m = s
            .migrate_collection(
                &conn,
                &k.id,
                &Target::New("Migrated".into()),
                Some("Company (cloud)"),
            )
            .unwrap();
        assert_eq!((m.parts, m.documents), (1, 1));
        let file = tmp.path().join("check.spdb");
        lib.download_parts_database(&m.database.id, m.database.revision, &file)
            .unwrap();
        let db = PartsDb::open(&file, true).unwrap();
        let part = seized_core::parts::find(&db.session.doc, "SIE.1", "1").unwrap();
        assert_eq!(part.text("part.type_number"), "1.1");
        let scheme = lib.schemes().unwrap().remove(0);
        assert!(
            lib.scheme_files(&scheme.id)
                .unwrap()
                .iter()
                .any(|f| f.path == "documents/motor.pdf")
        );
        // Into an existing database: the same part is overwritten, not doubled.
        lib.edit_element(&p.id, &content("1.2")).unwrap();
        let again = s
            .migrate_collection(&conn, &k.id, &Target::Existing(m.database.id.clone()), None)
            .unwrap();
        lib.download_parts_database(&again.database.id, again.database.revision, &file)
            .unwrap();
        let db = PartsDb::open(&file, true).unwrap();
        assert_eq!(seized_core::parts::parts(&db.session.doc).count(), 1);
        assert_eq!(
            seized_core::parts::find(&db.session.doc, "SIE.1", "1")
                .unwrap()
                .text("part.type_number"),
            "1.2"
        );
    }
}
