//! A cloud parts database as the desktop's parts source (T9.10, ADR-0149; spec CLD-038,
//! PART-038, PART-002): a local copy in the configuration directory, synchronized from the
//! client. The copy's path stands in the parts database setting, so the parts editor, the
//! selection and the editing marker work on it as on any database file.

use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::cloud::{NewRevisionedFile, RevisionedFile};
use seized_core::value::Value;
use seized_store::parts_store::{EXTENSION, PartsDb};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::cloud_ui::{Connection, load_connection};
use crate::parts_ui::{DATABASE_SETTING, SOURCE_FILE, SOURCE_SETTING};
use crate::state::AppState;

/// The parts source that is a cloud database.
pub const SOURCE_CLOUD: &str = "cloud";
/// The cloud parts database chosen, by id.
pub const CLOUD_DATABASE_SETTING: &str = "user.parts.cloud_database";

/// What the local copy was last synchronized at.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Synced {
    pub name: String,
    pub revision: i64,
    pub sha256: String,
}

/// How the local copy and the cloud stand (CLD-038).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct State {
    pub name: String,
    /// The cloud has a newer revision than the copy was synchronized at.
    pub cloud_newer: bool,
    /// The copy changed since it was synchronized.
    pub local_changed: bool,
}

impl State {
    /// Whether to ask (CLD-038: prompts when newer cloud data or local changes exist).
    pub fn needs_sync(&self) -> bool {
        self.cloud_newer || self.local_changed
    }
}

