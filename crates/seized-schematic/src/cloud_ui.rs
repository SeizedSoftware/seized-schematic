//! The data-management view inside the application (T9.8, ADR-0146; spec CLD-027): connecting
//! to a self-hosted server with its URL and a personal access token, and the organization's
//! folders, members and teams as the server shows them to this user's role.

use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::action::ActionRegistry;
use seized_core::cloud::{Account, Folder, Item, Me, NewFolder, Team};
use seized_core::cloud_access::Op;
use seized_core::cloud_accounts::Product;
use serde::{Deserialize, Serialize};

use crate::cloud_storage::{Confirm, DocumentDialog, Opened, Request, ShareDialog};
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
    let text = serde_json::to_string_pretty(c).map_err(|e| e.to_string())?;
    seized_cloud::private_file::write(&connection_file(config), &text)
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
    pub document: Option<DocumentDialog>,
    pub notice: Option<String>,
    /// The name of a parts database to create online (CLD-038).
    pub new_parts_database: String,
    pub use_collection: Option<UseCollection>,
}

/// A library collection about to become the parts source (CLD-065).
#[derive(Debug, Clone, PartialEq)]
pub struct UseCollection {
    pub collection: seized_core::cloud::Collection,
    /// The directory scheme that takes its macros; none when empty.
    pub scheme: String,
    /// The name of a scheme to create for it instead.
    pub new_scheme: String,
}

impl AppState {
    pub(crate) fn cloud_client(&self, c: &Connection) -> Result<seized_cloud::Client, String> {
        if c.url.trim().is_empty() || c.token.trim().is_empty() {
            return Err("Sign in first".into());
        }
        Ok(self.client_at(c))
    }

