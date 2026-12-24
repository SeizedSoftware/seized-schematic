//! The data-management view inside the application (T9.8, ADR-0146; spec CLD-027): connecting
//! to a self-hosted server with its URL and a personal access token, and the organization's
//! folders, members and teams as the server shows them to this user's role.

use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::action::ActionRegistry;
use seized_core::cloud::{Account, Folder, Item, Me, NewFolder, Team};
use seized_core::cloud_access::{Op, role_allows};
use serde::{Deserialize, Serialize};

use crate::cloud_storage::{Confirm, Opened, Request, ShareDialog};
use crate::state::AppState;

/// The connection kept between sessions, in the user's configuration directory, readable by
/// the user only (ADR-0146).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Connection {
    pub url: String,
    pub token: String,
}

/// The file the connection is kept in.
pub fn connection_file(config: &Path) -> PathBuf {
    config.join("cloud.json")
}

/// Reads the kept connection, none without one.
pub fn load_connection(config: &Path) -> Option<Connection> {
    let text = std::fs::read_to_string(connection_file(config)).ok()?;
    serde_json::from_str(&text).ok()
}

/// Keeps `c`, readable and writable by the user only.
pub fn save_connection(config: &Path, c: &Connection) -> Result<(), String> {
    std::fs::create_dir_all(config).map_err(|e| format!("{}: {e}", config.display()))?;
    let file = connection_file(config);
    let text = serde_json::to_string_pretty(c).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&file)
            .map_err(|e| format!("{}: {e}", file.display()))?;
        f.write_all(text.as_bytes())
            .map_err(|e| format!("{}: {e}", file.display()))?;
    }
    #[cfg(not(unix))]
    std::fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(())
}

/// A working folder below the system's temporary directory, removed when dropped.
pub(crate) struct WorkDir(std::path::PathBuf);

impl WorkDir {
    pub(crate) fn new() -> Result<WorkDir, String> {
        let dir = std::env::temp_dir().join(format!(
            "seized-cloud-{}-{}",
            std::process::id(),
            seized_core::object::ObjectId::new()
        ));
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        Ok(WorkDir(dir))
    }

    pub(crate) fn path(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What the view shows of the server.
#[derive(Debug, Clone, PartialEq)]
pub struct Overview {
    pub me: Me,
    pub folders: Vec<Folder>,
    pub members: Vec<Account>,
    pub teams: Vec<Team>,
    /// The projects and files the caller sees (CLD-030).
    pub items: Vec<Item>,
    /// The organization's parts databases (CLD-038).
    pub parts_databases: Vec<seized_core::cloud::RevisionedFile>,
    /// The organization's master data schemes (MD-004).
    pub schemes: Vec<seized_core::cloud::CloudScheme>,
    /// The parts library collections the caller sees (CLD-066).
    pub collections: Vec<seized_core::cloud::Collection>,
}

/// The data-management window (CLD-027).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CloudDialog {
    pub url: String,
    pub token: String,
    pub overview: Option<Overview>,
    pub new_folder: String,
    pub parent: Option<String>,
    pub error: Option<String>,
    /// Unpack documents and images when uploading the project (CLD-030).
    pub unpack: bool,
    /// The older format chosen for a copy (CLD-032).
    pub older: i64,
    /// The chosen folder's new name.
    pub folder_name: String,
    pub confirm: Option<Confirm>,
    pub share: Option<ShareDialog>,
    pub notice: Option<String>,
    /// The name of a parts database to create online (CLD-038).
    pub new_parts_database: String,
}

impl AppState {
    pub(crate) fn cloud_client(&self, c: &Connection) -> Result<seized_cloud::Client, String> {
        if c.url.trim().is_empty() || c.token.trim().is_empty() {
            return Err("Enter the server and a token".into());
        }
        Ok(match &self.cloud_transport {
            Some(t) => seized_cloud::Client::with(t.clone(), &c.token),
            None => seized_cloud::Client::new(&c.url, &c.token),
        })
    }

