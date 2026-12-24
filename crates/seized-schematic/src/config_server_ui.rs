//! Configurator models kept on the server (ECM-002, ADR-0289). The program works on a copy in
//! the user's configuration folder; Save writes the copy and sends it as the next revision.
//! When another member saved first, their changes are merged in against the revision this copy
//! was based on, and what both changed is decided in the Team work view. A copy that could not
//! be sent is kept and sent by the next Save.

use std::path::{Path, PathBuf};

use eframe::egui;
use serde::{Deserialize, Serialize};

use crate::cloud_ui::WorkDir;
use crate::config_workbench_ui::Ask;
use crate::dock::Tab;
use crate::state::AppState;
use seized_core::cloud::{MOVED_ON, NewRevisionedFile, RevisionedFile};
use seized_core::config_exchange::{self as cx, Exchange, Mode};
use seized_core::config_log::Severity;
use seized_core::config_model as cm;
use seized_store::config_model_store::ModelDb;

const LOG_COMPONENT: &str = "ModelServer";

/// Which model on which server the open copy is of. Kept beside the copy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ServerModel {
    pub host: String,
    pub id: String,
    pub name: String,
    /// The revision the copy is based on.
    pub revision: i64,
    /// Saved here, not yet on the server.
    pub unsent: bool,
    /// The revision being merged in while its conflicts are decided.
    #[serde(skip)]
    pub merging: Option<i64>,
}

impl ServerModel {
    /// The address the history and the settings keep.
    pub fn address(&self) -> String {
        format!("{}{}/{}", cm::SERVER_SCHEME, self.host, self.name)
    }
}

/// The server's part of the Switch back-end section.
#[derive(Debug, Clone, Default)]
pub struct ServerView {
    pub models: Option<Vec<RevisionedFile>>,
    pub new_name: String,
}

/// The files of a copy: the model, the revision it is based on, the server's when merging, and
/// what is known of it.
struct Files {
    model: PathBuf,
    base: PathBuf,
    theirs: PathBuf,
    theirs_text: PathBuf,
    state: PathBuf,
}

/// `host[:port]` of server address `url`.
fn host_of(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    rest.split('/').next().unwrap_or(rest)
}

fn failed(path: &Path) -> impl Fn(std::io::Error) -> String + '_ {
    move |e| format!("{}: {e}", path.display())
}

