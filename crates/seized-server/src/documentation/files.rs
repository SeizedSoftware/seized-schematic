//! Folders and files of a documentation, their versions and comments (CLD-053, CLD-058).

use std::collections::BTreeMap;

use axum::body::Body;
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use rusqlite::{Connection, OptionalExtension, params};
use seized_core::cloud_access::Role;
use serde::{Deserialize, Serialize};

use super::{
    Details, MOST, Tree, What, at_most, change, changed, collect_all, details_of, new_id, note,
    projects, seen,
};
use crate::storage::{Received, bad, blob, check_name, not_found, receive, send_stored};
use crate::{ApiError, AppState, Caller, forbidden, internal, now, with};

/// The endings of the files a documentation takes (CLD-058).
const ENDINGS: [&str; 26] = [
    "xls", "xlsx", "doc", "docx", "txt", "jpg", "jpeg", "png", "gif", "bmp", "svg", "ppt", "pptx",
    "pdf", "zip", "sschbak", "aml", "aasx", "xml", "dwg", "dsf", "dxf", "msg", "sql", "csv", "md",
];

#[derive(Serialize)]
pub(crate) struct Folder {
    pub(crate) id: String,
    pub(crate) parent: Option<String>,
    pub(crate) name: String,
}

/// A file as it is listed: with its newest version.
#[derive(Serialize)]
pub(crate) struct File {
    pub(crate) id: String,
    pub(crate) folder: Option<String>,
    pub(crate) name: String,
    pub(crate) size: i64,
    pub(crate) modified: i64,
    pub(crate) version: i64,
    /// It is a project, which the web viewer shows.
    pub(crate) project: bool,
    /// How many files hold the same project, this one among them (CLD-059).
    pub(crate) copies: i64,
    #[serde(skip)]
    pub(crate) content: String,
    #[serde(skip)]
    pub(crate) sha: String,
}

pub(crate) fn folders(c: &Connection, id: &str) -> Result<Vec<Folder>, ApiError> {
    c.prepare(
        "SELECT id, parent, name FROM doc_folders WHERE documentation = ?1
         ORDER BY name COLLATE NOCASE",
    )
    .and_then(|mut q| {
        q.query_map(params![id], |r| {
            Ok(Folder {
                id: r.get(0)?,
                parent: r.get(1)?,
                name: r.get(2)?,
            })
        })?
        .collect()
    })
    .map_err(internal)
}

pub(crate) fn list(c: &Connection, id: &str) -> Result<Vec<File>, ApiError> {
    c.prepare(
        "SELECT f.id, f.folder, f.name, v.size, v.created, v.number, k.project IS NOT NULL,
                (SELECT COUNT(*) FROM doc_files o WHERE o.content = f.content), f.content,
                v.sha256
         FROM doc_files f JOIN doc_contents k ON k.id = f.content
         JOIN doc_versions v ON v.content = f.content AND v.number =
             (SELECT MAX(number) FROM doc_versions m WHERE m.content = f.content)
         WHERE f.documentation = ?1 ORDER BY f.name COLLATE NOCASE",
    )
    .and_then(|mut q| {
        q.query_map(params![id], |r| {
            Ok(File {
                id: r.get(0)?,
                folder: r.get(1)?,
                name: r.get(2)?,
                size: r.get(3)?,
                modified: r.get(4)?,
                version: r.get(5)?,
                project: r.get(6)?,
                copies: r.get(7)?,
                content: r.get(8)?,
                sha: r.get(9)?,
            })
        })?
        .collect()
    })
    .map_err(internal)
}

/// The contents of the files `of` finds with `value`.
pub(crate) fn contents(c: &Connection, of: &str, value: &str) -> Result<Vec<String>, ApiError> {
    c.prepare(&format!(
        "SELECT DISTINCT content FROM doc_files WHERE {of}"
    ))
    .and_then(|mut q| q.query_map(params![value], |r| r.get(0))?.collect())
    .map_err(internal)
}