    /// Connects to the server (CLD-027): the caller, folders, members and teams. A working
    /// connection is kept for the next session.
    pub fn cloud_connect(&mut self, c: &Connection) -> Result<Overview, String> {
        let client = self.cloud_client(c)?;
        let me = client.me()?;
        let overview = Overview {
            me,
            folders: client.folders()?,
            members: client.accounts()?,
            teams: client.teams()?,
            items: client.items()?,
            parts_databases: client.parts_databases()?,
            schemes: client.schemes()?,
            collections: client.collections()?,
        };
        save_connection(&self.config.root, c)?;
        // CLD-041: the portal icons follow this member's portal access.
        self.portal_allowed = client.portal_access().ok().map(|a| a.portal);
        self.cloud_connection_changed();
        Ok(overview)
    }

    /// Creates folder `name` below `parent` (CLD-035).
    pub fn cloud_new_folder(
        &mut self,
        c: &Connection,
        parent: Option<String>,
        name: &str,
    ) -> Result<Folder, String> {
        self.cloud_client(c)?.add_folder(&NewFolder {
            parent,
            name: name.to_string(),
        })
    }
}

fn folder_tree(
    ui: &mut egui::Ui,
    folders: &[Folder],
    parent: Option<&str>,
    chosen: &mut Option<String>,
) {
    for f in folders.iter().filter(|f| f.parent.as_deref() == parent) {
        let selected = chosen.as_deref() == Some(f.id.as_str());
        let has_children = folders.iter().any(|c| c.parent.as_deref() == Some(&f.id));
        if has_children {
            let r = egui::CollapsingHeader::new(&f.name)
                .id_salt(&f.id)
                .default_open(true)
                .show(ui, |ui| folder_tree(ui, folders, Some(&f.id), chosen));
            if r.header_response.clicked() {
                *chosen = Some(f.id.clone());
            }
        } else if ui.selectable_label(selected, &f.name).clicked() {
            *chosen = Some(f.id.clone());
        }
    }
}

/// The data-management window.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.cloud_dialog.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let (mut connect, mut create) = (false, false);
    let mut requests: Vec<Request> = Vec::new();
    let state_has_project = state.project.is_some();
    let state_parts_cloud = state.cloud_parts_id();
    let state_library = state.library_collection();
    egui::Window::new(i.tr("Data management"))
        .open(&mut open)
        .default_width(520.0)
        .show(ctx, |ui| {
            egui::Grid::new("cloud_connection")
                .num_columns(2)
                .show(ui, |ui| {
                    ui.label(i.tr("Server"));
                    ui.text_edit_singleline(&mut d.url);
                    ui.end_row();
                    ui.label(i.tr("Access token"));
                    ui.add(egui::TextEdit::singleline(&mut d.token).password(true));
                    ui.end_row();
                });
            if seized_cloud::insecure(&d.url) {
                ui.colored_label(
                    egui::Color32::from_rgb(200, 120, 0),
                    i.tr("The token would travel unencrypted: use an https:// server"),
                );
            }
            if ui.button(i.tr("Connect")).clicked() {
                connect = true;
            }
            if let Some(e) = &d.error {
                ui.colored_label(egui::Color32::RED, e);
            }
            if let Some(n) = &d.notice {
                ui.label(n);
            }
            let Some(o) = &d.overview else {
                return;
            };
            ui.separator();
            ui.label(format!(
                "{} · {} ({})",
                o.me.organization_name,
                o.me.account.name,
                i.tr(o.me.account.role.label())
            ));
            ui.heading(i.tr("Folders"));
            if o.folders.is_empty() {
                ui.label(i.tr("No folders"));
            }
            folder_tree(ui, &o.folders, None, &mut d.parent);
            if role_allows(o.me.account.role, Op::ManageFolders) {
                ui.horizontal(|ui| {
                    ui.text_edit_singleline(&mut d.new_folder);
                    if ui.button(i.tr("New folder")).clicked() {
                        create = true;
                    }
                });
            }
            if let Some(folder) = d.parent.clone() {
                storage_ui(
                    ui,
                    &i,
                    o,
                    state_has_project,
                    &folder,
                    (&mut d.unpack, &mut d.older, &mut d.folder_name),
                    &mut requests,
                );
            }
            parts_databases_ui(
                ui,
                &i,
                o,
                &state_parts_cloud,
                &mut d.new_parts_database,
                &mut requests,
            );
            egui::CollapsingHeader::new(i.tr("Library collections")).show(ui, |ui| {
                for k in &o.collections {
                    ui.horizontal(|ui| {
                        ui.label(format!("{} ({})", k.name, k.parts.len()));
                        if role_allows(o.me.account.role, Op::Upload)
                            && ui.small_button(i.tr("Migrate…")).clicked()
                        {
                            requests.push(Request::MigrateCollection(k.clone()));
                        }
                        if state_library.as_deref() == Some(k.id.as_str()) {
                            ui.label(i.tr("in use"));
                        } else if ui.small_button(i.tr("Use as parts database")).clicked() {
                            requests.push(Request::UseCollection(k.id.clone()));
                        }
                    });
                }
                if o.collections.is_empty() {
                    ui.label(i.tr("No collections"));
                }
            });
            egui::CollapsingHeader::new(i.tr("Master data schemes")).show(ui, |ui| {
                for sc in &o.schemes {
                    ui.horizontal(|ui| {
                        ui.label(&sc.name);
                        if ui.small_button(i.tr("Download")).clicked() {
                            requests.push(Request::DownloadScheme(sc.clone()));
                        }
                    });
                }
                if o.schemes.is_empty() {
                    ui.label(i.tr("Upload a scheme from the directory settings"));
                }
            });
            egui::CollapsingHeader::new(i.tr("Members")).show(ui, |ui| {
                for a in &o.members {
                    ui.label(format!(
                        "{} <{}> · {}",
                        a.name,
                        a.email,
                        i.tr(a.role.label())
                    ));
                }
            });
            egui::CollapsingHeader::new(i.tr("Teams")).show(ui, |ui| {
                for t in &o.teams {
                    ui.label(format!("{} ({})", t.name, t.members.len()));
                }
            });
        });
    confirm_window(ctx, &i, &mut d, &mut requests);
    if let (Some(o), Some(sh)) = (d.overview.clone(), d.share.as_mut()) {
        let mut keep = true;
        let mut apply = false;
        egui::Window::new(i.tr("Share"))
            .open(&mut keep)
            .show(ctx, |ui| {
                apply = crate::cloud_storage::share_ui(ui, &i, &o, sh)
            });
        if apply {
            requests.push(Request::ApplyShares);
        }
        if !keep {
            d.share = None;
        }
    }
    let conn = Connection {
        url: d.url.trim().to_string(),
        token: d.token.trim().to_string(),
    };
    for r in requests {
        match run_request(state, &conn, &mut d, r) {
            Ok(refresh) => connect |= refresh,
            Err(e) => d.error = Some(e),
        }
    }
    if create {
        let name = d.new_folder.trim().to_string();
        match state.cloud_new_folder(&conn, d.parent.clone(), &name) {
            Ok(_) => {
                d.new_folder.clear();
                connect = true;
            }
            Err(e) => d.error = Some(e),
        }
    }
    if connect {
        match state.cloud_connect(&conn) {
            Ok(o) => {
                d.overview = Some(o);
                d.error = None;
            }
            Err(e) => d.error = Some(e),
        }
    }
    if open {
        state.cloud_dialog = Some(d);
    }
}

