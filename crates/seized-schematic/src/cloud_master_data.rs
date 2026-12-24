//! Master data in the cloud on the desktop (T9.10, ADR-0149; spec CLD-040, MD-004, MD-006):
//! a directory scheme uploaded as a cloud scheme, a cloud scheme downloaded into a local mirror
//! that becomes a write-protected directory scheme, the check at start, and the
//! synchronization dialog.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::cloud::{CLOUD_SUFFIX, CloudScheme, SchemeFile};
use seized_core::cloud_master_data::{self as cmd, CATEGORIES, Filter, Row};
use seized_core::master_data as md;
use seized_core::scheme::{Scheme, SchemeOrigin};
use seized_core::value::Value;
use sha2::{Digest, Sha256};

use crate::cloud_transfer::Item;
use crate::cloud_ui::{Connection, load_connection};
use crate::i18n::I18n;
use crate::state::AppState;

/// The cloud scheme a directory scheme uploads into (MD-004): its name with the suffix.
pub fn cloud_name(local: &str) -> String {
    if local.ends_with(CLOUD_SUFFIX) {
        local.to_string()
    } else {
        format!("{local}{CLOUD_SUFFIX}")
    }
}

fn mtime(path: &Path) -> i64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}

fn sha(path: &Path) -> Result<String, String> {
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

/// The files below `dir` as `<category>/<relative path>`.
fn scan_into(
    category: &str,
    dir: &Path,
    rel: &str,
    out: &mut Vec<SchemeFile>,
) -> Result<(), String> {
    let Ok(entries) = std::fs::read_dir(dir.join(rel)) else {
        return Ok(());
    };
    let mut entries: Vec<PathBuf> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let sub = if rel.is_empty() {
            name
        } else {
            format!("{rel}/{name}")
        };
        if p.is_dir() {
            scan_into(category, dir, &sub, out)?;
        } else {
            out.push(SchemeFile {
                path: format!("{category}/{sub}"),
                sha256: sha(&p)?,
                size: std::fs::metadata(&p).map_or(0, |m| m.len()),
                modified: mtime(&p),
            });
        }
    }
    Ok(())
}

impl AppState {
    /// Where cloud schemes are mirrored (MD-004: the local cloud-data directory).
    fn cloud_master_data_root(&self) -> PathBuf {
        self.config.root.join("cloud").join("masterdata")
    }

    fn mirror(&self, scheme: &str) -> PathBuf {
        self.cloud_master_data_root().join(scheme)
    }

    /// The master data directories of directory scheme `name`, path variables expanded.
    fn scheme_dirs(&self, name: &str) -> Result<Vec<(&'static str, PathBuf)>, String> {
        let scheme = self
            .directory_schemes
            .get(name)
            .ok_or_else(|| format!("There is no directory scheme {name}"))?;
        CATEGORIES
            .iter()
            // A scheme saved before a category was added has no directory for it.
            .filter_map(|(key, category)| Some((category, scheme.values.get(*key)?)))
            .map(|(category, dir)| {
                let text = dir.as_text().unwrap_or("").to_string();
                Ok((*category, self.typed_path(&text, PathBuf::new())?))
            })
            .collect()
    }

    /// The files of directory scheme `name` as a cloud scheme would hold them.
    fn scheme_files(&self, name: &str) -> Result<Vec<SchemeFile>, String> {
        let mut out = Vec::new();
        for (category, dir) in self.scheme_dirs(name)? {
            scan_into(category, &dir, "", &mut out)?;
        }
        Ok(out)
    }

    /// The local file of scheme path `path` in directory scheme `name`.
    pub(crate) fn local_file(&self, name: &str, path: &str) -> Result<PathBuf, String> {
        let (category, rest) = path.split_once('/').ok_or("Not a master data path")?;
        let dir = self
            .scheme_dirs(name)?
            .into_iter()
            .find(|(c, _)| *c == category)
            .map(|(_, d)| d)
            .ok_or_else(|| format!("{category} is no master data category"))?;
        below(&dir, rest)
    }

