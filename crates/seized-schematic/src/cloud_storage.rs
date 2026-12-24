//! Project storage in the desktop client (T9.9 part 2, ADR-0148; spec CLD-030 … CLD-037): the
//! open project uploaded as a backup, stored projects opened through the existing restore,
//! files downloaded, and the share dialog. Everything the server does is the server's; this
//! module only moves files between it and the machine.

use std::path::{Path, PathBuf};

use crate::i18n::I18n;
use eframe::egui;
use seized_core::cloud::{ExternalGrant, Grant, InvitedMember, Item, ItemKind, Shares, Subject};
use seized_core::cloud_access::{External, Op, Permission, permission_allows};
use seized_core::documentation::Documentation;
use seized_store::backup::{self, BACKUP_EXT, BackupOptions};
use seized_store::project_file::PROJECT_EXT;

use crate::cloud_ui::UseCollection;
use crate::cloud_ui::{Connection, Overview};
use crate::state::AppState;

/// A temporary file, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(ext: &str) -> Scratch {
        Scratch(std::env::temp_dir().join(format!(
            "seized-cloud-{}-{}.{ext}",
            std::process::id(),
            seized_core::object::ObjectId::new()
        )))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// What opening a stored project came to (CLD-031).
#[derive(Debug, Clone, PartialEq)]
pub enum Opened {
    /// Restored and open.
    Done(PathBuf),
    /// A project of that name exists here: asked `asked` times (of two) whether to replace it.
    Confirm { project: PathBuf, asked: u8 },
}

impl AppState {
    /// Uploads the open project into folder `folder` as a backup, replacing the stored one of
    /// the same name (CLD-030). With `unpack`, its documents and images also go into
    /// `Documents` and `Images` below a folder named after the project.
    pub fn cloud_upload_project(
        &mut self,
        c: &Connection,
        folder: &str,
        unpack: bool,
    ) -> Result<Item, String> {
        let client = self.cloud_client(c)?;
        let path = self
            .project
            .as_ref()
            .map(|p| p.path.clone())
            .ok_or("Open the project to upload first")?;
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let scratch = Scratch::new(BACKUP_EXT);
        self.back_up_open_project(&scratch.0)?;
        let item =
            client.upload_project(folder, &format!("{name}.{BACKUP_EXT}"), &scratch.0, unpack)?;
        self.status = format!("{} {}", item.name, self.i18n.tr("uploaded"));
        Ok(item)
    }

    /// Writes the open project as an archive to `target`.
    pub(crate) fn back_up_open_project(&mut self, target: &Path) -> Result<(), String> {
        let project = self.project.as_ref().ok_or("No project is open")?;
        let path = project.path.clone();
        // PRJ-054: backing up the open project needs it to this user.
        self.lock_project()?;
        let options = BackupOptions {
            projects_dir: self.projects_dir.clone(),
            vars: self.project_path_vars(),
            ..BackupOptions::default()
        };
        self.with_closed(&path, |s| {
            backup::back_up(&path, target, &options, s.env.as_ref())
                .map(drop)
                .map_err(|e| e.to_string())
        })
    }