/// The chosen folder's actions and items (CLD-030 … CLD-036).
/// `choices`: unpacking on upload, the older format and the folder's new name.
fn storage_ui(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    o: &Overview,
    has_project: bool,
    folder: &str,
    choices: (&mut bool, &mut i64, &mut String),
    requests: &mut Vec<Request>,
) {
    let (unpack, older, folder_name) = choices;
    let Some(f) = o.folders.iter().find(|f| f.id == folder) else {
        return;
    };
    ui.separator();
    ui.heading(&f.name);
    let role = o.me.account.role;
    if role_allows(role, Op::ManageFolders) {
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(folder_name).desired_width(140.0));
            if ui.button(i.tr("Rename")).clicked() {
                requests.push(Request::RenameFolder(folder_name.trim().to_string()));
            }
            egui::ComboBox::from_id_salt("cloud_move")
                .selected_text(i.tr("Move to…"))
                .show_ui(ui, |ui| {
                    if ui.selectable_label(false, i.tr("Top level")).clicked() {
                        requests.push(Request::MoveFolder(None));
                    }
                    for t in o.folders.iter().filter(|t| t.id != folder) {
                        if ui.selectable_label(false, &t.name).clicked() {
                            requests.push(Request::MoveFolder(Some(t.id.clone())));
                        }
                    }
                });
            if ui.button(i.tr("Delete folder")).clicked() {
                requests.push(Request::DeleteFolder);
            }
        });
    }
    if role_allows(role, Op::Upload) {
        ui.horizontal(|ui| {
            if ui
                .add_enabled(has_project, egui::Button::new(i.tr("Upload project")))
                .clicked()
            {
                requests.push(Request::Upload);
            }
            ui.checkbox(unpack, i.tr("Unpack documents and images"));
            // CLD-074: the pages to the web viewer, the archive here.
            if ui
                .add_enabled(
                    has_project,
                    egui::Button::new(i.tr("Publish to web viewer")),
                )
                .clicked()
            {
                requests.push(Request::PublishViewer);
            }
        });
    }
    crate::cloud_storage::items_ui(ui, i, o, folder, older, requests);
}