    /// Connects to the server (CLD-027): the caller, folders, members and teams, as far as the
    /// caller's roles show them (CLD-018). A working connection is kept for the next session.
    pub fn cloud_connect(&mut self, c: &Connection) -> Result<Overview, String> {
        let client = self.cloud_client(c)?;
        let me = client.me()?;
        let tiles = client.tiles()?;
        let data = me.account.role.is_some();
        let library = tiles.iter().any(|t| t.product == Product::Library);
        fn when<T>(
            may: bool,
            ask: impl FnOnce() -> Result<Vec<T>, String>,
        ) -> Result<Vec<T>, String> {
            if may { ask() } else { Ok(Vec::new()) }
        }
        let overview = Overview {
            me,
            folders: when(data, || client.folders())?,
            members: when(!tiles.is_empty(), || client.accounts())?,
            teams: when(!tiles.is_empty(), || client.teams())?,
            items: when(data, || client.items())?,
            parts_databases: when(data, || client.parts_databases())?,
            schemes: when(data, || client.schemes())?,
            collections: when(library, || client.collections())?,
        };
        save_connection(&self.config.root, c)?;
        // UI-026, CLD-041: the services' tab and the portal icons follow this member's roles.
        self.check_services();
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
    let (mut connect, mut create, mut sign_in) = (false, false, false);
    let kept = load_connection(&state.config.root);
    let mut requests: Vec<Request> = Vec::new();
    let state_has_project = state.project.is_some();
    let state_parts_cloud = state.cloud_parts_id();
    let state_library = state.library_collection();
    egui::Window::new(i.tr("Data management"))
        .open(&mut open)
        .default_width(520.0)
        .show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| match &kept {
                Some(c) => {
                    ui.label(&c.url);
                    connect = ui.button(i.tr("Refresh")).clicked();
                    crate::assistant_ui::button(state, ui);
                }
                None => {
                    ui.label(i.tr("Nobody is signed in."));
                    sign_in = ui.button(i.tr("Sign in…")).clicked();
                }
            });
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
                i.tr(o.me.account.role_label())
            ));
            ui.heading(i.tr("Folders"));
            if o.folders.is_empty() {
                ui.label(i.tr("No folders"));
            }
            folder_tree(ui, &o.folders, None, &mut d.parent);
            if o.me.account.may(Op::ManageFolders) {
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
                        if o.me.account.may(Op::Upload)
                            && ui.small_button(i.tr("Migrate…")).clicked()
                        {
                            requests.push(Request::MigrateCollection(k.clone()));
                        }
                        if state_library.as_deref() == Some(k.id.as_str()) {
                            ui.label(i.tr("in use"));
                        } else if ui.small_button(i.tr("Use as parts database")).clicked() {
                            requests.push(Request::ChooseScheme(k.clone()));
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
                        i.tr(a.role_label())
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
    use_collection_window(state, ctx, &i, &mut d, &mut requests);
    if let (Some(o), Some(sh)) = (d.overview.clone(), d.share.as_mut()) {
        let mut keep = true;
        let mut asked = None;
        egui::Window::new(i.tr("Share"))
            .open(&mut keep)
            .show(ctx, |ui| {
                asked = crate::cloud_storage::share_ui(ui, &i, &o, sh)
            });
        requests.extend(asked);
        if !keep {
            d.share = None;
        }
    }
    if let Some(doc) = d.document.as_mut() {
        let mut keep = true;
        let mut asked = false;
        egui::Window::new(i.tr("Machine documentation"))
            .open(&mut keep)
            .show(ctx, |ui| {
                asked = crate::cloud_storage::document_ui(ui, &i, doc);
            });
        if asked {
            requests.push(Request::AddToDocumentation);
        }
        if !keep {
            d.document = None;
        }
    }
    if sign_in {
        state.services.dashboard = true;
    }
    // Somebody who is signed in sees the folders at once.
    connect |= kept.is_some() && d.overview.is_none() && d.error.is_none();
    let conn = kept.unwrap_or_default();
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
    let me = &o.me.account;
    if me.may(Op::ManageFolders) {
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
    if me.may(Op::Upload) {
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
        if o.me.account.may(Op::Upload) {
            ui.horizontal(|ui| {
                ui.text_edit_singleline(new_name);
                if ui.button(i.tr("New parts database")).clicked() {
                    requests.push(Request::NewPartsDatabase(new_name.trim().to_string()));
                }
            });
        }
    });
}

/// The open question, if any.
/// Asks where the macros of a collection go before it becomes the parts source (CLD-065).
fn use_collection_window(
    state: &AppState,
    ctx: &egui::Context,
    i: &crate::i18n::I18n,
    d: &mut CloudDialog,
    requests: &mut Vec<Request>,
) {
    let Some(mut u) = d.use_collection.take() else {
        return;
    };
    let (mut open, mut done) = (true, false);
    egui::Window::new(i.tr("Use library collection"))
        .open(&mut open)
        .collapsible(false)
        .show(ctx, |ui| {
            ui.label(format!(
                "{} ({})",
                u.collection.name,
                u.collection.parts.len()
            ));
            ui.label(i.tr(
                "Its released parts become your parts database. Macros they name overwrite those of the same name in the directory scheme.",
            ));
            let none = i.tr("Without macros").to_string();
            ui.add_enabled_ui(u.new_scheme.trim().is_empty(), |ui| {
                egui::ComboBox::from_label(i.tr("Directory scheme for the macros"))
                    .selected_text(if u.scheme.is_empty() { &none } else { &u.scheme })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut u.scheme, String::new(), &none);
                        for s in state.directory_schemes.iter() {
                            if s.origin != seized_core::scheme::SchemeOrigin::Cloud {
                                ui.selectable_value(&mut u.scheme, s.name.clone(), &s.name);
                            }
                        }
                    });
            });
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Or a new scheme with folders of its own"));
                ui.text_edit_singleline(&mut u.new_scheme).labelled_by(l.id);
            });
            done = ui.button(i.tr("Use as parts database")).clicked();
        });
    if done {
        requests.push(Request::UseCollection(u));
    } else if open {
        d.use_collection = Some(u);
    }
}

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
pub(crate) fn run_request(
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
        Request::Publish(item) => {
            client()?.publish(&item.id)?;
            d.notice = Some(
                i.tr("The server draws the project; its new version is in the web viewer when it is done")
                    .to_string(),
            );
            Ok(false)
        }
        Request::ShowInViewer(item) => {
            state.show_in_viewer(&item.id)?;
            Ok(false)
        }
        Request::Document(item) => {
            let all = client()?.documentations()?;
            if !all.may_change {
                return Err(state
                    .i18n
                    .tr("Your role in the machine documentation adds nothing to it")
                    .to_string());
            }
            d.document = Some(DocumentDialog {
                item,
                documentations: all.documentations,
                chosen: None,
            });
            Ok(false)
        }
        Request::AddToDocumentation => {
            let Some((doc, id)) = d
                .document
                .as_ref()
                .and_then(|doc| Some((doc, doc.chosen.clone()?)))
            else {
                return Ok(false);
            };
            client()?.add_to_documentation(&id, &doc.item.id)?;
            d.notice = Some(format!(
                "{} {}",
                doc.item.name,
                state.i18n.tr("is in the machine documentation")
            ));
            d.document = None;
            Ok(true)
        }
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
        Request::Invite => {
            let Some(sh) = d.share.as_mut() else {
                return Ok(false);
            };
            let after = client()?.invite_to_item(
                &sh.item.id,
                &seized_core::cloud::ShareInvitation {
                    email: sh.add_email.trim().to_string(),
                    permission: sh.invite_as,
                    until: None,
                },
            )?;
            let email = sh.add_email.clone();
            sh.invited(&email, &after);
            Ok(true)
        }
        Request::ApplyShares => {
            let Some(sh) = d.share.as_mut() else {
                return Ok(false);
            };
            let applied = client()?.set_shares(&sh.item.id, &sh.wanted()?)?;
            let links = applied
                .external
                .iter()
                .filter_map(|e| {
                    let secret = e.link.as_ref()?;
                    let page = seized_core::cloud::link_page(&conn.url, secret);
                    Some((e.email.clone(), page))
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
        Request::ChooseScheme(collection) => {
            d.use_collection = Some(UseCollection {
                collection,
                scheme: String::new(),
                new_scheme: String::new(),
            });
            Ok(false)
        }
        Request::UseCollection(u) => {
            let new = u.new_scheme.trim().to_string();
            if !new.is_empty() && state.directory_schemes.get(&new).is_none() {
                state.new_library_scheme(&new)?;
            }
            let scheme = if new.is_empty() { u.scheme } else { new };
            let (parts, files) = state.use_library_collection(conn, &u.collection.id, &scheme)?;
            let mut told = format!(
                "{parts} {} · {files} {}",
                i.tr("parts downloaded from the library"),
                i.tr("files")
            );
            if !scheme.is_empty()
                && scheme
                    != state
                        .settings
                        .text(seized_core::master_data::DIRECTORY_SCHEME_SETTING)
            {
                told = format!(
                    "{told}. {} {scheme}",
                    i.tr("To place its macros, choose this directory scheme:")
                );
            }
            d.notice = Some(told);
            Ok(false)
        }
        Request::DownloadScheme(scheme) => {
            state.cloud_download_scheme(conn, &scheme)?;
            d.notice = Some(
                i.tr("The scheme is being downloaded; the status bar shows how far it is")
                    .to_string(),
            );
            Ok(false)
        }
        Request::NewPartsDatabase(name) => {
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
            s.cloud_dialog = Some(CloudDialog::default());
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
        assert!(s.cloud_dialog.is_some());
    }
}