    /// Uploads directory scheme `name` from the directory settings (MD-004, CLD-040): every
    /// file of its master data directories, into the cloud scheme of its name with the cloud
    /// suffix, at the scheme's top level, in the background. Refused for network paths and
    /// directories without a common master data root. Nothing in the cloud is deleted.
    pub fn cloud_upload_scheme(&mut self, c: &Connection, name: &str) -> Result<(), String> {
        let dirs = self.scheme_dirs(name)?;
        let shown: Vec<(&str, String)> = dirs
            .iter()
            .map(|(c, d)| (*c, d.display().to_string()))
            .collect();
        let pairs: Vec<(&str, &str)> = shown.iter().map(|(c, d)| (*c, d.as_str())).collect();
        cmd::check_upload(&pairs)?;
        let client = self.cloud_client(c)?;
        let target = cloud_name(name);
        let files = self.scheme_files(name)?;
        let items = files
            .into_iter()
            .map(|f| {
                Ok(Item::Up {
                    scheme: target.clone(),
                    local: self.local_file(name, &f.path)?,
                    path: f.path,
                    modified: f.modified,
                })
            })
            .collect::<Result<_, String>>()?;
        let told = format!("{} {target}", self.i18n.tr("file(s) uploaded to"));
        self.start_cloud_transfer(client, items, told)
    }

    /// Downloads cloud scheme `scheme` into its local mirror in the background; the mirror
    /// then is a write-protected directory scheme of the same name (MD-004).
    pub fn cloud_download_scheme(
        &mut self,
        c: &Connection,
        scheme: &CloudScheme,
    ) -> Result<(), String> {
        let client = self.cloud_client(c)?;
        let mirror = self.mirror(&scheme.name);
        let items = client
            .scheme_files(&scheme.id)?
            .into_iter()
            .map(|file| {
                Ok(Item::Down {
                    scheme: scheme.id.clone(),
                    local: below(&mirror, &file.path)?,
                    file,
                })
            })
            .collect::<Result<_, String>>()?;
        let told = self
            .i18n
            .tr("file(s) downloaded; choose the scheme in the directory settings")
            .to_string();
        self.start_cloud_transfer(client, items, told)
    }

