//! The downloads area (T14.5, ADR-0228; spec CLD-014): the product's releases, tools and
//! add-ons from the operator's folder, for members of role User and higher, in the browser and
//! as the release list the desktop's update check reads. Activation keys, which CLD-014 names
//! beside them, do not exist (SYS-017).

use std::path::{Path, PathBuf};

use axum::extract::{Path as UrlPath, State};
use axum::http::HeaderMap;
use axum::response::{Html, Response};
use seized_core::cloud_access::Role;
use seized_core::releases::{File, List};

use crate::storage::{hash_file, not_found, send_blob};
use crate::{ApiError, AppState, Caller, forbidden, internal, with};

/// The list's name, in the operator's folder and below the area's address.
const LIST: &str = "releases.json";

fn folder(dir: &Path) -> PathBuf {
    dir.join("downloads")
}

/// Loads the downloads area of data directory `dir` from folder `from`: its `releases.json`
/// and the files it names, which must lie beside it and match their checksums. What the area
/// held before and the list no longer names goes. Returns how many files it holds.
pub fn load_downloads(dir: &Path, from: &Path) -> Result<usize, String> {
    let list = from.join(LIST);
    let text = std::fs::read(&list).map_err(|e| format!("{}: {e}", list.display()))?;
    let mut list = List::parse(&text)?;
    // Everything is checked before anything is replaced.
    let mut names = std::collections::BTreeSet::new();
    for f in list.files() {
        let path = from.join(&f.name);
        let (sha, size) = hash_file(&path).map_err(|e| format!("{}: {}", path.display(), e.1))?;
        if (sha.as_str(), size) != (f.sha256.as_str(), f.size) {
            return Err(format!(
                "{}: not the file the release list describes",
                path.display()
            ));
        }
        names.insert(f.name.clone());
    }
    let local = |f: &mut File| f.url = format!("files/{}", f.name);
    for r in &mut list.releases {
        r.files.iter_mut().for_each(local);
    }
    for t in &mut list.tools {
        t.files.iter_mut().for_each(local);
    }
    for a in &mut list.addons {
        local(&mut a.file);
    }
    let io = |p: &Path| {
        let p = p.display().to_string();
        move |e: std::io::Error| format!("{p}: {e}")
    };
    let to = folder(dir);
    std::fs::create_dir_all(&to).map_err(io(&to))?;
    for name in &names {
        let (source, target) = (from.join(name), to.join(name));
        std::fs::copy(&source, &target).map_err(io(&target))?;
    }
    // The list last: until then the old one is served, whose files are still there.
    let (new, target) = (to.join("releases.json.new"), to.join(LIST));
    let json = serde_json::to_vec_pretty(&list).map_err(|e| e.to_string())?;
    std::fs::write(&new, json).map_err(io(&new))?;
    std::fs::rename(&new, &target).map_err(io(&target))?;
    for entry in std::fs::read_dir(&to).map_err(io(&to))?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name != LIST && !names.contains(&name) {
            std::fs::remove_file(entry.path()).map_err(io(&entry.path()))?;
        }
    }
    Ok(names.len())
}

fn may_download(c: &rusqlite::Connection, who: &Caller) -> Result<(), ApiError> {
    crate::accounts::organizations::must_company(c, &who.organization, "downloads")?;
    if who.role >= Role::User {
        Ok(())
    } else {
        Err(forbidden("open the downloads"))
    }
}

/// The list as loaded; an empty one before the operator loaded any.
fn stored(dir: &Path) -> Result<List, ApiError> {
    match std::fs::read(folder(dir).join(LIST)) {
        Ok(text) => List::parse(&text).map_err(internal),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(List {
            product: seized_core::releases::PRODUCT.into(),
            ..List::default()
        }),
        Err(e) => Err(internal(e)),
    }
}

pub(crate) async fn list(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<List>, ApiError> {
    let dir = s.dir.clone();
    with(s, h, move |c, who| {
        may_download(c, &who)?;
        stored(&dir).map(axum::Json)
    })
    .await
}

pub(crate) async fn file(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(name): UrlPath<String>,
) -> Result<Response, ApiError> {
    let dir = s.dir.clone();
    let (file, size) = with(s, h, move |c, who| {
        may_download(c, &who)?;
        // Only what the list names: the name is never used as a path before that.
        let list = stored(&dir)?;
        let f = list
            .files()
            .find(|f| f.name == name)
            .ok_or_else(|| not_found("No such download"))?;
        let file = std::fs::File::open(folder(&dir).join(&f.name)).map_err(internal)?;
        Ok(((file, f.name.clone()), f.size))
    })
    .await?;
    Ok(send_blob(file.0, size, &file.1, false))
}

pub(crate) async fn page() -> Html<&'static str> {
    Html(include_str!("downloads.html"))
}
