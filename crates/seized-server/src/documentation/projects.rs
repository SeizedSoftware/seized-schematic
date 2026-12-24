//! Project archives in a documentation (CLD-059): the files of one project hold one content,
//! which is in data management and the web viewer as well. The archive here is the backup the
//! other two are made from again.

use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderMap, StatusCode};
use rusqlite::{Connection, OptionalExtension, params};
use seized_core::cloud::{Item, ItemKind, Progress};
use seized_core::cloud_access::{Op, Role};
use seized_core::cloud_accounts::Product;
use serde::{Deserialize, Serialize};

use super::files::{self, Added, add_version, check_folder, readable};
use super::{What, changed, collect_all, details_of, new_id, note, seen_where};
use crate::storage::{self, Incoming, bad, blob, not_found};
use crate::{ApiError, AppState, Caller, internal, now, with};

/// The folder of data management the projects go to.
const FOLDER: &str = "Machine documentation";

const ENDING: &str = ".sschbak";

/// The name of the file that holds project `project`.
pub(crate) fn file_of(project: &str) -> String {
    format!("{project}{ENDING}")
}

/// The project in `incoming` when `name` is that of an archive; refused when it holds none.
pub(crate) async fn named(
    incoming: Incoming,
    name: &str,
) -> Result<(Incoming, Option<String>), ApiError> {
    if !name.to_lowercase().ends_with(ENDING) {
        return Ok((incoming, None));
    }
    tokio::task::spawn_blocking(move || {
        let project = project_in(&incoming.path)?;
        Ok((incoming, Some(project)))
    })
    .await
    .map_err(internal)?
}

/// The name of the project the archive at `path` holds.
pub(crate) fn project_in(path: &std::path::Path) -> Result<String, ApiError> {
    storage::check_database(path)
        .and_then(|()| seized_store::backup::read_info(path).map_err(|e| e.to_string()))
        .map_err(|_| {
            ApiError(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "Only project backups can be stored as projects".into(),
            )
        })
        .and_then(|i| files::file_name(&file_of(&i.project)).map(|_| i.project))
}

/// The content of project `project` in documentations the caller changes: the same project is
/// one, whichever file it was uploaded to. One elsewhere is another, for what the caller does
/// not see is not theirs to change, nor to be told of.
fn shared(c: &Connection, who: &Caller, project: &str) -> Result<Option<String>, ApiError> {
    let docs = seen_where(
        c,
        who,
        "d.id IN (SELECT f.documentation FROM doc_files f JOIN doc_contents k ON k.id = f.content
             WHERE k.project = ?4)",
        &project,
    )?;
    let Some(d) = docs.first() else {
        return Ok(None);
    };
    c.query_row(
        "SELECT k.id FROM doc_contents k JOIN doc_files f ON f.content = k.id
         WHERE f.documentation = ?1 AND k.project = ?2 LIMIT 1",
        params![d.id, project],
        |r| r.get(0),
    )
    .optional()
    .map_err(internal)
}

/// Puts an archive of `project` into a folder: its file. What the project held before in data
/// management goes to `gone`.
pub(crate) fn add(
    c: &Connection,
    who: &Caller,
    id: &str,
    folder: Option<&str>,
    project: &str,
    (sha, size): (&str, u64),
    gone: &mut Vec<String>,
) -> Result<String, ApiError> {
    let content = match shared(c, who, project)? {
        Some(content) => content,
        None => {
            let content = new_id();
            c.execute(
                "INSERT INTO doc_contents (id, organization, project) VALUES (?1, ?2, ?3)",
                params![content, who.organization, project],
            )
            .map_err(internal)?;
            content
        }
    };
    let there = files::list(c, id)?
        .into_iter()
        .find(|f| f.content == content && f.folder.as_deref() == folder);
    let file = match there {
        Some(f) => f.id,
        None => files::place(c, id, folder, &file_of(project), &content)?,
    };
    add_version(c, &who.account.id, &content, sha, size)?;
    gone.append(&mut follow(c, who, &content)?);
    Ok(file)
}