    /// Makes every local mirror a write-protected directory scheme (MD-004); called at start,
    /// since such schemes are never saved.
    pub fn register_cloud_mirrors(&mut self) {
        let Ok(entries) = std::fs::read_dir(self.cloud_master_data_root()) else {
            return;
        };
        let projects = self.settings.text("user.projects_dir").to_string();
        let mut found = Vec::new();
        for e in entries.filter_map(Result::ok) {
            let dir = e.path();
            if !dir.is_dir() {
                continue;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            let mut values: BTreeMap<String, Value> = CATEGORIES
                .iter()
                .map(|(key, category)| {
                    (
                        key.to_string(),
                        Value::Text(dir.join(category).display().to_string()),
                    )
                })
                .collect();
            // Projects are never master data (MD-004): the user's own folder stays.
            values.insert("user.projects_dir".into(), Value::Text(projects.clone()));
            found.push(Scheme {
                name,
                description: "Cloud master data".into(),
                origin: SchemeOrigin::Cloud,
                values,
            });
        }
        self.directory_schemes.merge(found);
    }

    /// The directory scheme in force.
    fn active_directory_scheme(&self) -> String {
        self.settings.text(md::DIRECTORY_SCHEME_SETTING).to_string()
    }

    /// The cloud scheme matching directory scheme `name`, if the cloud has one.
    fn cloud_counterpart(&self, c: &Connection, name: &str) -> Result<Option<CloudScheme>, String> {
        let target = cloud_name(name);
        Ok(self
            .cloud_client(c)?
            .schemes()?
            .into_iter()
            .find(|s| s.name.eq_ignore_ascii_case(&target)))
    }

    /// The rows of the synchronization dialog for directory scheme `name` (MD-006).
    pub fn cloud_master_data_rows(
        &mut self,
        c: &Connection,
        name: &str,
    ) -> Result<(Option<CloudScheme>, Vec<Row>), String> {
        let cloud = self.cloud_counterpart(c, name)?;
        let remote = match &cloud {
            Some(s) => self.cloud_client(c)?.scheme_files(&s.id)?,
            None => Vec::new(),
        };
        let local = self.scheme_files(name)?;
        Ok((cloud, cmd::compare(&local, &remote)))
    }

    /// Starts moving scheme paths `paths` of directory scheme `name` (MD-006 arrows): up to its
    /// cloud scheme, or down into the scheme's directories.
    pub fn cloud_master_data_transfer(
        &mut self,
        c: &Connection,
        name: &str,
        paths: &[String],
        up: bool,
    ) -> Result<(), String> {
        let client = self.cloud_client(c)?;
        let items = if up {
            let target = cloud_name(name);
            paths
                .iter()
                .map(|p| {
                    let local = self.local_file(name, p)?;
                    Ok(Item::Up {
                        scheme: target.clone(),
                        path: p.clone(),
                        modified: mtime(&local),
                        local,
                    })
                })
                .collect::<Result<Vec<_>, String>>()?
        } else {
            let scheme = self
                .cloud_counterpart(c, name)?
                .ok_or("The cloud has no such scheme")?;
            let files = client.scheme_files(&scheme.id)?;
            paths
                .iter()
                .map(|p| {
                    let file = files
                        .iter()
                        .find(|f| f.path.eq_ignore_ascii_case(p))
                        .ok_or_else(|| format!("{p} is not in the cloud"))?;
                    Ok(Item::Down {
                        scheme: scheme.id.clone(),
                        file: file.clone(),
                        local: self.local_file(name, &file.path)?,
                    })
                })
                .collect::<Result<_, String>>()?
        };
        let told = self.i18n.tr("file(s) transferred").to_string();
        self.start_cloud_transfer(client, items, told)
    }

    /// The check at start (MD-004): with a cloud scheme in force and a kept connection, newer
    /// or missing cloud data opens the question. Without a cloud scheme nothing reaches the
    /// network.
    pub fn check_cloud_master_data(&mut self) {
        let name = self.active_directory_scheme();
        let is_cloud = self
            .directory_schemes
            .get(&name)
            .is_some_and(|s| s.origin == SchemeOrigin::Cloud);
        if !is_cloud {
            return;
        }
        let Some(c) = load_connection(&self.config.root) else {
            return;
        };
        match self.cloud_master_data_rows(&c, &name) {
            Ok((_, rows)) => {
                let n = cmd::to_download(&rows).len();
                if n > 0 {
                    self.cloud_master_data_prompt = Some(n);
                }
            }
            Err(e) => self.status = format!("{}: {e}", self.i18n.tr("Cloud master data")),
        }
    }

    /// "Yes" at start (MD-006): newer cloud items replace older local ones, missing ones are
    /// added.
    pub fn cloud_master_data_download_newer(&mut self, c: &Connection) -> Result<(), String> {
        let name = self.active_directory_scheme();
        let (_, rows) = self.cloud_master_data_rows(c, &name)?;
        let paths: Vec<String> = cmd::to_download(&rows)
            .iter()
            .map(|r| r.path().to_string())
            .collect();
        self.cloud_master_data_transfer(c, &name, &paths, false)
    }
}

/// The file of scheme path `path` below `dir`.
pub(crate) fn below(dir: &Path, path: &str) -> Result<PathBuf, String> {
    let segments = path.split('/');
    if segments
        .clone()
        .any(|s| s.is_empty() || s == "." || s == ".." || s.contains(['\\', ':']))
    {
        return Err(format!("{path} is not a path below the scheme"));
    }
    Ok(segments.fold(dir.to_path_buf(), |d, s| d.join(s)))
}

/// Downloads `f` to `local`, dated as in the cloud so both sides compare as they are.
pub(crate) fn download_to(
    client: &seized_cloud::Client,
    scheme: &str,
    local: &Path,
    f: &SchemeFile,
) -> Result<(), String> {
    if let Some(dir) = local.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    client.download_scheme_file(scheme, &f.path, local)?;
    let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(f.modified.max(0) as u64);
    std::fs::File::options()
        .write(true)
        .open(local)
        .and_then(|h| h.set_modified(t))
        .map_err(|e| format!("{}: {e}", local.display()))
}

/// The synchronization dialog (MD-006).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SyncDialog {
    pub scheme: String,
    /// The files on both sides.
    pub files: Vec<Row>,
    /// What the lists show of them: a symbol library is one item.
    pub rows: Vec<Row>,
    pub filter: Filter,
    /// The column the lists are sorted by: 0 status, 1 name, 2 type, 3 date.
    pub sort: usize,
    pub chosen_local: BTreeSet<String>,
    pub chosen_cloud: BTreeSet<String>,
    pub message: Option<String>,
}

