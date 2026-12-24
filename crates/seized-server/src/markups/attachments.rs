//! The files attached to red-linings (T14.31; spec CLD-078): they belong to a red-lining and go
//! with it, or once none of its elements names them.

use std::path::Path;

use axum::body::Body;
use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use rusqlite::{Connection, OptionalExtension, params};
use seized_core::markup::{self, Attachment, Redlining, Shape};

use super::{project, redlining};
use crate::storage::{bad, blob, check_name, collect, not_found, receive_up_to, send_stored};
use crate::{ApiError, AppState, Caller, forbidden, internal, with};

pub(super) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS viewer_attachments (
    id TEXT PRIMARY KEY,
    markup TEXT NOT NULL REFERENCES viewer_markups(id) ON DELETE CASCADE,
    name TEXT NOT NULL, sha256 TEXT NOT NULL, size INTEGER NOT NULL);
";

/// The largest attachment, in bytes.
const MOST: u64 = 100 << 20;

/// Attachments a red-lining may have.
const AT_MOST: i64 = 50;

/// The hashes of what is attached to the markups the condition `of` (on `m`, the markup) finds.
pub(crate) fn files(
    c: &Connection,
    of: &str,
    values: &[&dyn rusqlite::ToSql],
) -> Result<Vec<String>, ApiError> {
    c.prepare(&format!(
        "SELECT a.sha256 FROM viewer_attachments a JOIN viewer_markups m ON m.id = a.markup
         WHERE {of}"
    ))
    .and_then(|mut q| q.query_map(values, |r| r.get(0))?.collect())
    .map_err(internal)
}

/// Whether the elements of `r` name only what is attached to it.
pub(super) fn check(c: &Connection, r: &Redlining) -> Result<(), ApiError> {
    for e in &r.elements {
        let Some(id) = &e.attachment else {
            continue;
        };
        if e.shape != Shape::Attachment || find(c, &r.id, id)?.is_none() {
            return Err(bad("An element names a file that is not attached"));
        }
    }
    Ok(())
}

/// Removes what is attached to `r` and no element names any more.
pub(super) fn tidy(c: &Connection, dir: &Path, r: &Redlining) -> Result<(), ApiError> {
    let all: Vec<(String, String)> = c
        .prepare("SELECT id, sha256 FROM viewer_attachments WHERE markup = ?1")
        .and_then(|mut q| {
            q.query_map(params![r.id], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect()
        })
        .map_err(internal)?;
    for (id, sha) in all {
        if r.elements
            .iter()
            .any(|e| e.attachment.as_ref() == Some(&id))
        {
            continue;
        }
        c.execute("DELETE FROM viewer_attachments WHERE id = ?1", params![id])
            .map_err(internal)?;
        collect(c, dir, &sha)?;
    }
    Ok(())
}

fn find(c: &Connection, markup: &str, id: &str) -> Result<Option<(Attachment, String)>, ApiError> {
    c.query_row(
        "SELECT name, size, sha256 FROM viewer_attachments WHERE markup = ?1 AND id = ?2",
        params![markup, id],
        |r| {
            let file = Attachment {
                id: id.to_string(),
                name: r.get(0)?,
                size: r.get::<_, i64>(1)? as u64,
            };
            Ok((file, r.get(2)?))
        },
    )
    .optional()
    .map_err(internal)
}

/// Red-lining `mid`, when the caller may attach something to it.
fn may_attach(
    c: &Connection,
    who: &Caller,
    (id, number, mid): &(String, i64, String),
) -> Result<Redlining, ApiError> {
    let p = project(c, who, id, Some(*number))?;
    let r = redlining(c, &p, *number, mid)?;
    let v = p.viewer(who);
    if !markup::sees_redlining(&v, &r) {
        return Err(not_found("No such red-lining"));
    }
    if !markup::may_edit(&v, &r) {
        return Err(forbidden(
            "change this red-lining: only its creator, in Draft",
        ));
    }
    let count: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM viewer_attachments WHERE markup = ?1",
            params![r.id],
            |r| r.get(0),
        )
        .map_err(internal)?;
    if count >= AT_MOST {
        return Err(bad("The red-lining has too many attachments"));
    }
    Ok(r)
}

/// `PUT …/redlinings/{mid}/attachments/{name}`: a file for the red-lining, which an element
/// then names; its creator, in Draft.
pub(crate) async fn attach(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((id, number, mid, name)): UrlPath<(String, i64, String, String)>,
    body: Body,
) -> Result<(StatusCode, axum::Json<Attachment>), ApiError> {
    let name = check_name(&name)?.to_string();
    let of = (id, number, mid);
    let asked = of.clone();
    with(s.clone(), h.clone(), move |c, who| {
        may_attach(c, &who, &asked).map(drop)
    })
    .await?;
    let (incoming, sha, size) = receive_up_to(&s, &h, body, MOST).await?;
    let dir = s.dir.clone();
    with(s, h, move |c, who| {
        let r = may_attach(c, &who, &of)?;
        incoming.store(&dir, &sha)?;
        let file = Attachment {
            id: uuid::Uuid::new_v4().to_string(),
            name,
            size,
        };
        c.execute(
            "INSERT INTO viewer_attachments (id, markup, name, sha256, size)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![file.id, r.id, file.name, sha, size as i64],
        )
        .map_err(internal)?;
        Ok((StatusCode::CREATED, axum::Json(file)))
    })
    .await
}

/// `GET …/redlinings/{mid}/attachments/{file}`: what is attached, shown by a browser where it
/// can; whoever sees the red-lining.
pub(crate) async fn attached(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((id, number, mid, file)): UrlPath<(String, i64, String, String)>,
) -> Result<Response, ApiError> {
    let dir = s.dir.clone();
    let (content, file) = with(s, h, move |c, who| {
        let p = project(c, &who, &id, Some(number))?;
        let r = redlining(c, &p, number, &mid)?;
        if !markup::sees_redlining(&p.viewer(&who), &r) {
            return Err(not_found("No such red-lining"));
        }
        let (file, sha) = find(c, &r.id, &file)?.ok_or_else(|| not_found("No such attachment"))?;
        let content = std::fs::File::open(blob(&dir, &sha)).map_err(internal)?;
        Ok((content, file))
    })
    .await?;
    Ok(send_stored(content, file.size, &file.name))
}