/// The organization's parts databases (CLD-038): which is the parts source here, choosing
/// one, and creating one online (not chosen by that).
fn parts_databases_ui(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    o: &Overview,
    chosen: &Option<String>,
    new_name: &mut String,
    requests: &mut Vec<Request>,
) {
    egui::CollapsingHeader::new(i.tr("Parts databases")).show(ui, |ui| {
        for db in &o.parts_databases {
            ui.horizontal(|ui| {
                ui.label(format!(
                    "{} ({} {})",
                    db.name,
                    i.tr("revision"),
                    db.revision
                ));
                if chosen.as_deref() == Some(db.id.as_str()) {
                    ui.label(i.tr("in use"));
                } else if ui.small_button(i.tr("Use as parts database")).clicked() {
                    requests.push(Request::UsePartsDatabase(db.id.clone()));
                }
            });
        }
        if role_allows(o.me.account.role, Op::Upload) {
            ui.horizontal(|ui| {
                ui.text_edit_singleline(new_name);
                if ui.button(i.tr("New parts database")).clicked() {
                    requests.push(Request::NewRevisionedFile(new_name.trim().to_string()));
                }
            });
        }
    });
}

/// The open question, if any.
fn confirm_window(
    ctx: &egui::Context,
    i: &crate::i18n::I18n,
    d: &mut CloudDialog,
    requests: &mut Vec<Request>,
) {
    let Some(c) = d.confirm.clone() else {
        return;
    };
    let mut answer = None;
    egui::Window::new(i.tr("Data management"))
        .collapsible(false)
        .show(ctx, |ui| {
            match &c {
                Confirm::Delete(item) => {
                    ui.label(format!("{} {}?", i.tr("Delete for everyone it is shared with:"), item.name));
                }
                Confirm::DeleteFolder { projects } => {
                    ui.label(format!(
                        "{} ({projects} {})",
                        i.tr("Delete the folder with everything in it, for everyone?"),
                        i.tr("projects")
                    ));
                }
                Confirm::Older(_, _) => {
                    // CLD-032: the warnings shown before a copy for an older version.
                    for w in [
                        "In the older format objects may be lost, damaged or shown differently.",
                        "What is lost is not recovered when the project is opened in a newer version again.",
                        "The content is not guaranteed to be identical.",
                        "Keep working in the current version.",
                    ] {
                        ui.label(i.tr(w));
                    }
                }
                Confirm::Open { project, asked, .. } => {
                    ui.label(format!(
                        "{} {} ({asked}/2)",
                        i.tr("This replaces the project here:"),
                        project.display()
                    ));
                }
            }
            ui.horizontal(|ui| {
                if ui.button(i.tr("Yes")).clicked() {
                    answer = Some(true);
                }
                if ui.button(i.tr("No")).clicked() {
                    answer = Some(false);
                }
            });
        });
    match answer {
        Some(true) => {
            d.confirm = None;
            requests.push(Request::Confirmed(c));
        }
        Some(false) => d.confirm = None,
        None => {}
    }
}