/// File `file` of documentation `id`.
pub(crate) fn file(c: &Connection, id: &str, file: &str) -> Result<File, ApiError> {
    list(c, id)?
        .into_iter()
        .find(|f| f.id == file)
        .ok_or_else(|| not_found("No such file"))
}

/// Refuses a folder that is not one of documentation `id`: files stay where they belong.
pub(crate) fn check_folder(c: &Connection, id: &str, folder: Option<&str>) -> Result<(), ApiError> {
    let Some(folder) = folder else {
        return Ok(());
    };
    let of: Option<String> = c
        .query_row(
            "SELECT documentation FROM doc_folders WHERE id = ?1",
            params![folder],
            |r| r.get(0),
        )
        .optional()
        .map_err(internal)?;
    if of.as_deref() == Some(id) {
        Ok(())
    } else {
        Err(bad("There is no such folder in this documentation"))
    }
}

/// Adds folder `name`; one of the name there is refused.
pub(crate) fn add_folder(
    c: &Connection,
    id: &str,
    parent: Option<&str>,
    name: &str,
) -> Result<String, ApiError> {
    check_folder(c, id, parent)?;
    let name = free_folder(c, id, parent, name, None)?;
    at_most(
        c,
        "SELECT COUNT(*) FROM doc_folders WHERE documentation = ?1",
        id,
        MOST,
    )?;
    let new = new_id();
    c.execute(
        "INSERT INTO doc_folders (id, documentation, parent, name) VALUES (?1, ?2, ?3, ?4)",
        params![new, id, parent, name],
    )
    .map_err(internal)?;
    Ok(new)
}

fn free_folder(
    c: &Connection,
    id: &str,
    parent: Option<&str>,
    name: &str,
    but: Option<&str>,
) -> Result<String, ApiError> {
    let name = check_name(name)?;
    let taken = folders(c, id)?.into_iter().any(|f| {
        f.parent.as_deref() == parent
            && f.name.to_lowercase() == name.to_lowercase()
            && Some(&*f.id) != but
    });
    if taken {
        return Err(ApiError(
            StatusCode::CONFLICT,
            format!("There is a folder {name} already"),
        ));
    }
    Ok(name.to_string())
}

/// Adds `folders` with those in them below `parent`.
pub(crate) fn add_tree(
    c: &Connection,
    id: &str,
    parent: Option<&str>,
    folders: &[Tree],
) -> Result<(), ApiError> {
    for f in folders {
        let new = add_folder(c, id, parent, &f.name)?;
        add_tree(c, id, Some(&new), &f.folders)?;
    }
    Ok(())
}

#[derive(Deserialize)]
pub(crate) struct NewFolder {
    name: String,
    #[serde(default)]
    parent: Option<String>,
}

/// `POST /documentations/{id}/folders`.
pub(crate) async fn create_folder(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(n): axum::Json<NewFolder>,
) -> Result<axum::Json<Details>, ApiError> {
    change(s, h, id, move |c, who, d| {
        add_folder(c, &d.id, n.parent.as_deref(), &n.name)?;
        note(c, &who.account.id, &d.id, What::FolderAdded, n.name.trim())?;
        Ok(Vec::new())
    })
    .await
}

/// Folder `folder` and those in it.
fn below(c: &Connection, id: &str, folder: &str) -> Result<Vec<Folder>, ApiError> {
    let mut rest = folders(c, id)?;
    let at = rest
        .iter()
        .position(|f| f.id == folder)
        .ok_or_else(|| not_found("No such folder"))?;
    let mut out = vec![rest.swap_remove(at)];
    let mut i = 0;
    while i < out.len() {
        let of = Some(out[i].id.clone());
        let (more, others) = rest.into_iter().partition(|f| f.parent == of);
        out.extend::<Vec<_>>(more);
        rest = others;
        i += 1;
    }
    Ok(out)
}