/// The stored project of `content`, unless it was deleted in data management.
fn item_of(c: &Connection, content: &str) -> Result<Option<Item>, ApiError> {
    let id: Option<String> = c
        .query_row(
            "SELECT item FROM doc_contents WHERE id = ?1",
            params![content],
            |r| r.get(0),
        )
        .map_err(internal)?;
    match id {
        Some(id) => storage::stored_item(c, &id),
        None => Ok(None),
    }
}

/// Makes the project in data management what the newest version of `content` is: the hashes of
/// what may have gone. A content that is no project has none.
pub(crate) fn follow(c: &Connection, who: &Caller, content: &str) -> Result<Vec<String>, ApiError> {
    let newest: Option<(String, String, i64, String)> = c
        .query_row(
            "SELECT k.project, v.sha256, v.size, v.author FROM doc_contents k
             JOIN doc_versions v ON v.content = k.id
             WHERE k.id = ?1 AND k.project IS NOT NULL ORDER BY v.number DESC LIMIT 1",
            params![content],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()
        .map_err(internal)?;
    let Some((project, sha, size, author)) = newest else {
        return Ok(Vec::new());
    };
    if let Some(item) = item_of(c, content)? {
        if item.sha256 == sha {
            return Ok(Vec::new());
        }
        c.execute(
            "UPDATE items SET size = ?2, sha256 = ?3, author = ?4, modified = ?5, published = 0
             WHERE id = ?1",
            params![item.id, size, sha, author, now()],
        )
        .map_err(internal)?;
        return Ok(vec![item.sha256]);
    }
    let folder = storage::folder(c, who, None, FOLDER)?;
    let mut name = file_of(&project);
    let mut n = 1;
    while storage::holds(c, &folder, ItemKind::Project, &name)? {
        n += 1;
        name = file_of(&format!("{project} ({n})"));
    }
    let id = new_id();
    c.execute(
        "INSERT INTO items (id, organization, folder, name, kind, size, sha256, author, owner,
         modified) VALUES (?1, ?2, ?3, ?4, 'project', ?5, ?6, ?7, ?7, ?8)",
        params![id, who.organization, folder, name, size, sha, author, now()],
    )
    .and_then(|_| {
        c.execute(
            "UPDATE doc_contents SET item = ?2 WHERE id = ?1",
            params![content, id],
        )
    })
    .map_err(internal)?;
    Ok(Vec::new())
}

/// Forgets those of `contents` that no file holds any more, a project's with what data
/// management and the web viewer have of it: the hashes of the files that may have gone.
pub(crate) fn release(c: &Connection, contents: Vec<String>) -> Result<Vec<String>, ApiError> {
    let mut gone = Vec::new();
    for content in contents {
        let held: bool = c
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM doc_files WHERE content = ?1)
                     OR NOT EXISTS (SELECT 1 FROM doc_contents WHERE id = ?1)",
                params![content],
                |r| r.get(0),
            )
            .map_err(internal)?;
        if held {
            continue;
        }
        let mut versions: Vec<String> = c
            .prepare("SELECT sha256 FROM doc_versions WHERE content = ?1")
            .and_then(|mut q| q.query_map(params![content], |r| r.get(0))?.collect())
            .map_err(internal)?;
        gone.append(&mut versions);
        if let Some(item) = item_of(c, &content)? {
            gone.append(&mut storage::forget_item(c, &item)?);
        }
        c.execute("DELETE FROM doc_contents WHERE id = ?1", params![content])
            .map_err(internal)?;
    }
    Ok(gone)
}

/// A project of data management, and the folder it goes to.
#[derive(Clone, Deserialize)]
pub(crate) struct StoredProject {
    item: String,
    #[serde(default)]
    folder: Option<String>,
}

/// The stored project `p` names, when the caller may copy it: by their role in data management.
fn copyable(
    c: &Connection,
    who: &mut Caller,
    id: &str,
    p: &StoredProject,
) -> Result<Item, ApiError> {
    changed(c, who, id)?;
    check_folder(c, id, p.folder.as_deref())?;
    let (item, _) = who.within(c, Product::DataManagement, |who| {
        storage::checked(c, who, &p.item, Op::Download)
    })?;
    if item.kind != ItemKind::Project || item.format.is_some() {
        return Err(bad("Only current projects go into a documentation"));
    }
    Ok(item)
}

