//! Whole files kept on the server in revisions (ADR-0149, ADR-0289): parts databases and
//! configurator models. A change names the revision it is based on and is refused when the file
//! has moved on, so nobody overwrites what they have not seen.

use std::path::Path;

use axum::body::Body;
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use rusqlite::{Connection, OptionalExtension, params};
use seized_core::cloud::{NewRevisionedFile, RevisionedFile};
use seized_core::cloud_access::{Op, role_allows};
use serde::Deserialize;

use crate::storage::{
    Incoming, Received, bad, blob, check_name, collect, hash_file, not_found, receive, send_blob,
};
use crate::{ApiError, AppState, Caller, forbidden, internal, now, with};

/// One kind of file: its table (of the columns [`schema`] gives it) and its words.
pub(crate) struct Kind {
    pub(crate) table: &'static str,
    /// Its name in messages.
    pub(crate) label: &'static str,
    /// What a caller without the right is refused.
    pub(crate) change: &'static str,
    pub(crate) extension: &'static str,
    /// Makes an empty file of a name.
    pub(crate) make: fn(&Path, &str) -> seized_store::Result<()>,
    /// Whether a file received is one.
    pub(crate) check: fn(&Path) -> seized_store::Result<()>,
}

/// The table of `kind`.
pub(crate) fn schema(kind: &Kind) -> String {
    format!(
        "CREATE TABLE IF NOT EXISTS {} (
            id TEXT PRIMARY KEY, organization TEXT NOT NULL REFERENCES organizations(id),
            name TEXT NOT NULL, description TEXT NOT NULL, revision INTEGER NOT NULL,
            size INTEGER NOT NULL, sha256 TEXT NOT NULL, modified INTEGER NOT NULL,
            author TEXT NOT NULL REFERENCES accounts(id),
            UNIQUE (organization, name));",
        kind.table
    )
}

const COLUMNS: &str = "id, name, description, revision, size, sha256, modified, author";

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<RevisionedFile> {
    Ok(RevisionedFile {
        id: r.get(0)?,
        name: r.get(1)?,
        description: r.get(2)?,
        revision: r.get(3)?,
        size: u64::try_from(r.get::<_, i64>(4)?).unwrap_or(0),
        sha256: r.get(5)?,
        modified: r.get(6)?,
        author: r.get(7)?,
    })
}

/// File `id` of the caller's organization.
pub(crate) fn find(
    c: &Connection,
    kind: &Kind,
    who: &Caller,
    id: &str,
) -> Result<RevisionedFile, ApiError> {
    c.query_row(
        &format!(
            "SELECT {COLUMNS} FROM {} WHERE id = ?1 AND organization = ?2",
            kind.table
        ),
        params![id, who.organization],
        row,
    )
    .optional()
    .map_err(internal)?
    .ok_or_else(|| not_found(&format!("No such {}", kind.label)))
}

pub(crate) fn may_change(kind: &Kind, who: &Caller) -> Result<(), ApiError> {
    if role_allows(who.role, Op::Upload) {
        Ok(())
    } else {
        Err(forbidden(kind.change))
    }
}

pub(crate) fn conflict(kind: &Kind, current: i64) -> ApiError {
    ApiError(
        StatusCode::CONFLICT,
        // Written out, so that the pages have it in German; clients look for MOVED_ON.
        format!(
            "The {} changed meanwhile: it is at revision {current}",
            kind.label
        ),
    )
}

/// Records `file` as the next revision of `db`, which must still be at `base`.
pub(crate) fn next_revision(
    c: &Connection,
    kind: &Kind,
    dir: &Path,
    who: &Caller,
    db: &RevisionedFile,
    base: i64,
    file: Received,
) -> Result<RevisionedFile, ApiError> {
    let Received {
        incoming,
        sha,
        size,
    } = file;
    may_change(kind, who)?;
    let current = find(c, kind, who, &db.id)?;
    if current.revision != base {
        return Err(conflict(kind, current.revision));
    }
    incoming.store(dir, &sha)?;
    c.execute(
        &format!(
            "UPDATE {} SET revision = revision + 1, size = ?2, sha256 = ?3,
             modified = ?4, author = ?5 WHERE id = ?1",
            kind.table
        ),
        params![db.id, size as i64, sha, now(), who.account.id],
    )
    .map_err(internal)?;
    collect(c, dir, &current.sha256)?;
    find(c, kind, who, &db.id)
}

pub(crate) async fn list(
    kind: &'static Kind,
    s: AppState,
    h: HeaderMap,
) -> Result<axum::Json<Vec<RevisionedFile>>, ApiError> {
    with(s, h, move |c, who| {
        let mut q = c
            .prepare(&format!(
                "SELECT {COLUMNS} FROM {} WHERE organization = ?1 ORDER BY name",
                kind.table
            ))
            .map_err(internal)?;
        q.query_map(params![who.organization], row)
            .map_err(internal)?
            .collect::<Result<Vec<_>, _>>()
            .map(axum::Json)
            .map_err(internal)
    })
    .await
}