/// `PUT /documentations/{id}/folders/{folder}`: its name and the folder it is in.
pub(crate) async fn change_folder(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((id, folder)): UrlPath<(String, String)>,
    axum::Json(n): axum::Json<NewFolder>,
) -> Result<axum::Json<Details>, ApiError> {
    change(s, h, id, move |c, who, d| {
        let own = below(c, &d.id, &folder)?;
        let parent = n.parent.as_deref();
        check_folder(c, &d.id, parent)?;
        if own.iter().any(|f| Some(&*f.id) == parent) {
            return Err(bad("A folder does not go into itself"));
        }
        let name = free_folder(c, &d.id, parent, &n.name, Some(&folder))?;
        c.execute(
            "UPDATE doc_folders SET name = ?2, parent = ?3 WHERE id = ?1",
            params![folder, name, parent],
        )
        .map_err(internal)?;
        note(c, &who.account.id, &d.id, What::FolderChanged, &name)?;
        Ok(Vec::new())
    })
    .await
}

/// `DELETE /documentations/{id}/folders/{folder}`: with all in it.
pub(crate) async fn delete_folder(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((id, folder)): UrlPath<(String, String)>,
) -> Result<axum::Json<Details>, ApiError> {
    change(s, h, id, move |c, who, d| {
        let own = below(c, &d.id, &folder)?;
        let mut held = Vec::new();
        for f in &own {
            held.append(&mut contents(c, "folder = ?1", &f.id)?);
        }
        c.execute("DELETE FROM doc_folders WHERE id = ?1", params![folder])
            .map_err(internal)?;
        note(c, &who.account.id, &d.id, What::FolderDeleted, &own[0].name)?;
        projects::release(c, held)
    })
    .await
}

/// A checked file name with an ending a documentation takes.
pub(crate) fn file_name(name: &str) -> Result<String, ApiError> {
    let name = check_name(name)?;
    let taken = name
        .rsplit_once('.')
        .is_some_and(|(stem, e)| !stem.is_empty() && ENDINGS.contains(&&*e.to_lowercase()));
    if !taken {
        return Err(ApiError(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            format!("A documentation takes no files like {name}"),
        ));
    }
    Ok(name.to_string())
}

/// Adds file `name` with `content` to a folder; one of the name there is refused.
pub(crate) fn place(
    c: &Connection,
    id: &str,
    folder: Option<&str>,
    name: &str,
    content: &str,
) -> Result<String, ApiError> {
    if list(c, id)?
        .iter()
        .any(|f| f.folder.as_deref() == folder && f.name.to_lowercase() == name.to_lowercase())
    {
        return Err(ApiError(
            StatusCode::CONFLICT,
            format!("{name} is there already: add a version to it"),
        ));
    }
    at_most(
        c,
        "SELECT COUNT(*) FROM doc_files WHERE documentation = ?1",
        id,
        MOST,
    )?;
    let new = new_id();
    c.execute(
        "INSERT INTO doc_files (id, documentation, folder, name, content)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![new, id, folder, name, content],
    )
    .map_err(internal)?;
    Ok(new)
}