/// `POST /documentations/{id}/projects`: a project from data management, as the desktop program
/// uploads them (CLD-059).
pub(crate) async fn add_stored(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(p): axum::Json<StoredProject>,
) -> Result<axum::Json<Added>, ApiError> {
    let (dir, url) = (s.dir.clone(), s.url.clone());
    let (i, asked) = (id.clone(), p.clone());
    let (item, copy) = with(s.clone(), h.clone(), move |c, mut who| {
        let item = copyable(c, &mut who, &i, &asked)?;
        // Reading a project may leave files beside it, so it is read from a copy.
        let copy = Incoming::new(&dir)?;
        std::fs::copy(blob(&dir, &item.sha256), &copy.path).map_err(internal)?;
        Ok((item, copy))
    })
    .await?;
    let (_, project) = named(copy, ENDING).await?;
    let project = project.ok_or_else(|| bad("Only projects go into a documentation"))?;
    let dir = s.dir.clone();
    with(s, h, move |c, mut who| {
        let tx = c.unchecked_transaction().map_err(internal)?;
        let now = copyable(&tx, &mut who, &id, &p)?;
        if now.sha256 != item.sha256 {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "The project was changed meanwhile: try again".into(),
            ));
        }
        let mut gone = Vec::new();
        let file = add(
            &tx,
            &who,
            &id,
            p.folder.as_deref(),
            &project,
            (&item.sha256, item.size),
            &mut gone,
        )?;
        note(
            &tx,
            &who.account.id,
            &id,
            What::FileAdded,
            &file_of(&project),
        )?;
        let documentation = details_of(&tx, &who, &id, &url)?;
        tx.commit().map_err(internal)?;
        collect_all(c, &dir, gone)?;
        Ok(axum::Json(Added {
            file,
            documentation,
        }))
    })
    .await
}

/// Where the web viewer shows a project, once it is drawn.
#[derive(Serialize)]
pub(crate) struct Opened {
    item: String,
    ready: bool,
    progress: Progress,
}

/// Stored project `item`, when it is in a documentation the caller opens files of: they may have
/// it drawn, whatever they may do in data management.
fn may_draw(c: &Connection, who: &Caller, item: &str) -> Result<Item, ApiError> {
    let docs = seen_where(
        c,
        who,
        "d.id IN (SELECT f.documentation FROM doc_files f JOIN doc_contents k ON k.id = f.content
             WHERE k.item = ?4)",
        &item,
    )?;
    if who.role < Role::User || docs.is_empty() {
        return Err(not_found("No such project or file"));
    }
    crate::viewer::must_add(c, who)?;
    storage::stored_item(c, item)?.ok_or_else(|| not_found("No such project or file"))
}

/// The stored project of file `f`, made again when it was deleted in data management.
fn restored(c: &Connection, who: &Caller, id: &str, f: &str) -> Result<Item, ApiError> {
    let f = readable(c, who, id, f)?;
    if !f.project {
        return Err(bad("Only projects open in the web viewer"));
    }
    match item_of(c, &f.content)? {
        Some(item) => {
            // Data management has a newer one: this is the backup of it.
            add_version(c, &item.author, &f.content, &item.sha256, item.size)?;
            Ok(item)
        }
        None => {
            follow(c, who, &f.content)?;
            item_of(c, &f.content)?.ok_or_else(|| not_found("No such project or file"))
        }
    }
}

/// `POST /documentations/{id}/files/{file}/open`: the project for the web viewer, published when
/// it is opened first (CLD-059). Asked again while it is drawn.
pub(crate) async fn open(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((id, f)): UrlPath<(String, String)>,
) -> Result<axum::Json<Opened>, ApiError> {
    let item = with(s.clone(), h.clone(), move |c, who| {
        let tx = c.unchecked_transaction().map_err(internal)?;
        let item = restored(&tx, &who, &id, &f)?;
        tx.commit().map_err(internal)?;
        Ok(item)
    })
    .await?;
    let ready = item.viewer && item.published;
    let mut progress = s.program.progress(&storage::publishing(&item.id));
    if !ready && progress != Progress::Running {
        storage::begin_publishing(&s, &h, &item.id, may_draw).await?;
        progress = Progress::Running;
    }
    Ok(axum::Json(Opened {
        item: item.id,
        ready,
        progress,
    }))
}