impl AppState {
    fn server_model_files(&self, id: &str) -> Result<Files, String> {
        // The id is the server's: only what makes a plain file name is taken.
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err("The server's answer is not understood".into());
        }
        let dir = self.config.root.join("server-models");
        std::fs::create_dir_all(&dir).map_err(failed(&dir))?;
        let at = |ext: &str| dir.join(format!("{id}.{ext}"));
        Ok(Files {
            model: at("sscm"),
            base: at("base.sscm"),
            theirs: at("theirs.sscm"),
            theirs_text: at("theirs.sscmx"),
            state: at("json"),
        })
    }

    fn model_server(&self) -> Result<(String, seized_cloud::Client), String> {
        let c = crate::cloud_ui::load_connection(&self.config.root)
            .ok_or("Connect to a server in the data management window first")?;
        Ok((host_of(&c.url).to_string(), self.cloud_client(&c)?))
    }

    /// Reads which models the server holds.
    pub fn list_server_models(&mut self) -> Result<(), String> {
        let (_, client) = self.model_server()?;
        let models = client.config_models()?;
        self.workbench()?.server_view.models = Some(models);
        Ok(())
    }

    /// Makes an empty model `name` on the server and opens it.
    pub fn new_server_model(&mut self, name: &str) -> Result<(), String> {
        let (host, client) = self.model_server()?;
        self.may_switch_model()?;
        let made = client.create_config_model(&NewRevisionedFile {
            name: name.trim().to_string(),
            description: String::new(),
        })?;
        self.list_server_models()?;
        self.open_server_model(&host, &made.name, false)
    }

    /// Switch back-end to model `name` on server `host`.
    pub fn open_server_model(
        &mut self,
        host: &str,
        name: &str,
        read_only: bool,
    ) -> Result<(), String> {
        self.may_switch_model()?;
        // The copy is written anew, which an open file may refuse.
        let w = self.workbench()?;
        if w.server
            .as_ref()
            .is_some_and(|s| s.host == host && s.name == name)
        {
            w.model = None;
        }
        let (m, at) = self.fetch_server_model(host, name, read_only)?;
        let address = at.address();
        self.take_model(m, Some(at))?;
        self.remember_model(&address)
    }

    /// The copy of model `name` on `host`, brought up to date unless it holds what was never
    /// sent.
    pub(crate) fn fetch_server_model(
        &self,
        host: &str,
        name: &str,
        read_only: bool,
    ) -> Result<(ModelDb, ServerModel), String> {
        let (connected, client) = self.model_server()?;
        if connected != host {
            return Err(format!(
                "The program is connected to {connected}; connect to {host} in the data management window first"
            ));
        }
        let found = client
            .config_models()?
            .into_iter()
            .find(|m| m.name == name)
            .ok_or_else(|| format!("There is no model {name} on {host}"))?;
        let files = self.server_model_files(&found.id)?;
        let kept: Option<ServerModel> = std::fs::read_to_string(&files.state)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok());
        let at = match kept {
            Some(k) if k.unsent && files.model.is_file() && files.base.is_file() => ServerModel {
                host: host.to_string(),
                name: found.name,
                ..k
            },
            _ => {
                // Beside the copy first: a broken download leaves the old one.
                client.download_config_model(&found.id, found.revision, &files.theirs)?;
                std::fs::copy(&files.theirs, &files.base).map_err(failed(&files.base))?;
                replace(&files.theirs, &files.model)?;
                ServerModel {
                    host: host.to_string(),
                    id: found.id,
                    name: found.name,
                    revision: found.revision,
                    unsent: false,
                    merging: None,
                }
            }
        };
        keep(&files, &at)?;
        let m = ModelDb::open(&files.model, read_only).map_err(|e| e.to_string())?;
        Ok((m, at))
    }

    /// Sends the copy just saved as the server's next revision; merges first when the server
    /// has moved on. Nothing to do for a model file.
    pub(crate) fn send_server_model(&mut self) -> Result<(), String> {
        let Some(mut at) = self.workbench()?.server.clone() else {
            return Ok(());
        };
        let files = self.server_model_files(&at.id)?;
        at.unsent = true;
        keep(&files, &at)?;
        self.workbench()?.server = Some(at.clone());
        let unsent = |e: String| format!("Saved on this computer, not on the server: {e}");
        let (_, client) = self.model_server().map_err(unsent)?;
        // Others may save between a merge and the next try; a few times is enough to say so.
        for _ in 0..4 {
            if at.merging.is_some() {
                self.adopt_merged(&files, &mut at)?;
            }
            let dir = WorkDir::new()?;
            let copy = dir.path().join("model.sscm");
            self.model_mut()?
                .copy_to(&copy)
                .map_err(|e| e.to_string())?;
            match client.upload_config_model(&at.id, at.revision, &copy) {
                Ok(f) => {
                    std::fs::copy(&copy, &files.base).map_err(failed(&files.base))?;
                    at.revision = f.revision;
                    at.unsent = false;
                    keep(&files, &at)?;
                    self.workbench()?.server = Some(at);
                    return Ok(());
                }
                Err(e) if e.contains(MOVED_ON) => {
                    self.merge_server_model(&client, &files, &mut at)?
                }
                Err(e) => return Err(unsent(e)),
            }
        }
        Err(unsent("others keep saving it; save again".into()))
    }

    /// Merges the server's current revision into the open model. An error when something has to
    /// be decided first, in the Team work view.
    fn merge_server_model(
        &mut self,
        client: &seized_cloud::Client,
        files: &Files,
        at: &mut ServerModel,
    ) -> Result<(), String> {
        let now = client
            .config_models()?
            .into_iter()
            .find(|m| m.id == at.id)
            .ok_or("The model is gone from the server")?;
        client.download_config_model(&at.id, now.revision, &files.theirs)?;
        let text = text_of(&files.theirs)?;
        crate::config_exchange_ui::write(&files.theirs_text, &text)?;
        self.write_config_base(&text_of(&files.base)?)?;
        at.merging = Some(now.revision);
        self.workbench()?.server = Some(at.clone());
        let base = crate::config_exchange_ui::base_path(&files.model);
        if self.import_config_model(&files.theirs_text, &[], Mode::Merge, Some(&base))? {
            return self.write_config_base(&text);
        }
        if let Some(p) = self.exchange()?.pending.as_mut() {
            p.label = format!("Changes of others in {}", at.name);
            p.fetched = Some(text);
        }
        if !crate::dock::contains(&self.dock, Tab::ConfigExchange) {
            crate::dock::toggle_panel(&mut self.dock, &mut self.flyouts, Tab::ConfigExchange);
        }
        Err("Others changed the same as you: decide in the Team work view, then save again".into())
    }

    /// After a merge: the server's revision becomes the one the copy is based on. Only once the
    /// merge was applied; else the next upload is refused and the merge begins again.
    fn adopt_merged(&mut self, files: &Files, at: &mut ServerModel) -> Result<(), String> {
        let Some(revision) = at.merging.take() else {
            return Ok(());
        };
        let base = crate::config_exchange_ui::base_path(&files.model);
        // Applying the merge writes the server's text there.
        let applied =
            std::fs::read_to_string(&base).ok() == std::fs::read_to_string(&files.theirs_text).ok();
        if !applied {
            return Ok(());
        }
        let open = |p: &Path| ModelDb::open(p, true).map_err(|e| e.to_string());
        let (old, theirs) = (open(&files.base)?, open(&files.theirs)?);
        let ours = self.config_doc().ok_or("Choose a model file")?;
        let (cs, kept) = cx::merge_rest(&old.session.doc, ours, &theirs.session.doc);
        drop((old, theirs));
        if !cs.is_empty() {
            self.config_commit("Settings of the model on the server", cs)?;
        }
        for k in kept {
            self.log_config(
                LOG_COMPONENT,
                Severity::Warning,
                &format!("Changed here and on the server; yours stays: {k}"),
                None,
            );
        }
        self.model_mut()?.save().map_err(|e| e.to_string())?;
        std::fs::copy(&files.theirs, &files.base).map_err(failed(&files.base))?;
        at.revision = revision;
        keep(files, at)
    }
}