    /// Downloads stored project `item` and opens it here (CLD-031): restored into the project
    /// directory under its own name and sub-folder. A project of that name here is replaced
    /// only after asking twice (`confirmed` counts the answers given). Once open it is a
    /// local project: nothing about it goes over the network.
    pub fn cloud_open_project(
        &mut self,
        c: &Connection,
        item: &Item,
        confirmed: u8,
    ) -> Result<Opened, String> {
        if item.kind != ItemKind::Project || item.format.is_some() {
            return Err("Only current projects open here; download the others".into());
        }
        let client = self.cloud_client(c)?;
        let scratch = Scratch::new(BACKUP_EXT);
        client.download(&item.id, &scratch.0)?;
        let info = backup::read_info(&scratch.0).map_err(|e| e.to_string())?;
        let dir = info
            .subdirectory
            .split('/')
            .filter(|p| !p.is_empty())
            .fold(self.projects_dir.clone(), |d, p| d.join(p));
        let project = dir.join(format!("{}.{PROJECT_EXT}", info.project));
        let exists = project.exists();
        if exists && confirmed < 2 {
            return Ok(Opened::Confirm {
                project,
                asked: confirmed + 1,
            });
        }
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let source = scratch.0.clone();
        let name = info.project.clone();
        self.with_closed(&project, |s| {
            backup::restore(&source, &dir, &name, exists, s.env.as_ref())
                .map(drop)
                .map_err(|e| format!("{name}: {e}"))
        })?;
        if let Ok(mut db) = self.management_db() {
            db.add_project(&project).map_err(|e| e.to_string())?;
        }
        if self.project.as_ref().is_none_or(|p| p.path != project) {
            self.open_project_confirmed(&project, seized_store::project_file::OpenMode::Default)?;
        }
        Ok(Opened::Done(project))
    }

    /// Fetches file `item` for viewing (CLD-036): into a folder of viewed files below the
    /// system's temporary directory, where it stays while a viewer has it open. Returns where.
    pub fn cloud_fetch_for_viewing(
        &mut self,
        c: &Connection,
        item: &Item,
    ) -> Result<PathBuf, String> {
        let dir = std::env::temp_dir()
            .join("seized-cloud-viewed")
            .join(&item.id);
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        // The name is the server's; only its last component is used here.
        let name = Path::new(&item.name)
            .file_name()
            .ok_or("The file has no usable name")?;
        let to = dir.join(name);
        self.cloud_client(c)?.download(&item.id, &to)?;
        Ok(to)
    }

    /// Downloads `item` to `to` (CLD-031, CLD-036).
    pub fn cloud_download(&mut self, c: &Connection, item: &Item, to: &Path) -> Result<(), String> {
        self.cloud_client(c)?.download(&item.id, to)
    }
}

/// Whether the caller may do `op` on `item`: their role allows it and so does their permission
/// on it (CLD-028; the server enforces the same).
pub fn may(o: &Overview, item: &Item, op: Op) -> bool {
    o.me.account.may(op) && item.permission.is_some_and(|p| permission_allows(p, op))
}

/// A request from the storage part of the window, run after it is drawn.
#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    Upload,
    /// Publish the open project to the web viewer (CLD-074).
    PublishViewer,
    Open(Item),
    Download(Item),
    /// View a file with the system's viewer (CLD-036).
    View(Item),
    Publish(Item),
    /// Show it in the web viewer (CLD-070).
    ShowInViewer(Item),
    /// Asks which machine documentation takes it (CLD-059).
    Document(Item),
    AddToDocumentation,
    Older(Item, i64),
    Delete(Item),
    Share(Item),
    ApplyShares,
    /// The person at the share dialog's e-mail address, into the organization.
    Invite,
    RenameFolder(String),
    MoveFolder(Option<String>),
    DeleteFolder,
    /// Make a cloud parts database the parts source (CLD-038).
    UsePartsDatabase(String),
    /// Create a parts database online (CLD-038).
    NewPartsDatabase(String),
    /// Migrate a library collection into data management (CLD-067).
    MigrateCollection(seized_core::cloud::Collection),
    /// Use a library collection as the parts source (CLD-065).
    /// Asks which directory scheme takes the macros of a collection (CLD-065).
    ChooseScheme(seized_core::cloud::Collection),
    UseCollection(UseCollection),
    /// Download a cloud master data scheme into its mirror (MD-004).
    DownloadScheme(seized_core::cloud::CloudScheme),
    /// The question was answered Yes.
    Confirmed(Confirm),
}

/// A question the window asks before acting.
#[derive(Debug, Clone, PartialEq)]
pub enum Confirm {
    Delete(Item),
    Older(Item, i64),
    /// Deleting the chosen folder with the projects shown below it.
    DeleteFolder {
        projects: usize,
    },
    /// Replacing the local project when opening a stored one (CLD-031: asked twice).
    Open {
        item: Item,
        project: PathBuf,
        asked: u8,
    },
}

