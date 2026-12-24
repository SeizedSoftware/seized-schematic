//! Copies of a whole documentation (CLD-054 to CLD-056): as a ZIP archive that can be imported
//! again, and as what is sent to somebody.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::path::Path;

use axum::body::Body;
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use rusqlite::{Connection, params};
use seized_core::documentation::Plate;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{
    Details, Doc, Information, Tree, What, add, add_component, add_enclosure, check_location,
    collect_all, details_of, files, must_change, note, plates, projects, seen, to_json,
};
use crate::storage::{Incoming, bad, blob, receive, send_blob};
use crate::{ApiError, AppState, Caller, internal, with};

/// The file of the archive that says what the documentation is.
const HEAD: &str = "documentation.json";

/// The largest [`HEAD`], in bytes.
const MAX_HEAD: u64 = 32 << 20;

#[derive(Serialize, Deserialize)]
struct Enclosure {
    #[serde(flatten)]
    plate: Plate,
    #[serde(default)]
    components: Vec<Plate>,
}

/// A file of a copy: the newest version of one of the documentation's.
#[derive(Clone, Serialize, Deserialize)]
struct Copied {
    /// The names of the folders it is in, the outermost first.
    #[serde(default)]
    folders: Vec<String>,
    name: String,
    sha256: String,
    size: u64,
}

impl Copied {
    fn path(&self) -> String {
        let mut path = self.folders.join("/");
        if !path.is_empty() {
            path.push('/');
        }
        path + &self.name
    }
}

/// A documentation without the organization it is in.
#[derive(Serialize, Deserialize)]
pub(crate) struct Copy {
    pub(crate) name: String,
    #[serde(default)]
    information: Information,
    enclosures: Vec<Enclosure>,
    #[serde(default)]
    folders: Vec<Tree>,
    #[serde(default)]
    files: Vec<Copied>,
}

impl Copy {
    pub(crate) fn of(c: &Connection, d: &Doc) -> Result<Copy, ApiError> {
        let folders = files::folders(c, &d.id)?;
        let mut paths: BTreeMap<Option<&str>, Vec<String>> = BTreeMap::from([(None, Vec::new())]);
        // A folder comes after the one it is in, so go through them until all have a path.
        while paths.len() <= folders.len() {
            let before = paths.len();
            for f in &folders {
                if let Some(above) = paths.get(&f.parent.as_deref()) {
                    let mut own = above.clone();
                    own.push(f.name.clone());
                    paths.insert(Some(&f.id), own);
                }
            }
            if paths.len() == before {
                break;
            }
        }
        let files = files::list(c, &d.id)?
            .into_iter()
            .map(|f| Copied {
                folders: paths.get(&f.folder.as_deref()).cloned().unwrap_or_default(),
                name: f.name,
                sha256: f.sha,
                size: f.size as u64,
            })
            .collect();
        let enclosures = plates(c, "doc_enclosures", "documentation", &d.id)?
            .into_iter()
            .map(|(id, plate)| {
                let components = plates(c, "doc_components", "enclosure", &id)?;
                Ok(Enclosure {
                    plate,
                    components: components.into_iter().map(|(_, p)| p).collect(),
                })
            })
            .collect::<Result<_, ApiError>>()?;
        Ok(Copy {
            name: d.name.clone(),
            information: d.information.clone(),
            enclosures,
            folders: tree(&folders, None),
            files,
        })
    }

    /// The hashes of its files.
    pub(crate) fn hashes(&self) -> BTreeSet<&str> {
        self.files.iter().map(|f| &*f.sha256).collect()
    }

    /// Bytes its files take.
    pub(crate) fn size(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }

    /// Makes a documentation of the caller's from it, with a code of its own or `code`: its id.
    /// Its files are stored already. What projects held before goes to `gone`.
    pub(crate) fn make(
        self,
        c: &Connection,
        who: &Caller,
        location: Option<&str>,
        code: Option<&str>,
        gone: &mut Vec<String>,
    ) -> Result<String, ApiError> {
        if self.enclosures.is_empty() {
            return Err(bad("The documentation names no enclosure"));
        }
        super::check_tree(&self.folders, 0)?;
        let id = add(c, who, &self.name, location, code)?;
        c.execute(
            "UPDATE documentations SET information = ?2 WHERE id = ?1",
            params![id, to_json(&self.information.checked()?)?],
        )
        .map_err(internal)?;
        for e in self.enclosures {
            let new = add_enclosure(c, &id, e.plate)?;
            for p in e.components {
                add_component(c, &new, p)?;
            }
        }
        files::add_tree(c, &id, None, &self.folders)?;
        let folders = files::folders(c, &id)?;
        for f in &self.files {
            let mut at: Option<&str> = None;
            for name in &f.folders {
                let next = folders
                    .iter()
                    .find(|x| x.parent.as_deref() == at && x.name == *name)
                    .ok_or_else(|| bad(format!("There is no folder for {}", f.path())))?;
                at = Some(&next.id);
            }
            let name = files::file_name(&f.name)?;
            let held = (&*f.sha256, f.size);
            match name.strip_suffix(".sschbak") {
                Some(project) => {
                    projects::add(c, who, &id, at, project, held, gone)?;
                }
                None => {
                    files::add_file(c, who, &id, at, &name, held)?;
                }
            }
        }
        Ok(id)
    }
}

fn tree(all: &[files::Folder], parent: Option<&str>) -> Vec<Tree> {
    all.iter()
        .filter(|f| f.parent.as_deref() == parent)
        .map(|f| Tree {
            name: f.name.clone(),
            folders: tree(all, Some(&f.id)),
        })
        .collect()
}