/// The assemblies of the model in `file`, as the exchange compares them.
fn text_of(file: &Path) -> Result<String, String> {
    let m = ModelDb::open(file, true).map_err(|e| e.to_string())?;
    Ok(Exchange::all(&m.session.doc).to_text())
}

/// Moves `from` over `to`.
fn replace(from: &Path, to: &Path) -> Result<(), String> {
    if to.exists() {
        std::fs::remove_file(to).map_err(failed(to))?;
    }
    std::fs::rename(from, to).map_err(failed(to))
}

fn keep(files: &Files, at: &ServerModel) -> Result<(), String> {
    let text = serde_json::to_string_pretty(at).map_err(|e| e.to_string())?;
    std::fs::write(&files.state, text).map_err(failed(&files.state))
}

/// The models on the server, in the Switch back-end section.
pub(crate) fn section(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    view: &mut ServerView,
    asks: &mut Vec<Ask>,
) {
    ui.horizontal(|ui| {
        ui.label(i.tr("On the server"));
        if ui.button(i.tr("Show models")).clicked() {
            asks.push(Box::new(|s: &mut AppState| s.list_server_models()));
        }
    });
    let Some(models) = &view.models else { return };
    if models.is_empty() {
        ui.weak(i.tr("The server holds no configurator model yet"));
    }
    for m in models {
        let r = ui
            .selectable_label(false, format!("{} ({})", m.name, m.revision))
            .on_hover_text(i.tr("The number is the revision"));
        if r.clicked() {
            let name = m.name.clone();
            asks.push(Box::new(move |s: &mut AppState| {
                let (host, _) = s.model_server()?;
                s.open_server_model(&host, &name, false)
            }));
        }
    }
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("New model on the server"));
        ui.text_edit_singleline(&mut view.new_name)
            .labelled_by(l.id);
        if ui
            .add_enabled(
                !view.new_name.trim().is_empty(),
                egui::Button::new(i.tr("Create")),
            )
            .clicked()
        {
            let name = view.new_name.clone();
            asks.push(Box::new(move |s: &mut AppState| s.new_server_model(&name)));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::{Checked, test_state};
    use crate::cloud_ui::{Connection, save_connection};
    use crate::config_workbench_ui::CONNECTION_SETTING;
    use seized_core::cloud::Transport;
    use seized_core::config_model::AssemblyKind;
    use seized_core::value::Value;
    use std::sync::Arc;

    fn member(dir: &Path, server: &Arc<dyn Transport>, token: &str) -> Checked {
        std::fs::create_dir_all(dir).unwrap();
        let mut s = test_state(dir);
        save_connection(
            &s.config.root,
            &Connection {
                url: "https://models.example.com:8443".into(),
                token: token.into(),
            },
        )
        .unwrap();
        s.cloud_transport = Some(server.clone());
        s.settings
            .set(CONNECTION_SETTING, Value::Text("empty".into()))
            .unwrap();
        s.open_configurator().unwrap();
        s
    }

    fn library(s: &mut AppState, name: &str) {
        s.new_config_assembly(AssemblyKind::Library, name, &["Base".into()])
            .unwrap();
    }

    fn names(s: &AppState) -> Vec<String> {
        cm::assemblies(s.config_doc().unwrap(), AssemblyKind::Library)
            .iter()
            .map(|o| cm::name(o).to_string())
            .collect()
    }

    fn comment(s: &mut AppState, text: &str) {
        let id = cm::library_named(s.config_doc().unwrap(), "A").unwrap().id;
        let c = seized_core::command::Change::set(id, cm::COMMENT_KEY, Value::Text(text.into()));
        s.config_commit("t", vec![c]).unwrap();
    }

    #[test]
    fn two_members_save_one_model_and_neither_loses_anything() {
        // ECM-002, ADR-0289.
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("server");
        let token = seized_server::init(&data, "Acme", "a@example.com", "Ada")
            .unwrap()
            .secret;
        let server: Arc<dyn Transport> = Arc::new(seized_server::InProcess::new(&data).unwrap());
        let mut ann = member(&tmp.path().join("ann"), &server, &token);
        ann.new_server_model("Plant").unwrap();
        library(&mut ann, "A");
        ann.save_model().unwrap();
        // The other opens it by its address and sees the library.
        let mut bob = member(&tmp.path().join("bob"), &server, &token);
        bob.switch_back_end("server://models.example.com:8443/Plant")
            .unwrap();
        assert_eq!(names(&bob), ["A"]);
        assert!(bob.switch_back_end("server://elsewhere/Plant").is_err());
        // Both add something; the second to save gets both.
        library(&mut ann, "B");
        ann.save_model().unwrap();
        library(&mut bob, "C");
        bob.save_model().unwrap();
        assert_eq!(names(&bob), ["A", "B", "C"]);
        // The same value changed by both is decided, not overwritten.
        ann.switch_back_end("server://models.example.com:8443/Plant")
            .unwrap();
        assert_eq!(names(&ann), ["A", "B", "C"]);
        comment(&mut ann, "Ann's");
        ann.save_model().unwrap();
        comment(&mut bob, "Bob's");
        let e = bob.save_model().unwrap_err();
        assert!(e.contains("Team work"), "{e}");
        assert!(bob.save_model().is_err(), "not without a decision");
        bob.resolve_config_conflict(0, cx::Resolution::Internal)
            .unwrap();
        bob.apply_config_import().unwrap();
        bob.save_model().unwrap();
        ann.switch_back_end("server://models.example.com:8443/Plant")
            .unwrap();
        let a = cm::library_named(ann.config_doc().unwrap(), "A").unwrap();
        assert_eq!(a.text(cm::COMMENT_KEY), "Bob's");
        // Out of reach: saved here, sent by a later save, also after a restart.
        ann.cloud_transport = None;
        save_connection(
            &ann.config.root,
            &Connection {
                url: "https://127.0.0.1:1".into(),
                token: token.clone(),
            },
        )
        .unwrap();
        library(&mut ann, "D");
        assert!(ann.save_model().unwrap_err().contains("not on the server"));
        save_connection(
            &ann.config.root,
            &Connection {
                url: "https://models.example.com:8443".into(),
                token,
            },
        )
        .unwrap();
        ann.cloud_transport = Some(server);
        ann.settings
            .set(CONNECTION_SETTING, Value::Text(String::new()))
            .unwrap();
        ann.config_workbench = None;
        ann.open_configurator().unwrap();
        assert_eq!(names(&ann), ["A", "B", "C", "D"]);
        ann.save_model().unwrap();
        bob.switch_back_end("server://models.example.com:8443/Plant")
            .unwrap();
        assert!(names(&bob).contains(&"D".to_string()));
    }
}