impl AppState {
    /// Opens the synchronization dialog on the directory scheme in force (MD-006).
    pub fn open_cloud_master_data_sync(&mut self) -> Result<(), String> {
        let c = load_connection(&self.config.root)
            .ok_or("Connect to the data management server first")?;
        let scheme = self.active_directory_scheme();
        let mut d = SyncDialog {
            scheme,
            sort: 1,
            ..SyncDialog::default()
        };
        d.compared(self.cloud_master_data_rows(&c, &d.scheme)?.1);
        // MD-004: what was put into the mirror by hand goes up with this synchronization.
        if self
            .directory_schemes
            .get(&d.scheme)
            .is_some_and(|s| s.origin == SchemeOrigin::Cloud)
        {
            d.chosen_local = d
                .rows
                .iter()
                .filter(|r| r.status == cmd::Status::OnlyLocal)
                .map(|r| r.path().to_string())
                .collect();
        }
        self.cloud_master_data_dialog = Some(d);
        Ok(())
    }

    /// Compares both sides again in the open synchronization dialog, after a transfer.
    pub(crate) fn compare_cloud_master_data(&mut self) {
        let Some(mut d) = self.cloud_master_data_dialog.take() else {
            return;
        };
        let rows = load_connection(&self.config.root)
            .ok_or_else(|| "Connect to the data management server first".to_string())
            .and_then(|c| self.cloud_master_data_rows(&c, &d.scheme));
        match rows {
            Ok((_, rows)) => {
                d.compared(rows);
                d.message = Some(self.status.clone());
            }
            Err(e) => d.message = Some(e),
        }
        self.cloud_master_data_dialog = Some(d);
    }

    /// Deletes what was downloaded from the cloud (PART-038): the copies of parts databases and
    /// the mirrors of master data schemes, with what was changed in them and not synchronized
    /// ([`Self::unsent_cloud_parts`]). Refused while a mirror is the directory scheme in force.
    pub fn delete_local_cloud_data(&mut self) -> Result<(), String> {
        if self.cloud_transfer.is_some() {
            return Err("Master data are being transferred: wait until that is done".into());
        }
        let active = self.active_directory_scheme();
        let mirrors: Vec<String> = self
            .directory_schemes
            .iter()
            .filter(|s| s.origin == SchemeOrigin::Cloud)
            .map(|s| s.name.clone())
            .collect();
        if mirrors.contains(&active) {
            return Err(
                "Choose another directory scheme first: the one in force is local cloud data"
                    .into(),
            );
        }
        self.delete_local_cloud_parts()?;
        let root = self.cloud_master_data_root();
        if root.exists() {
            std::fs::remove_dir_all(&root).map_err(|e| format!("{}: {e}", root.display()))?;
        }
        self.directory_schemes.remove_origin(SchemeOrigin::Cloud);
        Ok(())
    }
}