/// Opens stored project `item`, asking again while a local one would be replaced.
fn open_stored(
    state: &mut AppState,
    conn: &Connection,
    d: &mut CloudDialog,
    item: Item,
    confirmed: u8,
) -> Result<bool, String> {
    match state.cloud_open_project(conn, &item, confirmed)? {
        Opened::Done(_) => {
            d.notice = Some(format!("{} {}", item.name, state.i18n.tr("opened")));
        }
        Opened::Confirm { project, asked } => {
            d.confirm = Some(Confirm::Open {
                item,
                project,
                asked,
            });
        }
    }
    Ok(false)
}

/// Runs request `r` of the window; whether the overview must be fetched again.
fn run_request(
    state: &mut AppState,
    conn: &Connection,
    d: &mut CloudDialog,
    r: Request,
) -> Result<bool, String> {
    let i = state.i18n.clone();
    let client = || state.cloud_client(conn);
    let Some(o) = d.overview.clone() else {
        return Ok(false);
    };
    match r {
        Request::PublishViewer => {
            let folder = d.parent.clone().ok_or("Choose a folder")?;
            state.publish_to_viewer(conn, &folder)?;
            d.notice = Some(state.status.clone());
            Ok(true)
        }
        Request::Upload => {
            let folder = d.parent.clone().ok_or("Choose a folder")?;
            state.cloud_upload_project(conn, &folder, d.unpack)?;
            Ok(true)
        }
        Request::Open(item) => open_stored(state, conn, d, item, 0),
        Request::Download(item) => {
            let to = state.picker.save_file(
                &state.projects_dir,
                &item.name,
                crate::picker::FileKind::Document,
            );
            if let Some(to) = to {
                state.cloud_download(conn, &item, &to)?;
                d.notice = Some(format!("{} {}", i.tr("Downloaded to"), to.display()));
            }
            Ok(false)
        }
        Request::View(item) => {
            let file = state.cloud_fetch_for_viewing(conn, &item)?;
            crate::session::open_with_system(&file)?;
            Ok(false)
        }
        Request::Publish(item) => client()?.publish(&item.id).map(|_| true),
        Request::Older(item, format) => {
            d.confirm = Some(Confirm::Older(item, format));
            Ok(false)
        }
        Request::Delete(item) => {
            d.confirm = Some(Confirm::Delete(item));
            Ok(false)
        }
        Request::Share(item) => {
            let shares = client()?.shares(&item.id)?;
            d.share = Some(ShareDialog::new(item, shares));
            Ok(false)
        }
        Request::ApplyShares => {
            let Some(sh) = d.share.as_mut() else {
                return Ok(false);
            };
            let applied = client()?.set_shares(&sh.item.id, &sh.wanted()?)?;
            let base = conn.url.trim_end_matches('/');
            let links = applied
                .external
                .iter()
                .filter_map(|e| {
                    e.link.as_ref().map(|l| {
                        (
                            e.email.clone(),
                            format!(
                                "{base}{}{}/{l}",
                                seized_core::cloud::API,
                                seized_core::cloud::LINKS
                            ),
                        )
                    })
                })
                .collect();
            let item = sh.item.clone();
            *sh = ShareDialog::new(item, applied);
            sh.links = links;
            Ok(true)
        }
        Request::UsePartsDatabase(id) => {
            state.use_cloud_parts(conn, &id)?;
            d.notice = Some(
                i.tr("The cloud parts database is the parts source")
                    .to_string(),
            );
            Ok(false)
        }
        Request::MigrateCollection(k) => {
            state.open_library_migration(k)?;
            Ok(false)
        }
        Request::UseCollection(id) => {
            let n = state.use_library_collection(conn, &id)?;
            d.notice = Some(format!("{n} {}", i.tr("parts downloaded from the library")));
            Ok(false)
        }
        Request::DownloadScheme(scheme) => {
            let name = state.cloud_download_scheme(conn, &scheme)?;
            d.notice = Some(format!(
                "{name}: {}",
                i.tr("downloaded; choose it in the directory settings")
            ));
            Ok(false)
        }
        Request::NewRevisionedFile(name) => {
            client()?.create_parts_database(&seized_core::cloud::NewRevisionedFile {
                name,
                description: String::new(),
            })?;
            d.new_parts_database.clear();
            Ok(true)
        }
        Request::RenameFolder(name) => {
            let id = d.parent.clone().ok_or("Choose a folder")?;
            client()?.rename_folder(&id, &name).map(|_| true)
        }
        Request::MoveFolder(target) => {
            let id = d.parent.clone().ok_or("Choose a folder")?;
            client()?.move_folder(&id, target.as_deref()).map(|_| true)
        }
        Request::DeleteFolder => {
            let id = d.parent.clone().ok_or("Choose a folder")?;
            let below = subtree(&o.folders, &id);
            let projects = o
                .items
                .iter()
                .filter(|it| {
                    it.kind == seized_core::cloud::ItemKind::Project && below.contains(&it.folder)
                })
                .count();
            d.confirm = Some(Confirm::DeleteFolder { projects });
            Ok(false)
        }
        Request::Confirmed(Confirm::Delete(item)) => client()?.delete_item(&item.id).map(|_| true),
        Request::Confirmed(Confirm::Older(item, format)) => {
            client()?.older(&item.id, format).map(|_| true)
        }
        Request::Confirmed(Confirm::Open { item, asked, .. }) => {
            open_stored(state, conn, d, item, asked)
        }
        Request::Confirmed(Confirm::DeleteFolder { .. }) => {
            let id = d.parent.clone().ok_or("Choose a folder")?;
            let removed = client()?.delete_folder(&id)?;
            d.parent = None;
            d.notice = Some(format!(
                "{} {} · {} {}",
                removed.projects,
                i.tr("projects"),
                removed.files,
                i.tr("files")
            ));
            Ok(true)
        }
    }
}