fn write(copy: &Copy, dir: &Path) -> Result<Incoming, ApiError> {
    let target = Incoming::new(dir)?;
    let file = std::fs::File::create(&target.path).map_err(internal)?;
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default().large_file(true);
    zip.start_file(HEAD, options).map_err(internal)?;
    zip.write_all(&serde_json::to_vec_pretty(copy).map_err(internal)?)
        .map_err(internal)?;
    for f in &copy.files {
        zip.start_file(format!("Files/{}", f.path()), options)
            .map_err(internal)?;
        let mut from = std::fs::File::open(blob(dir, &f.sha256)).map_err(internal)?;
        std::io::copy(&mut from, &mut zip).map_err(internal)?;
    }
    zip.finish().map_err(internal)?;
    Ok(target)
}

/// `GET /documentations/{id}/archive`: all of it as a ZIP archive, which the import takes
/// (CLD-055).
pub(crate) async fn export(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<Response, ApiError> {
    let dir = s.dir.clone();
    with(s, h, move |c, who| {
        files::must_read(&who)?;
        let d = seen(c, &who, &id)?;
        // Written under the lock, so that nothing it names goes meanwhile.
        let zip = write(&Copy::of(c, &d)?, &dir)?;
        let file = std::fs::File::open(&zip.path).map_err(internal)?;
        let size = file.metadata().map_err(internal)?.len();
        Ok(send_blob(file, size, &format!("{}.zip", d.name), false))
    })
    .await
}

/// Copies at most `most` bytes, and says what they were.
fn take(from: &mut impl Read, to: &Path, most: u64) -> Result<(String, u64), ApiError> {
    let mut file = std::fs::File::create(to).map_err(internal)?;
    let (mut h, mut size, mut buf) = (Sha256::new(), 0u64, vec![0u8; 1 << 16]);
    loop {
        let n = from.read(&mut buf).map_err(broken)?;
        if n == 0 {
            break;
        }
        size += n as u64;
        if size > most {
            return Err(ApiError(
                StatusCode::PAYLOAD_TOO_LARGE,
                "The organization's storage is full".into(),
            ));
        }
        h.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(internal)?;
    }
    Ok((crate::storage::hex(&h.finalize()), size))
}

fn broken(e: impl std::fmt::Display) -> ApiError {
    bad(format!("The archive cannot be read: {e}"))
}

/// What the archive at `path` holds, its files taken out of it; at most `most` bytes.
fn read(
    path: &Path,
    dir: &Path,
    mut most: u64,
) -> Result<(Copy, Vec<(Incoming, String)>), ApiError> {
    let file = std::fs::File::open(path).map_err(internal)?;
    let mut zip = zip::ZipArchive::new(file).map_err(broken)?;
    let mut copy: Copy = {
        let head = zip.by_name(HEAD).map_err(|_| {
            bad("This is no archive of a documentation: download one from the list to import it")
        })?;
        let mut text = Vec::new();
        head.take(MAX_HEAD).read_to_end(&mut text).map_err(broken)?;
        serde_json::from_slice(&text).map_err(broken)?
    };
    if copy.files.len() > super::MOST as usize {
        return Err(bad("That is too much at once"));
    }
    let mut out = Vec::new();
    for f in &mut copy.files {
        let mut from = zip
            .by_name(&format!("Files/{}", f.path()))
            .map_err(|_| bad(format!("The archive lacks {}", f.path())))?;
        let to = Incoming::new(dir)?;
        let (sha, size) = take(&mut from, &to.path, most)?;
        most -= size;
        (f.sha256, f.size) = (sha.clone(), size);
        // Whatever the archive calls it, a project is called what it is.
        if f.name.to_lowercase().ends_with(".sschbak") {
            f.name = projects::file_of(&projects::project_in(&to.path)?);
        }
        out.push((to, sha));
    }
    Ok((copy, out))
}

/// Where an imported documentation goes.
#[derive(Clone, Deserialize)]
pub(crate) struct Target {
    #[serde(default)]
    location: Option<String>,
}

/// `PUT /documentations/import?location=L`: a documentation from a ZIP archive (CLD-054).
pub(crate) async fn import(
    State(s): State<AppState>,
    h: HeaderMap,
    Query(t): Query<Target>,
    body: Body,
) -> Result<(StatusCode, axum::Json<Details>), ApiError> {
    let asked = t.clone();
    with(s.clone(), h.clone(), move |c, who| {
        must_change(&who)?;
        check_location(c, &who, asked.location.as_deref())
    })
    .await?;
    let (incoming, _, _) = receive(&s, &h, body).await?;
    let most = crate::storage::allowance(&s, &h).await?;
    let dir = s.dir.clone();
    let (copy, held) = tokio::task::spawn_blocking(move || read(&incoming.path, &dir, most))
        .await
        .map_err(internal)??;
    let (dir, url) = (s.dir.clone(), s.url.clone());
    with(s, h, move |c, who| {
        let tx = c.unchecked_transaction().map_err(internal)?;
        let hashes: Vec<String> = held.iter().map(|(_, sha)| sha.clone()).collect();
        for (file, sha) in held {
            file.store(&dir, &sha)?;
        }
        let mut gone = Vec::new();
        let made = copy
            .make(&tx, &who, t.location.as_deref(), None, &mut gone)
            .and_then(|id| {
                note(&tx, &who.account.id, &id, What::Created, "")?;
                details_of(&tx, &who, &id, &url)
            });
        match made {
            Ok(shown) => {
                tx.commit().map_err(internal)?;
                collect_all(c, &dir, gone)?;
                Ok((StatusCode::CREATED, axum::Json(shown)))
            }
            Err(e) => {
                tx.rollback().map_err(internal)?;
                collect_all(c, &dir, hashes)?;
                Err(e)
            }
        }
    })
    .await
}