impl SyncDialog {
    fn compared(&mut self, files: Vec<Row>) {
        self.rows = cmd::items(&files);
        self.files = files;
        self.chosen_local.clear();
        self.chosen_cloud.clear();
    }
}

fn sorted<'a>(rows: impl Iterator<Item = &'a Row>, sort: usize, local: bool) -> Vec<&'a Row> {
    let mut v: Vec<&Row> = rows.collect();
    let date = |r: &Row| {
        if local { &r.local } else { &r.cloud }
            .as_ref()
            .map_or(0, |f| f.modified)
    };
    match sort {
        0 => v.sort_by_key(|r| r.status),
        2 => v.sort_by(|a, b| a.kind().cmp(b.kind()).then(a.name().cmp(b.name()))),
        3 => v.sort_by_key(|r| date(r)),
        _ => v.sort_by_key(|r| r.name().to_lowercase()),
    }
    v
}

fn side_ui(ui: &mut egui::Ui, i: &I18n, d: &mut SyncDialog, local: bool) {
    let rows: Vec<Row> = d
        .rows
        .iter()
        .filter(|r| d.filter.shows(r.status))
        .filter(|r| {
            if local {
                r.local.is_some()
            } else {
                r.cloud.is_some()
            }
        })
        .cloned()
        .collect();
    let fmt = seized_core::datetime::DateTimeFormat::os();
    egui::Grid::new(("cloud_md", local))
        .striped(true)
        .show(ui, |ui| {
            ui.label("");
            for (k, title) in ["Status", "Name", "Type", "Modification date"]
                .iter()
                .enumerate()
            {
                if ui.button(i.tr(title)).clicked() {
                    d.sort = k;
                }
            }
            ui.end_row();
            for r in sorted(rows.iter(), d.sort, local) {
                let path = r.path().to_string();
                let chosen = if local {
                    &mut d.chosen_local
                } else {
                    &mut d.chosen_cloud
                };
                let mut on = chosen.contains(&path);
                if ui.checkbox(&mut on, "").changed() {
                    if on {
                        chosen.insert(path.clone());
                    } else {
                        chosen.remove(&path);
                    }
                }
                ui.label(i.tr(r.status.label()));
                ui.label(r.name()).on_hover_text(&path);
                ui.label(i.tr(r.kind()));
                let f = if local { &r.local } else { &r.cloud };
                ui.label(
                    f.as_ref()
                        .map(|f| fmt.date_time(f.modified))
                        .unwrap_or_default(),
                );
                ui.end_row();
            }
        });
}

/// The synchronization dialog (MD-006).
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    prompt(state, ctx);
    let Some(mut d) = state.cloud_master_data_dialog.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let (mut up, mut down) = (false, false);
    egui::Window::new(i.tr("Synchronize cloud master data"))
        .open(&mut open)
        .default_width(900.0)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(format!("{}: {}", i.tr("Scheme"), d.scheme));
                egui::ComboBox::from_id_salt("cloud_md_filter")
                    .selected_text(i.tr(d.filter.label()))
                    .show_ui(ui, |ui| {
                        for f in Filter::ALL {
                            ui.selectable_value(&mut d.filter, f, i.tr(f.label()));
                        }
                    });
            });
            if let Some(m) = &d.message {
                ui.label(m);
            }
            ui.columns(3, |cols| {
                cols[0].heading(i.tr("Local"));
                egui::ScrollArea::vertical()
                    .id_salt("cloud_md_local")
                    .show(&mut cols[0], |ui| side_ui(ui, &i, &mut d, true));
                cols[1].add_space(40.0);
                let free = state.cloud_transfer.is_none();
                let arrow = |ui: &mut egui::Ui, text: &str| {
                    ui.add_enabled(free, egui::Button::new(i.tr(text)))
                        .clicked()
                };
                if arrow(&mut cols[1], "Upload") {
                    up = true;
                }
                if arrow(&mut cols[1], "Download") {
                    down = true;
                }
                cols[2].heading(i.tr("Cloud"));
                egui::ScrollArea::vertical()
                    .id_salt("cloud_md_cloud")
                    .show(&mut cols[2], |ui| side_ui(ui, &i, &mut d, false));
            });
        });
    if up || down {
        let chosen = if up { &d.chosen_local } else { &d.chosen_cloud };
        let paths: Vec<String> = chosen
            .iter()
            .flat_map(|item| cmd::files(&d.files, item, up))
            .map(str::to_string)
            .collect();
        let result = load_connection(&state.config.root)
            .ok_or_else(|| "Connect to the data management server first".to_string())
            .and_then(|c| state.cloud_master_data_transfer(&c, &d.scheme, &paths, up));
        d.message = result.err();
    }
    if open {
        state.cloud_master_data_dialog = Some(d);
    }
}