/// The dialog that puts a project into a machine documentation (CLD-059).
#[derive(Debug, Clone, PartialEq)]
pub struct DocumentDialog {
    pub item: Item,
    pub documentations: Vec<Documentation>,
    pub chosen: Option<String>,
}

/// Where a documentation is and what it is called.
fn documentation_name(d: &Documentation) -> String {
    let mut names = d.place.clone();
    names.push(d.name.clone());
    names.join(" / ")
}

/// The contents of the dialog: whether to upload now.
pub fn document_ui(ui: &mut egui::Ui, i: &I18n, d: &mut DocumentDialog) -> bool {
    ui.heading(&d.item.name);
    if d.documentations.is_empty() {
        ui.label(i.tr("There is no machine documentation. Add one in the browser first."));
    }
    egui::ScrollArea::vertical()
        .max_height(300.0)
        .show(ui, |ui| {
            for doc in &d.documentations {
                let name = documentation_name(doc);
                ui.selectable_value(&mut d.chosen, Some(doc.id.clone()), name);
            }
        });
    ui.add_enabled(d.chosen.is_some(), egui::Button::new(i.tr("Upload")))
        .clicked()
}

/// The share dialog of one item (CLD-037).
#[derive(Debug, Clone, PartialEq)]
pub struct ShareDialog {
    pub item: Item,
    pub shares: Shares,
    /// The end dates as typed (`YYYY-MM-DD`), internal grants first, then external ones.
    pub until: Vec<String>,
    pub add_subject: Option<Subject>,
    pub add_email: String,
    /// What somebody invited into the organization may do (CLD-029).
    pub invite_as: Permission,
    /// Links of recipients added by the last Apply, shown this once.
    pub links: Vec<(String, String)>,
}

impl ShareDialog {
    pub fn new(item: Item, shares: Shares) -> ShareDialog {
        let date = |u: &Option<i64>| {
            u.map(|s| seized_core::datetime::DateTimeFormat::os().date(s))
                .unwrap_or_default()
        };
        let until = shares
            .internal
            .iter()
            .map(|g| date(&g.until))
            .chain(shares.external.iter().map(|e| date(&e.until)))
            .collect();
        ShareDialog {
            item,
            shares,
            until,
            add_subject: None,
            add_email: String::new(),
            invite_as: Permission::View,
            links: Vec::new(),
        }
    }

    /// Takes over the invitation of `email` from `after`, what the server answered: other
    /// changes made here and not applied yet stay.
    pub fn invited(&mut self, email: &str, after: &Shares) {
        let Some(m) = after
            .invited
            .iter()
            .find(|m| m.email.eq_ignore_ascii_case(email.trim()))
        else {
            return;
        };
        let subject = Subject::Account(m.account.clone());
        if let Some(k) = self
            .shares
            .internal
            .iter()
            .position(|g| g.subject == subject)
        {
            self.shares.internal.remove(k);
            self.until.remove(k);
        }
        let grant = after.internal.iter().find(|g| g.subject == subject);
        if let Some(g) = grant {
            self.until.insert(self.shares.internal.len(), String::new());
            self.shares.internal.push(g.clone());
        }
        self.shares.invited.clone_from(&after.invited);
        self.add_email.clear();
    }

    /// The shares with the typed end dates (the end of the day typed, UTC); an unreadable date
    /// is refused.
    pub fn wanted(&self) -> Result<Shares, String> {
        let mut out = self.shares.clone();
        let ends: Vec<Option<i64>> = self
            .until
            .iter()
            .map(|t| {
                if t.trim().is_empty() {
                    Ok(None)
                } else {
                    seized_core::value::parse_date_utc(t)
                        .map(|d| Some(d + 86_399))
                        .ok_or_else(|| format!("{t} is no date (YYYY-MM-DD)"))
                }
            })
            .collect::<Result<_, _>>()?;
        let n = out.internal.len();
        for (g, u) in out.internal.iter_mut().zip(&ends) {
            g.until = *u;
        }
        for (e, u) in out.external.iter_mut().zip(&ends[n..]) {
            e.until = *u;
        }
        Ok(out)
    }
}