/// Folder `id` and the folders below it.
fn subtree(folders: &[Folder], id: &str) -> Vec<String> {
    let mut out = vec![id.to_string()];
    let mut k = 0;
    while k < out.len() {
        let parent = out[k].clone();
        out.extend(
            folders
                .iter()
                .filter(|f| f.parent.as_deref() == Some(&parent))
                .map(|f| f.id.clone()),
        );
        k += 1;
    }
    out
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    r.register(
        seized_core::action::ActionDef::new(
            "data.cloud",
            "Data management…",
            "Connect to the data management server and show its folders",
        ),
        |s: &mut AppState, _| {
            let kept = load_connection(&s.config.root).unwrap_or_default();
            s.cloud_dialog = Some(CloudDialog {
                url: kept.url,
                token: kept.token,
                ..CloudDialog::default()
            });
            Ok(())
        },
    );
    r.register(
        seized_core::action::ActionDef::new(
            "data.cloud_master_data",
            "Synchronize cloud master data…",
            "Compare the master data of the directory scheme in force with its cloud scheme and transfer items",
        ),
        |s: &mut AppState, _| {
            s.open_cloud_master_data_sync()
                .map_err(seized_core::action::ActionError::Failed)
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::action::{ActionContext, Channel};

    #[test]
    fn the_data_management_view_opens_inside_the_application() {
        // CLD-027 AC: from the desktop client the data-management view opens inside the
        // application, showing the server's folders; the connection is kept, user-only.
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("server");
        let token = seized_server::init(&data, "Acme", "a@example.com", "Ada")
            .unwrap()
            .secret;
        let url = "https://cloud.example.com".to_string();
        let mut s = test_state(tmp.path());
        s.cloud_transport = Some(std::sync::Arc::new(
            seized_server::InProcess::new(&data).unwrap(),
        ));
        let conn = Connection {
            url: url.clone(),
            token,
        };
        s.cloud_new_folder(&conn, None, "Machines").unwrap();
        let o = s.cloud_connect(&conn).unwrap();
        assert_eq!(o.me.organization_name, "Acme");
        assert_eq!(o.folders[0].name, "Machines");
        assert_eq!(load_connection(&s.config.root), Some(conn));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(connection_file(&s.config.root))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        s.run_action(
            Some(Channel::CommandLine),
            "data.cloud",
            &mut ActionContext::new(),
        )
        .unwrap();
        assert_eq!(s.cloud_dialog.as_ref().unwrap().url, url);
    }
}