/// The question at start (MD-006): Yes downloads, User-defined opens the dialog, No goes on.
fn prompt(state: &mut AppState, ctx: &egui::Context) {
    let Some(n) = state.cloud_master_data_prompt else {
        return;
    };
    let i = state.i18n.clone();
    let mut answer = None;
    egui::Window::new(i.tr("Cloud master data"))
        .collapsible(false)
        .show(ctx, |ui| {
            ui.label(format!(
                "{} ({n})",
                i.tr("The cloud holds newer master data. Download it?")
            ));
            ui.horizontal(|ui| {
                if ui.button(i.tr("Yes")).clicked() {
                    answer = Some(0);
                }
                if ui.button(i.tr("User-defined")).clicked() {
                    answer = Some(1);
                }
                if ui.button(i.tr("No")).clicked() {
                    answer = Some(2);
                }
            });
        });
    let Some(a) = answer else {
        return;
    };
    state.cloud_master_data_prompt = None;
    let result = match a {
        0 => load_connection(&state.config.root)
            .ok_or_else(|| "Connect to the data management server first".to_string())
            .and_then(|c| state.cloud_master_data_download_newer(&c)),
        1 => state.open_cloud_master_data_sync(),
        _ => Ok(()),
    };
    if let Err(e) = result {
        state.report_error(e);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::cloud::Transport;
    use seized_core::cloud_master_data::Status;

    #[test]
    fn a_scheme_goes_up_comes_down_write_protected_and_synchronizes_item_by_item() {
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
        // A local scheme "Test" with its master data below one root.
        let root = tmp.path().join("md");
        let mut values = BTreeMap::new();
        for (key, category) in CATEGORIES {
            let dir = root.join(category);
            std::fs::create_dir_all(&dir).unwrap();
            values.insert(key.to_string(), Value::Text(dir.display().to_string()));
        }
        std::fs::create_dir_all(root.join("symbols/Special")).unwrap();
        std::fs::write(root.join("symbols/Special/lib.toml"), b"symbols").unwrap();
        std::fs::write(root.join("forms/Terminal.fmt"), b"form").unwrap();
        s.directory_schemes
            .create("Test", "", SchemeOrigin::User, values)
            .unwrap();
        // MD-004: user 1 uploads "Test"; it arrives as "Test (cloud)", at its top level.
        s.cloud_upload_scheme(&conn, "Test").unwrap();
        assert_eq!(s.finish_cloud_transfer().unwrap(), 2);
        let cloud = seized_cloud::Client::with(server.clone(), &token);
        let scheme = cloud.schemes().unwrap().remove(0);
        assert_eq!(scheme.name, "Test (cloud)");
        let paths: Vec<String> = cloud
            .scheme_files(&scheme.id)
            .unwrap()
            .into_iter()
            .map(|f| f.path)
            .collect();
        assert_eq!(
            paths,
            vec!["forms/Terminal.fmt", "symbols/Special/lib.toml"]
        );
        // User 2 downloads it: a write-protected directory scheme over the mirror.
        s.cloud_download_scheme(&conn, &scheme).unwrap();
        s.finish_cloud_transfer().unwrap();
        let name = scheme.name.clone();
        let mirror = s.directory_schemes.get(&name).unwrap();
        assert_eq!(mirror.origin, SchemeOrigin::Cloud);
        assert!(s.directory_schemes.save(&name, BTreeMap::new()).is_err());
        s.activate_directory_scheme(&name).unwrap();
        s.check_cloud_master_data();
        assert!(s.cloud_master_data_prompt.is_none(), "in step");
        // Nothing of the scheme is saved: it comes back from the mirror at start.
        let mut fresh = test_state(tmp.path());
        fresh.register_cloud_mirrors();
        assert!(fresh.directory_schemes.get(&name).is_some());
        // User 1 adds a plot frame and uploads again: the start check asks.
        std::fs::write(root.join("plot_frames/A3.pfr"), b"frame").unwrap();
        s.cloud_upload_scheme(&conn, "Test").unwrap();
        s.finish_cloud_transfer().unwrap();
        s.check_cloud_master_data();
        assert_eq!(s.cloud_master_data_prompt.take(), Some(1));
        // MD-006 AC: a cloud-only item transferred appears locally as identical.
        let (_, rows) = s.cloud_master_data_rows(&conn, &name).unwrap();
        let only = rows.iter().find(|r| r.status == Status::OnlyCloud).unwrap();
        assert_eq!(only.name(), "A3");
        assert_eq!(only.kind(), "Plot frame");
        let path = only.path().to_string();
        s.cloud_master_data_transfer(&conn, &name, &[path], false)
            .unwrap();
        s.finish_cloud_transfer().unwrap();
        let (_, rows) = s.cloud_master_data_rows(&conn, &name).unwrap();
        assert!(
            rows.iter().all(|r| r.status == Status::Identical),
            "{rows:?}"
        );
        // A local change goes up item by item and is identical afterwards.
        std::fs::write(
            s.local_file(&name, "forms/Terminal.fmt").unwrap(),
            b"changed form",
        )
        .unwrap();
        let (_, rows) = s.cloud_master_data_rows(&conn, &name).unwrap();
        let changed = rows.iter().find(|r| r.name() == "Terminal").unwrap();
        assert_ne!(changed.status, Status::Identical);
        s.cloud_master_data_transfer(&conn, &name, &["forms/Terminal.fmt".into()], true)
            .unwrap();
        s.finish_cloud_transfer().unwrap();
        let (_, rows) = s.cloud_master_data_rows(&conn, &name).unwrap();
        assert!(rows.iter().all(|r| r.status == Status::Identical));
        // MD-004: a file put into the mirror by hand is chosen for the next synchronization.
        let own = s.local_file(&name, "macros/Own.mac").unwrap();
        std::fs::create_dir_all(own.parent().unwrap()).unwrap();
        std::fs::write(own, b"macro").unwrap();
        s.open_cloud_master_data_sync().unwrap();
        let d = s.cloud_master_data_dialog.take().unwrap();
        assert_eq!(
            d.chosen_local,
            BTreeSet::from(["macros/Own.mac".to_string()])
        );
        // PART-038: the local data go, but not from under the scheme in force.
        assert!(s.delete_local_cloud_data().is_err());
        s.activate_directory_scheme("Test").unwrap();
        s.delete_local_cloud_data().unwrap();
        assert!(s.directory_schemes.get(&name).is_none());
        assert!(!s.cloud_master_data_root().exists());
    }

    #[test]
    fn a_scheme_on_a_network_share_is_not_uploaded() {
        // MD-004 AC.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let values = CATEGORIES
            .iter()
            .map(|(k, c)| (k.to_string(), Value::Text(format!("//server/share/{c}"))))
            .collect();
        s.directory_schemes
            .create("Shared", "", SchemeOrigin::User, values)
            .unwrap();
        let conn = Connection {
            url: "https://cloud.example.com".into(),
            token: "t".into(),
        };
        let refused = s.cloud_upload_scheme(&conn, "Shared").unwrap_err();
        assert!(refused.contains("network path"), "{refused}");
    }
}