fn permission_label(p: Permission) -> &'static str {
    match p {
        Permission::View => "View",
        Permission::Limited => "Limited",
        Permission::Edit => "Edit",
    }
}

fn subject_name(o: &Overview, invited: &[InvitedMember], s: &Subject) -> String {
    match s {
        Subject::Account(a) => {
            let member = o.members.iter().find(|m| &m.id == a);
            let invited = invited.iter().find(|m| &m.account == a);
            match (member, invited) {
                (Some(m), _) => format!("{} <{}>", m.name, m.email),
                (None, Some(m)) => m.email.clone(),
                (None, None) => a.clone(),
            }
        }
        Subject::Team(t) => o
            .teams
            .iter()
            .find(|x| &x.id == t)
            .map_or_else(|| t.clone(), |x| x.name.clone()),
    }
}

/// The items of folder `folder` with their row actions.
pub fn items_ui(
    ui: &mut egui::Ui,
    i: &I18n,
    o: &Overview,
    folder: &str,
    older: &mut i64,
    requests: &mut Vec<Request>,
) {
    let items: Vec<&Item> = o.items.iter().filter(|it| it.folder == folder).collect();
    if items.is_empty() {
        ui.label(i.tr("No projects or files"));
        return;
    }
    let formats = seized_store::older_formats();
    egui::Grid::new("cloud_items").striped(true).show(ui, |ui| {
        for it in items {
            let mut name = it.name.clone();
            if it.published {
                name = format!("{name} ({})", i.tr("published"));
            }
            let viewable = it.kind == ItemKind::File && may(o, it, Op::ViewContent);
            let label = ui.add(egui::Label::new(name).sense(egui::Sense::click()));
            if viewable && label.double_clicked() {
                requests.push(Request::View(it.clone()));
            }
            label.on_hover_text(format!(
                "{} · {} {}",
                seized_core::datetime::DateTimeFormat::os().date_time(it.modified),
                it.size,
                i.tr("bytes")
            ));
            ui.horizontal(|ui| {
                let current = it.kind == ItemKind::Project && it.format.is_none();
                if current
                    && may(o, it, Op::Download)
                    && ui.small_button(i.tr("Open project")).clicked()
                {
                    requests.push(Request::Open(it.clone()));
                }
                if viewable && ui.small_button(i.tr("View")).clicked() {
                    requests.push(Request::View(it.clone()));
                }
                if may(o, it, Op::Download) && ui.small_button(i.tr("Download")).clicked() {
                    requests.push(Request::Download(it.clone()));
                }
                if current && may(o, it, Op::Publish) && ui.small_button(i.tr("Publish")).clicked()
                {
                    requests.push(Request::Publish(it.clone()));
                }
                if it.viewer
                    && may(o, it, Op::OpenInViewer)
                    && ui.small_button(i.tr("Show in web viewer")).clicked()
                {
                    requests.push(Request::ShowInViewer(it.clone()));
                }
                if current
                    && may(o, it, Op::Download)
                    && ui
                        .small_button(i.tr("Machine documentation…"))
                        .on_hover_text(i.tr("Put a copy into the documentation of a machine"))
                        .clicked()
                {
                    requests.push(Request::Document(it.clone()));
                }
                if current && !formats.is_empty() && may(o, it, Op::GenerateOlderVersion) {
                    if !formats.contains(older) {
                        *older = formats[0];
                    }
                    egui::ComboBox::from_id_salt(("older", &it.id))
                        .selected_text(format!("{} {older}", i.tr("Format")))
                        .show_ui(ui, |ui| {
                            for f in &formats {
                                ui.selectable_value(older, *f, format!("{} {f}", i.tr("Format")));
                            }
                        });
                    if ui
                        .small_button(i.tr("Generate for older version"))
                        .clicked()
                    {
                        requests.push(Request::Older(it.clone(), *older));
                    }
                }
                if may(o, it, Op::Share) && ui.small_button(i.tr("Share…")).clicked() {
                    requests.push(Request::Share(it.clone()));
                }
                if may(o, it, Op::Delete) && ui.small_button(i.tr("Delete")).clicked() {
                    requests.push(Request::Delete(it.clone()));
                }
            });
            ui.end_row();
        }
    });
}