/// Adds `sha` as the next version of `content`, unless it is what the newest one holds.
pub(crate) fn add_version(
    c: &Connection,
    author: &str,
    content: &str,
    sha: &str,
    size: u64,
) -> Result<(), ApiError> {
    let last: Option<(i64, String)> = c
        .query_row(
            "SELECT number, sha256 FROM doc_versions WHERE content = ?1
             ORDER BY number DESC LIMIT 1",
            params![content],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(internal)?;
    let number = match last {
        Some((_, s)) if s == sha => return Ok(()),
        Some((n, _)) if n >= MOST => return Err(bad("The file has too many versions")),
        Some((n, _)) => n + 1,
        None => 1,
    };
    c.execute(
        "INSERT INTO doc_versions (content, number, sha256, size, author, created)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![content, number, sha, size as i64, author, now()],
    )
    .map(drop)
    .map_err(internal)
}

/// Adds a file that is no project: its id.
pub(crate) fn add_file(
    c: &Connection,
    who: &Caller,
    id: &str,
    folder: Option<&str>,
    name: &str,
    (sha, size): (&str, u64),
) -> Result<String, ApiError> {
    let content = new_id();
    c.execute(
        "INSERT INTO doc_contents (id, organization) VALUES (?1, ?2)",
        params![content, who.organization],
    )
    .map_err(internal)?;
    let file = place(c, id, folder, name, &content)?;
    add_version(c, &who.account.id, &content, sha, size)?;
    Ok(file)
}

/// Where an uploaded file goes.
#[derive(Clone, Deserialize)]
pub(crate) struct Target {
    name: String,
    #[serde(default)]
    folder: Option<String>,
}

/// Which file was added, with the documentation it is in now.
#[derive(Serialize)]
pub(crate) struct Added {
    pub(crate) file: String,
    pub(crate) documentation: Details,
}

/// `PUT /documentations/{id}/files?name=N&folder=F`: a new file (CLD-058). A project's name is
/// the one in its archive (CLD-059).
pub(crate) async fn upload(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    Query(t): Query<Target>,
    body: Body,
) -> Result<(StatusCode, axum::Json<Added>), ApiError> {
    let name = file_name(&t.name)?;
    let may = {
        let (id, folder) = (id.clone(), t.folder.clone());
        move |c: &Connection, who: &Caller| -> Result<(), ApiError> {
            changed(c, who, &id)?;
            check_folder(c, &id, folder.as_deref())
        }
    };
    let again = may.clone();
    with(s.clone(), h.clone(), move |c, who| may(c, &who)).await?;
    let (incoming, sha, size) = receive(&s, &h, body).await?;
    let (incoming, project) = projects::named(incoming, &name).await?;
    let (dir, url) = (s.dir.clone(), s.url.clone());
    with(s, h, move |c, who| {
        let tx = c.unchecked_transaction().map_err(internal)?;
        again(&tx, &who)?;
        let folder = t.folder.as_deref();
        let mut gone = Vec::new();
        let (file, name) = match project {
            Some(p) => {
                let file = projects::add(&tx, &who, &id, folder, &p, (&sha, size), &mut gone)?;
                (file, projects::file_of(&p))
            }
            None => (add_file(&tx, &who, &id, folder, &name, (&sha, size))?, name),
        };
        note(&tx, &who.account.id, &id, What::FileAdded, &name)?;
        let documentation = details_of(&tx, &who, &id, &url)?;
        // Last: what was refused above leaves no file behind.
        incoming.store(&dir, &sha)?;
        tx.commit().map_err(internal)?;
        collect_all(c, &dir, gone)?;
        Ok((
            StatusCode::CREATED,
            axum::Json(Added {
                file,
                documentation,
            }),
        ))
    })
    .await
}

/// `PUT /documentations/{id}/files/{file}/versions`: a new version, of a project only one of
/// the same project.
pub(crate) async fn upload_version(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((id, f)): UrlPath<(String, String)>,
    body: Body,
) -> Result<axum::Json<Details>, ApiError> {
    let (i, asked) = (id.clone(), f.clone());
    let name = with(s.clone(), h.clone(), move |c, who| {
        changed(c, &who, &i)?;
        file(c, &i, &asked).map(|f| f.name)
    })
    .await?;
    let (incoming, sha, size) = receive(&s, &h, body).await?;
    let (incoming, project) = projects::named(incoming, &name).await?;
    let dir = s.dir.clone();
    change(s, h, id, move |c, who, d| {
        let f = file(c, &d.id, &f)?;
        if project.is_some_and(|p| projects::file_of(&p) != f.name) {
            return Err(bad(format!("This is another project than {}", f.name)));
        }
        let received = Received {
            incoming,
            sha,
            size,
        };
        received.incoming.store(&dir, &received.sha)?;
        add_version(c, &who.account.id, &f.content, &received.sha, size)?;
        note(c, &who.account.id, &d.id, What::VersionAdded, &f.name)?;
        projects::follow(c, who, &f.content)
    })
    .await
}

/// `PUT /documentations/{id}/files/{file}`: into another folder of the documentation.
pub(crate) async fn move_file(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((id, f)): UrlPath<(String, String)>,
    axum::Json(folder): axum::Json<Option<String>>,
) -> Result<axum::Json<Details>, ApiError> {
    change(s, h, id, move |c, who, d| {
        let f = file(c, &d.id, &f)?;
        check_folder(c, &d.id, folder.as_deref())?;
        let taken = list(c, &d.id)?.iter().any(|o| {
            o.id != f.id && o.folder == folder && o.name.to_lowercase() == f.name.to_lowercase()
        });
        if taken {
            return Err(ApiError(
                StatusCode::CONFLICT,
                format!("The folder already holds {}", f.name),
            ));
        }
        c.execute(
            "UPDATE doc_files SET folder = ?2 WHERE id = ?1",
            params![f.id, folder],
        )
        .map_err(internal)?;
        note(c, &who.account.id, &d.id, What::FileMoved, &f.name)?;
        Ok(Vec::new())
    })
    .await
}

/// `DELETE /documentations/{id}/files/{file}`: with its versions; a project no other file holds
/// goes from data management and the web viewer as well (CLD-059).
pub(crate) async fn delete_file(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((id, f)): UrlPath<(String, String)>,
) -> Result<axum::Json<Details>, ApiError> {
    change(s, h, id, move |c, who, d| {
        let f = file(c, &d.id, &f)?;
        c.execute("DELETE FROM doc_files WHERE id = ?1", params![f.id])
            .map_err(internal)?;
        note(c, &who.account.id, &d.id, What::FileDeleted, &f.name)?;
        projects::release(c, vec![f.content])
    })
    .await
}

#[derive(Serialize)]
struct Version {
    number: i64,
    size: i64,
    author: String,
    created: i64,
}

#[derive(Serialize)]
struct Comment {
    author: String,
    at: i64,
    text: String,
}

/// The versions of a file, the newest first, and what was said about it.
#[derive(Serialize)]
pub(crate) struct History {
    versions: Vec<Version>,
    comments: Vec<Comment>,
    /// The other documentations the caller sees that hold the same project (CLD-059).
    also_in: Vec<String>,
}

/// Files are for users and better (CLD-051).
pub(crate) fn must_read(who: &Caller) -> Result<(), ApiError> {
    if who.role < Role::User {
        return Err(forbidden("open files"));
    }
    Ok(())
}

/// File `f` of documentation `id`, for somebody who may open it.
pub(crate) fn readable(c: &Connection, who: &Caller, id: &str, f: &str) -> Result<File, ApiError> {
    must_read(who)?;
    seen(c, who, id)?;
    file(c, id, f)
}

fn history_of(c: &Connection, who: &Caller, id: &str, f: &File) -> Result<History, ApiError> {
    let versions = c
        .prepare(
            "SELECT v.number, v.size, a.name, v.created FROM doc_versions v
             JOIN accounts a ON a.id = v.author WHERE v.content = ?1 ORDER BY v.number DESC",
        )
        .and_then(|mut q| {
            q.query_map(params![f.content], |r| {
                Ok(Version {
                    number: r.get(0)?,
                    size: r.get(1)?,
                    author: r.get(2)?,
                    created: r.get(3)?,
                })
            })?
            .collect()
        })
        .map_err(internal)?;
    let comments = c
        .prepare(
            "SELECT a.name, m.at, m.text FROM doc_comments m JOIN accounts a ON a.id = m.author
             WHERE m.file = ?1 ORDER BY m.id",
        )
        .and_then(|mut q| {
            q.query_map(params![f.id], |r| {
                Ok(Comment {
                    author: r.get(0)?,
                    at: r.get(1)?,
                    text: r.get(2)?,
                })
            })?
            .collect()
        })
        .map_err(internal)?;
    let also_in = super::seen_where(
        c,
        who,
        "d.id IN (SELECT documentation FROM doc_files WHERE content = ?4)",
        &f.content,
    )?
    .into_iter()
    .filter(|d| d.id != id)
    .map(|d| d.name)
    .collect();
    Ok(History {
        versions,
        comments,
        also_in,
    })
}

/// `GET /documentations/{id}/files/{file}`: its versions and comments (CLD-058).
pub(crate) async fn history(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((id, f)): UrlPath<(String, String)>,
) -> Result<axum::Json<History>, ApiError> {
    with(s, h, move |c, who| {
        let f = readable(c, &who, &id, &f)?;
        history_of(c, &who, &id, &f).map(axum::Json)
    })
    .await
}

/// `POST /documentations/{id}/files/{file}/comments`.
pub(crate) async fn comment(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((id, f)): UrlPath<(String, String)>,
    axum::Json(text): axum::Json<String>,
) -> Result<axum::Json<History>, ApiError> {
    with(s, h, move |c, who| {
        changed(c, &who, &id)?;
        let f = file(c, &id, &f)?;
        let text = text.trim();
        if text.is_empty() || text.chars().count() > 10_000 {
            return Err(bad("A comment has 1 to 10000 characters"));
        }
        at_most(
            c,
            "SELECT COUNT(*) FROM doc_comments WHERE file = ?1",
            &f.id,
            MOST,
        )?;
        c.execute(
            "INSERT INTO doc_comments (file, author, at, text) VALUES (?1, ?2, ?3, ?4)",
            params![f.id, who.account.id, now(), text],
        )
        .map_err(internal)?;
        note(c, &who.account.id, &id, What::Commented, &f.name)?;
        history_of(c, &who, &id, &f).map(axum::Json)
    })
    .await
}

/// `GET /documentations/{id}/files/{file}/versions/{number}`: its content, shown by a browser
/// where it can.
pub(crate) async fn content(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((id, f, number)): UrlPath<(String, String, i64)>,
) -> Result<Response, ApiError> {
    let dir = s.dir.clone();
    with(s, h, move |c, who| {
        let f = readable(c, &who, &id, &f)?;
        let (sha, size): (String, i64) = c
            .query_row(
                "SELECT sha256, size FROM doc_versions WHERE content = ?1 AND number = ?2",
                params![f.content, number],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(internal)?
            .ok_or_else(|| not_found("No such version"))?;
        // Opened under the lock, so that deleting it meanwhile cannot take it away first.
        let content = std::fs::File::open(blob(&dir, &sha)).map_err(internal)?;
        Ok(send_stored(content, size as u64, &f.name))
    })
    .await
}

/// `DELETE /documentations/{id}/files/{file}/versions/{number}`: all but the last one.
pub(crate) async fn delete_version(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((id, f, number)): UrlPath<(String, String, i64)>,
) -> Result<axum::Json<Details>, ApiError> {
    change(s, h, id, move |c, who, d| {
        let f = file(c, &d.id, &f)?;
        let all: BTreeMap<i64, String> = c
            .prepare("SELECT number, sha256 FROM doc_versions WHERE content = ?1")
            .and_then(|mut q| {
                q.query_map(params![f.content], |r| Ok((r.get(0)?, r.get(1)?)))?
                    .collect()
            })
            .map_err(internal)?;
        let sha = all
            .get(&number)
            .ok_or_else(|| not_found("No such version"))?;
        if all.len() < 2 {
            return Err(bad("The only version goes with its file"));
        }
        c.execute(
            "DELETE FROM doc_versions WHERE content = ?1 AND number = ?2",
            params![f.content, number],
        )
        .map_err(internal)?;
        note(c, &who.account.id, &d.id, What::VersionDeleted, &f.name)?;
        let mut gone = vec![sha.clone()];
        gone.append(&mut projects::follow(c, who, &f.content)?);
        Ok(gone)
    })
    .await
}