fn hash(path: &Path) -> Result<String, String> {
    let mut f = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = std::io::Read::read(&mut f, &mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// The cloud parts database something goes into.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// By id.
    Existing(String),
    /// Created under a name.
    New(String),
}

/// Uploads `file` as the content of `target`.
pub(crate) fn upload_cloud_database(
    client: &seized_cloud::Client,
    target: &Target,
    file: &Path,
) -> Result<RevisionedFile, String> {
    let db = match target {
        Target::Existing(id) => existing(client, id)?,
        Target::New(name) => client.create_parts_database(&NewRevisionedFile {
            name: name.trim().to_string(),
            description: String::new(),
        })?,
    };
    client.upload_parts_database(&db.id, db.revision, file)
}

fn existing(client: &seized_cloud::Client, id: &str) -> Result<RevisionedFile, String> {
    client
        .parts_databases()?
        .into_iter()
        .find(|d| d.id == id)
        .ok_or_else(|| "The parts database is gone".to_string())
}

/// Changes `target` in a copy of its current revision and uploads that against the revision,
/// so a change made meanwhile is never overwritten unseen (ADR-0149). A new database is made
/// on the server only once the change has worked.
pub(crate) fn change_cloud_database<T>(
    client: &seized_cloud::Client,
    target: &Target,
    change: impl FnOnce(&mut PartsDb) -> Result<T, String>,
) -> Result<(RevisionedFile, T), String> {
    let work = crate::cloud_ui::WorkDir::new()?;
    let file = work.path().join(format!("target.{EXTENSION}"));
    let (mut db, base) = match target {
        Target::Existing(id) => {
            let at = existing(client, id)?;
            client.download_parts_database(&at.id, at.revision, &file)?;
            (PartsDb::open(&file, false), Some(at))
        }
        Target::New(name) => (PartsDb::create(&file, name.trim()), None),
    };
    let changed = change(db.as_mut().map_err(|e| e.to_string())?)?;
    drop(db);
    PartsDb::checkpoint(&file).map_err(|e| e.to_string())?;
    let uploaded = match base {
        Some(at) => client.upload_parts_database(&at.id, at.revision, &file)?,
        None => upload_cloud_database(client, target, &file)?,
    };
    Ok((uploaded, changed))
}

impl AppState {
    /// The folder of local copies of cloud parts databases.
    fn cloud_parts_dir(&self) -> PathBuf {
        self.config.root.join("cloud").join("parts")
    }

    /// The local copy of cloud database `id`.
    pub fn cloud_parts_copy(&self, id: &str) -> PathBuf {
        self.cloud_parts_dir().join(format!("{id}.{EXTENSION}"))
    }

    fn synced_file(&self, id: &str) -> PathBuf {
        self.cloud_parts_dir().join(format!("{id}.json"))
    }

    fn synced(&self, id: &str) -> Option<Synced> {
        let text = std::fs::read_to_string(self.synced_file(id)).ok()?;
        serde_json::from_str(&text).ok()
    }

    fn record_synced(&self, id: &str, s: &Synced) -> Result<(), String> {
        let text = serde_json::to_string_pretty(s).map_err(|e| e.to_string())?;
        std::fs::write(self.synced_file(id), text).map_err(|e| e.to_string())
    }

    /// The cloud database chosen as the parts source, if one is.
    pub fn cloud_parts_id(&self) -> Option<String> {
        (self.settings.text(SOURCE_SETTING) == SOURCE_CLOUD)
            .then(|| self.settings.text(CLOUD_DATABASE_SETTING).to_string())
            .filter(|id| !id.is_empty())
    }

    /// Closes the parts database and its editor before its file is replaced.
    fn close_parts(&mut self) {
        self.parts_editor = None;
        self.close_managed_parts();
    }

    /// Downloads cloud database `id`'s current revision over the local copy.
    fn download_cloud_parts(&mut self, c: &Connection, id: &str) -> Result<(), String> {
        let client = self.cloud_client(c)?;
        let db = client
            .parts_databases()?
            .into_iter()
            .find(|d| d.id == id)
            .ok_or("The cloud parts database is gone")?;
        std::fs::create_dir_all(self.cloud_parts_dir()).map_err(|e| e.to_string())?;
        let copy = self.cloud_parts_copy(id);
        // Into a file beside it first: a failed download leaves the copy as it was.
        let fresh = copy.with_extension("download");
        client.download_parts_database(id, db.revision, &fresh)?;
        self.close_parts();
        for suffix in ["-wal", "-shm"] {
            let mut side = copy.as_os_str().to_owned();
            side.push(suffix);
            let _ = std::fs::remove_file(PathBuf::from(side));
        }
        std::fs::rename(&fresh, &copy).map_err(|e| e.to_string())?;
        self.record_synced(
            id,
            &Synced {
                name: db.name,
                revision: db.revision,
                sha256: hash(&copy)?,
            },
        )
    }

    /// Makes cloud database `id` the parts source (CLD-038, PART-002): its local copy is built
    /// by downloading it.
    pub fn use_cloud_parts(&mut self, c: &Connection, id: &str) -> Result<(), String> {
        self.download_cloud_parts(c, id)?;
        let copy = self.cloud_parts_copy(id);
        self.set_setting(SOURCE_SETTING, Value::Text(SOURCE_CLOUD.into()))?;
        self.set_setting(CLOUD_DATABASE_SETTING, Value::Text(id.into()))?;
        self.set_setting(DATABASE_SETTING, Value::Text(copy.display().to_string()))?;
        self.close_parts();
        Ok(())
    }

    /// How the local copy and the cloud stand (CLD-038).
    pub fn cloud_parts_state(&mut self, c: &Connection) -> Result<State, String> {
        let id = self
            .cloud_parts_id()
            .ok_or("No cloud parts database is chosen")?;
        let synced = self.synced(&id).unwrap_or_default();
        let db = self
            .cloud_client(c)?
            .parts_databases()?
            .into_iter()
            .find(|d| d.id == id)
            .ok_or("The cloud parts database is gone")?;
        let copy = self.cloud_parts_copy(&id);
        let local_changed = if copy.exists() {
            PartsDb::checkpoint(&copy).map_err(|e| e.to_string())?;
            hash(&copy)? != synced.sha256
        } else {
            false
        };
        Ok(State {
            name: db.name,
            cloud_newer: db.revision > synced.revision || !copy.exists(),
            local_changed,
        })
    }

    /// Synchronizes by taking the cloud's revision (CLD-038): local changes are lost.
    pub fn cloud_parts_take_cloud(&mut self, c: &Connection) -> Result<(), String> {
        let id = self
            .cloud_parts_id()
            .ok_or("No cloud parts database is chosen")?;
        self.download_cloud_parts(c, &id)
    }

    /// Synchronizes by uploading the local copy (CLD-038), based on the revision it was
    /// synchronized at. When the cloud has moved on, only `overwrite` replaces it.
    pub fn cloud_parts_send_local(
        &mut self,
        c: &Connection,
        overwrite: bool,
    ) -> Result<(), String> {
        let id = self
            .cloud_parts_id()
            .ok_or("No cloud parts database is chosen")?;
        let client = self.cloud_client(c)?;
        let synced = self.synced(&id).unwrap_or_default();
        let base = if overwrite {
            client
                .parts_databases()?
                .into_iter()
                .find(|d| d.id == id)
                .map(|d| d.revision)
                .ok_or("The cloud parts database is gone")?
        } else {
            synced.revision
        };
        let copy = self.cloud_parts_copy(&id);
        PartsDb::checkpoint(&copy).map_err(|e| e.to_string())?;
        let db = client.upload_parts_database(&id, base, &copy)?;
        self.record_synced(
            &id,
            &Synced {
                name: db.name,
                revision: db.revision,
                sha256: hash(&copy)?,
            },
        )
    }

    /// The names of the local copies with changes the cloud lacks.
    pub fn unsent_cloud_parts(&self) -> Result<Vec<String>, String> {
        let Ok(files) = std::fs::read_dir(self.cloud_parts_dir()) else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        for f in files.flatten() {
            let copy = f.path();
            let id = copy.file_stem().and_then(|s| s.to_str());
            let (Some(id), true) = (id, copy.extension().is_some_and(|e| e == EXTENSION)) else {
                continue;
            };
            let synced = self.synced(id).unwrap_or_default();
            PartsDb::checkpoint(&copy).map_err(|e| e.to_string())?;
            if hash(&copy)? != synced.sha256 {
                out.push(synced.name);
            }
        }
        out.sort();
        Ok(out)
    }

    /// Deletes the local copies; the parts source returns to a database file, chosen anew.
    pub(crate) fn delete_local_cloud_parts(&mut self) -> Result<(), String> {
        let used = self.cloud_parts_id().is_some();
        if used {
            self.close_parts();
        }
        let dir = self.cloud_parts_dir();
        if dir.exists() {
            std::fs::remove_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        if used {
            self.set_setting(SOURCE_SETTING, Value::Text(SOURCE_FILE.into()))?;
            self.set_setting(CLOUD_DATABASE_SETTING, Value::Text(String::new()))?;
            self.set_setting(DATABASE_SETTING, Value::Text(String::new()))?;
        }
        Ok(())
    }

    /// Synchronizes outside the parts editor (PART-038): the prompt opens when either side has
    /// something new; otherwise the status says that both are alike.
    pub fn synchronize_cloud_parts(&mut self) -> Result<(), String> {
        let c = load_connection(&self.config.root)
            .ok_or("Connect to the data management server first")?;
        let s = self.cloud_parts_state(&c)?;
        if s.needs_sync() {
            self.cloud_parts_prompt = Some(s);
        } else {
            self.status = format!(
                "{}: {}",
                s.name,
                self.i18n.tr("The local copy and the cloud are the same")
            );
        }
        Ok(())
    }

    /// The check at start and around parts management (CLD-038): with a cloud source and a
    /// kept connection, the prompt opens when there is something to synchronize. Without a
    /// cloud source nothing reaches the network.
    pub fn check_cloud_parts(&mut self) {
        if self.cloud_parts_id().is_none() {
            return;
        }
        let Some(c) = load_connection(&self.config.root) else {
            return;
        };
        match self.cloud_parts_state(&c) {
            Ok(s) if s.needs_sync() => self.cloud_parts_prompt = Some(s),
            Ok(_) => {}
            Err(e) => self.status = format!("{}: {e}", self.i18n.tr("Cloud parts database")),
        }
    }
}

/// The synchronization prompt (CLD-038).
pub fn prompt(state: &mut AppState, ctx: &egui::Context) {
    let Some(p) = state.cloud_parts_prompt.clone() else {
        return;
    };
    let i = state.i18n.clone();
    let mut answer: Option<Option<bool>> = None;
    egui::Window::new(i.tr("Cloud parts database"))
        .collapsible(false)
        .show(ctx, |ui| {
            ui.label(&p.name);
            if p.cloud_newer {
                ui.label(i.tr("The cloud holds newer parts data."));
            }
            if p.local_changed {
                ui.label(i.tr("The local copy has changes."));
            }
            if p.cloud_newer && p.local_changed {
                ui.colored_label(
                    egui::Color32::from_rgb(200, 120, 0),
                    i.tr("Both changed: one side's changes are lost."),
                );
            }
            ui.horizontal(|ui| {
                if p.cloud_newer && ui.button(i.tr("Download")).clicked() {
                    answer = Some(Some(false));
                }
                if p.local_changed && ui.button(i.tr("Upload")).clicked() {
                    answer = Some(Some(true));
                }
                if ui.button(i.tr("Later")).clicked() {
                    answer = Some(None);
                }
            });
        });
    let Some(a) = answer else {
        return;
    };
    state.cloud_parts_prompt = None;
    let Some(c) = load_connection(&state.config.root) else {
        return;
    };
    let done = match a {
        Some(true) => state.cloud_parts_send_local(&c, p.cloud_newer),
        Some(false) => state.cloud_parts_take_cloud(&c),
        None => Ok(()),
    };
    if let Err(e) = done {
        state.report_error(e);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::cloud::{NewRevisionedFile, PartEdit, Transport};

    #[test]
    fn a_part_edited_in_the_cloud_prompts_at_start_and_local_edits_go_up() {
        // CLD-038 AC: editing a part in the cloud and starting the client prompts to
        // synchronize; PART-038 AC: editing the local copy and closing the editor prompts.
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("server");
        let token = seized_server::init(&data, "Acme", "a@example.com", "Ada")
            .unwrap()
            .secret;
        let server: Arc<dyn Transport> = Arc::new(seized_server::InProcess::new(&data).unwrap());
        let conn = Connection {
            url: "https://cloud.example.com".into(),
            token: token.clone(),
        };
        let mut s = test_state(tmp.path());
        s.cloud_transport = Some(server.clone());
        crate::cloud_ui::save_connection(&s.config.root, &conn).unwrap();
        let cloud = seized_cloud::Client::with(server.clone(), &token);
        let db = cloud
            .create_parts_database(&NewRevisionedFile {
                name: "Company".into(),
                description: String::new(),
            })
            .unwrap();
        // CLD-038: a database created online is not selected locally.
        assert_ne!(s.settings.text(SOURCE_SETTING), SOURCE_CLOUD);
        s.use_cloud_parts(&conn, &db.id).unwrap();
        assert_eq!(s.parts_database().unwrap().name(), "Company");
        s.check_cloud_parts();
        assert!(s.cloud_parts_prompt.is_none(), "in step");
        // Edited in the cloud: the next start asks.
        cloud
            .create_cloud_part(
                &db.id,
                &PartEdit {
                    number: "SIE.1".into(),
                    variant: "1".into(),
                    ..Default::default()
                },
            )
            .unwrap();
        s.check_cloud_parts();
        let p = s.cloud_parts_prompt.take().unwrap();
        assert!(p.cloud_newer && !p.local_changed);
        s.cloud_parts_take_cloud(&conn).unwrap();
        let parts = s.parts_database().unwrap();
        assert!(seized_core::parts::find(&parts.session.doc, "SIE.1", "1").is_some());
        // Edited locally with the database open: the check sees it and the upload sends it.
        let (_, insert) =
            seized_core::parts::new_part(&parts.session.doc, parts.root, "SIE.2", "1").unwrap();
        parts.session.commit("part", vec![insert]).unwrap();
        s.check_cloud_parts();
        let p = s.cloud_parts_prompt.take().unwrap();
        assert!(p.local_changed && !p.cloud_newer);
        s.cloud_parts_send_local(&conn, false).unwrap();
        let rows = cloud.cloud_parts(&db.id).unwrap();
        assert_eq!(rows.len(), 2);
        s.check_cloud_parts();
        assert!(s.cloud_parts_prompt.is_none());
        // Both changed: the plain upload is refused; overwriting takes the local side.
        cloud
            .create_cloud_part(
                &db.id,
                &PartEdit {
                    number: "SIE.3".into(),
                    variant: "1".into(),
                    ..Default::default()
                },
            )
            .unwrap();
        let parts = s.parts_database().unwrap();
        let (_, insert) =
            seized_core::parts::new_part(&parts.session.doc, parts.root, "SIE.4", "1").unwrap();
        parts.session.commit("part", vec![insert]).unwrap();
        assert!(s.cloud_parts_send_local(&conn, false).is_err());
        s.cloud_parts_send_local(&conn, true).unwrap();
        let numbers: Vec<String> = cloud
            .cloud_parts(&db.id)
            .unwrap()
            .into_iter()
            .map(|r| r.number)
            .collect();
        assert_eq!(numbers, vec!["SIE.1", "SIE.2", "SIE.4"]);
    }
}