/// The share dialog's contents (CLD-037). Returns what it asks for: Apply or an invitation.
pub fn share_ui(ui: &mut egui::Ui, i: &I18n, o: &Overview, d: &mut ShareDialog) -> Option<Request> {
    ui.heading(&d.item.name);
    let mut asked = None;
    let mut remove_internal = None;
    ui.label(i.tr("Internal users and teams"));
    egui::Grid::new("share_internal").show(ui, |ui| {
        for (k, g) in d.shares.internal.iter_mut().enumerate() {
            ui.label(subject_name(o, &d.shares.invited, &g.subject));
            egui::ComboBox::from_id_salt(("share_perm", k))
                .selected_text(i.tr(permission_label(g.permission)))
                .show_ui(ui, |ui| {
                    for p in [Permission::View, Permission::Limited, Permission::Edit] {
                        ui.selectable_value(&mut g.permission, p, i.tr(permission_label(p)));
                    }
                });
            ui.add(
                egui::TextEdit::singleline(&mut d.until[k])
                    .hint_text(i.tr("Share until"))
                    .desired_width(90.0),
            );
            if ui.small_button("✖").clicked() {
                remove_internal = Some(k);
            }
            ui.end_row();
        }
    });
    if let Some(k) = remove_internal {
        d.shares.internal.remove(k);
        d.until.remove(k);
    }
    ui.horizontal(|ui| {
        let chosen = d.add_subject.as_ref().map_or_else(
            || i.tr("Add user or team").to_string(),
            |s| subject_name(o, &[], s),
        );
        egui::ComboBox::from_id_salt("share_add")
            .selected_text(chosen)
            .show_ui(ui, |ui| {
                for m in &o.members {
                    let s = Subject::Account(m.id.clone());
                    ui.selectable_value(
                        &mut d.add_subject,
                        Some(s.clone()),
                        subject_name(o, &[], &s),
                    );
                }
                for t in &o.teams {
                    let s = Subject::Team(t.id.clone());
                    ui.selectable_value(
                        &mut d.add_subject,
                        Some(s.clone()),
                        subject_name(o, &[], &s),
                    );
                }
            });
        if ui.button(i.tr("Add")).clicked()
            && let Some(s) = d.add_subject.take()
            && !d.shares.internal.iter().any(|g| g.subject == s)
        {
            d.shares.internal.push(Grant {
                subject: s,
                permission: Permission::View,
                until: None,
            });
            d.until.insert(d.shares.internal.len() - 1, String::new());
        }
    });
    ui.separator();
    ui.label(i.tr("External users"));
    let n = d.shares.internal.len();
    let mut remove_external = None;
    egui::Grid::new("share_external").show(ui, |ui| {
        for (k, e) in d.shares.external.iter_mut().enumerate() {
            ui.label(&e.email);
            egui::ComboBox::from_id_salt(("share_ext", k))
                .selected_text(i.tr(match e.access {
                    External::View => "View",
                    External::Download => "Download",
                }))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut e.access, External::View, i.tr("View"));
                    ui.selectable_value(&mut e.access, External::Download, i.tr("Download"));
                });
            ui.add(
                egui::TextEdit::singleline(&mut d.until[n + k])
                    .hint_text(i.tr("Share until"))
                    .desired_width(90.0),
            );
            if ui.small_button("✖").clicked() {
                remove_external = Some(k);
            }
            ui.end_row();
        }
    });
    if let Some(k) = remove_external {
        d.shares.external.remove(k);
        d.until.remove(n + k);
    }
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut d.add_email).hint_text(i.tr("E-mail")));
        if ui.button(i.tr("Add")).clicked() && d.add_email.contains('@') {
            d.shares.external.push(ExternalGrant {
                email: d.add_email.trim().to_string(),
                access: External::View,
                until: None,
                link: None,
            });
            d.until.push(String::new());
            d.add_email.clear();
        }
        if o.me.manages && d.add_email.contains('@') {
            egui::ComboBox::from_id_salt("share_invite_as")
                .selected_text(i.tr(permission_label(d.invite_as)))
                .show_ui(ui, |ui| {
                    for p in [Permission::View, Permission::Limited, Permission::Edit] {
                        ui.selectable_value(&mut d.invite_as, p, i.tr(permission_label(p)));
                    }
                });
            if ui
                .button(i.tr("Invite into the organization"))
                .on_hover_text(i.tr(
                    "They get an invitation to the organization and a mail about what is shared",
                ))
                .clicked()
            {
                asked = Some(Request::Invite);
            }
        }
    });
    for (email, link) in &d.links {
        ui.horizontal(|ui| {
            ui.label(format!("{email}:"));
            let mut text = link.clone();
            ui.add(egui::TextEdit::singleline(&mut text).desired_width(320.0));
        });
    }
    if ui.button(i.tr("Apply")).clicked() {
        asked = Some(Request::ApplyShares);
    }
    asked
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::cloud::Transport;
    use seized_store::project_file::data_dir_of;

    /// A transport that refuses every request and counts them.
    #[derive(Default)]
    struct Offline(std::sync::atomic::AtomicUsize);

    impl Transport for Offline {
        fn send(
            &self,
            _: &str,
            _: &str,
            _: &str,
            _: Option<Vec<u8>>,
        ) -> Result<(u16, Vec<u8>), String> {
            self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Err("offline".into())
        }
        fn upload(&self, _: &str, _: &str, _: &str, _: &Path) -> Result<(u16, Vec<u8>), String> {
            self.send("", "", "", None)
        }
        fn download(&self, _: &str, _: &str, _: &Path) -> Result<(u16, Vec<u8>), String> {
            self.send("", "", "", None)
        }
    }

    #[test]
    fn a_project_goes_up_comes_back_with_two_questions_and_then_works_offline() {
        // CLD-030, CLD-031 AC: uploaded from the open project, opened elsewhere by download
        // and restore, replacing a local copy only after asking twice; afterwards opening it
        // makes no network calls.
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("server");
        let token = seized_server::init(&data, "Acme", "a@example.com", "Ada")
            .unwrap()
            .secret;
        let server: Arc<dyn Transport> = Arc::new(seized_server::InProcess::new(&data).unwrap());
        let conn = Connection {
            url: "https://cloud.example.com".into(),
            token,
        };
        let mut s = test_state(tmp.path());
        s.cloud_transport = Some(server.clone());
        let folder = s.cloud_new_folder(&conn, None, "Machines").unwrap().id;
        let projects = s.projects_dir.clone();
        s.create_project(&projects, "Plant").unwrap();
        let path = s.project.as_ref().unwrap().path.clone();
        let docs = data_dir_of(&path).join(seized_store::documents::DOCUMENTS_DIR);
        std::fs::create_dir_all(&docs).unwrap();
        std::fs::write(docs.join("manual.pdf"), b"%PDF").unwrap();
        let item = s.cloud_upload_project(&conn, &folder, true).unwrap();
        assert_eq!(item.name, "Plant.sschbak");
        assert!(
            s.project.as_ref().is_some_and(|p| p.path == path),
            "still open"
        );
        let o = s.cloud_connect(&conn).unwrap();
        let names: Vec<&str> = o.folders.iter().map(|f| f.name.as_str()).collect();
        assert!(
            names.contains(&"Plant") && names.contains(&"Documents"),
            "{names:?}"
        );
        let manual = o.items.iter().find(|i| i.name == "manual.pdf").unwrap();
        // CLD-036: a file is fetched to be viewed with the system's viewer.
        let viewed = s.cloud_fetch_for_viewing(&conn, manual).unwrap();
        assert_eq!(std::fs::read(&viewed).unwrap(), b"%PDF");
        // CLD-059: into the documentation of a machine, from the window.
        let new = serde_json::json!({"name": "Press", "enclosure": {"serial": "1"}});
        let body = Some(serde_json::to_vec(&new).unwrap());
        let (status, _) = server
            .send("POST", "/documentations", &conn.token, body)
            .unwrap();
        assert_eq!(status, 201);
        let mut d = crate::cloud_ui::CloudDialog {
            overview: Some(s.cloud_connect(&conn).unwrap()),
            ..Default::default()
        };
        let ask = Request::Document(item.clone());
        crate::cloud_ui::run_request(&mut s, &conn, &mut d, ask).unwrap();
        let shown = d.document.as_mut().unwrap();
        shown.chosen = Some(shown.documentations[0].id.clone());
        crate::cloud_ui::run_request(&mut s, &conn, &mut d, Request::AddToDocumentation).unwrap();
        assert!(d.document.is_none() && d.notice.is_some());
        let copies = s.cloud_connect(&conn).unwrap().items;
        assert_eq!(copies.iter().filter(|i| i.name == item.name).count(), 2);
        // The project exists here: asked twice before it is replaced.
        let first = s.cloud_open_project(&conn, &item, 0).unwrap();
        assert!(matches!(first, Opened::Confirm { asked: 1, .. }));
        let second = s.cloud_open_project(&conn, &item, 1).unwrap();
        assert!(matches!(second, Opened::Confirm { asked: 2, .. }));
        assert_eq!(
            s.cloud_open_project(&conn, &item, 2).unwrap(),
            Opened::Done(path.clone())
        );
        assert!(s.project.as_ref().is_some_and(|p| p.path == path));
        // Offline: closing and opening it again touches no network.
        let offline = Arc::new(Offline::default());
        s.cloud_transport = Some(offline.clone());
        s.close_path(&path);
        s.open_project_confirmed(&path, seized_store::project_file::OpenMode::Default)
            .unwrap();
        assert_eq!(offline.0.load(std::sync::atomic::Ordering::SeqCst), 0);
    }

    #[test]
    fn share_dates_are_read_as_the_end_of_the_day() {
        let item = Item {
            id: "i".into(),
            folder: "f".into(),
            name: "P.sschbak".into(),
            kind: ItemKind::Project,
            size: 1,
            sha256: String::new(),
            author: "a".into(),
            owner: "a".into(),
            modified: 0,
            published: false,
            viewer: false,
            format: None,
            permission: Some(Permission::Edit),
        };
        let mut d = ShareDialog::new(
            item,
            Shares {
                internal: vec![Grant {
                    subject: Subject::Team("t".into()),
                    permission: Permission::View,
                    until: None,
                }],
                external: vec![ExternalGrant {
                    email: "x@example.com".into(),
                    access: External::Download,
                    until: Some(86_400 * 2 + 86_399),
                    link: None,
                }],
                invited: Vec::new(),
            },
        );
        assert_eq!(d.until, vec!["".to_string(), "1970-01-03".to_string()]);
        d.until[0] = "1970-01-02".into();
        let w = d.wanted().unwrap();
        assert_eq!(w.internal[0].until, Some(86_400 + 86_399));
        assert_eq!(w.external[0].until, Some(86_400 * 2 + 86_399));
        d.until[1] = "soon".into();
        assert!(d.wanted().is_err());
    }
}