/// `POST`: an empty file, made on the server.
pub(crate) async fn create(
    kind: &'static Kind,
    s: AppState,
    h: HeaderMap,
    n: NewRevisionedFile,
) -> Result<(StatusCode, axum::Json<RevisionedFile>), ApiError> {
    let dir = s.dir.clone();
    let name = check_name(&n.name)?.to_string();
    with(s.clone(), h.clone(), move |_, who| may_change(kind, &who)).await?;
    let d = dir.clone();
    let db_name = name.clone();
    let (incoming, sha, size) = tokio::task::spawn_blocking(move || {
        let incoming = Incoming::new(&d)?;
        (kind.make)(&incoming.path, &db_name).map_err(internal)?;
        let (sha, size) = hash_file(&incoming.path)?;
        Ok::<_, ApiError>((incoming, sha, size))
    })
    .await
    .map_err(internal)??;
    with(s, h, move |c, who| {
        may_change(kind, &who)?;
        let taken: i64 = c
            .query_row(
                &format!(
                    "SELECT COUNT(*) FROM {} WHERE organization = ?1 AND name = ?2",
                    kind.table
                ),
                params![who.organization, name],
                |r| r.get(0),
            )
            .map_err(internal)?;
        if taken > 0 {
            return Err(ApiError(
                StatusCode::CONFLICT,
                format!("A {} {name} exists", kind.label),
            ));
        }
        incoming.store(&dir, &sha)?;
        let id = uuid::Uuid::new_v4().to_string();
        c.execute(
            &format!(
                "INSERT INTO {} (id, organization, name, description, revision, size,
                 sha256, modified, author) VALUES (?1, ?2, ?3, ?4, 1, ?5, ?6, ?7, ?8)",
                kind.table
            ),
            params![
                id,
                who.organization,
                name,
                n.description.trim(),
                size as i64,
                sha,
                now(),
                who.account.id
            ],
        )
        .map_err(internal)?;
        Ok((StatusCode::CREATED, axum::Json(find(c, kind, &who, &id)?)))
    })
    .await
}

#[derive(Debug, Deserialize)]
pub(crate) struct Revision {
    revision: Option<i64>,
    base: Option<i64>,
}

/// `GET …/{id}/content?revision=N`: the file at revision N; 409 when it
/// has moved on, so the file and its revision always agree.
pub(crate) async fn download(
    kind: &'static Kind,
    s: AppState,
    h: HeaderMap,
    id: String,
    q: Revision,
) -> Result<Response, ApiError> {
    let dir = s.dir.clone();
    let (file, db) = with(s, h, move |c, who| {
        let db = find(c, kind, &who, &id)?;
        if q.revision.is_some_and(|r| r != db.revision) {
            return Err(conflict(kind, db.revision));
        }
        let f = std::fs::File::open(blob(&dir, &db.sha256)).map_err(internal)?;
        Ok((f, db))
    })
    .await?;
    Ok(send_blob(
        file,
        db.size,
        &format!("{}.{}", db.name, kind.extension),
        false,
    ))
}

/// `PUT …/{id}/content?base=N`: a local file as the next revision; 409 when it is no longer at revision N.
pub(crate) async fn upload(
    kind: &'static Kind,
    s: AppState,
    h: HeaderMap,
    id: String,
    q: Revision,
    body: Body,
) -> Result<axum::Json<RevisionedFile>, ApiError> {
    let base = q
        .base
        .ok_or_else(|| bad("Name the revision the upload is based on"))?;
    let i = id.clone();
    let db = with(s.clone(), h.clone(), move |c, who| {
        may_change(kind, &who)?;
        let db = find(c, kind, &who, &i)?;
        if db.revision != base {
            return Err(conflict(kind, db.revision));
        }
        Ok(db)
    })
    .await?;
    let (incoming, sha, size) = receive(&s, &h, body).await?;
    let path = incoming.path.clone();
    tokio::task::spawn_blocking(move || {
        crate::storage::check_database(&path)?;
        (kind.check)(&path).map_err(|e| e.to_string())
    })
    .await
    .map_err(internal)?
    .map_err(|_| {
        ApiError(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            format!("The file is no {}", kind.label),
        )
    })?;
    let dir = s.dir.clone();
    with(s, h, move |c, who| {
        next_revision(
            c,
            kind,
            &dir,
            &who,
            &db,
            base,
            Received {
                incoming,
                sha,
                size,
            },
        )
        .map(axum::Json)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clients_recognize_the_refusal_of_an_older_revision() {
        let ApiError(_, text) = conflict(&crate::parts::FILES, 7);
        assert!(text.contains(seized_core::cloud::MOVED_ON), "{text}");
    }
}
