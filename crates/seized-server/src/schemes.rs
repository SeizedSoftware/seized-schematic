//! Master data schemes in the cloud (T9.10, ADR-0149; spec CLD-040, MD-004, MD-006): a
//! scheme is a map from `/`-separated paths to blobs. Uploads add and overwrite, never delete.

use axum::body::Body;
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use rusqlite::{Connection, OptionalExtension, params};
use seized_core::cloud::{CloudScheme, SchemeFile};
use seized_core::cloud_access::{Op, role_allows};
use serde::Deserialize;

use crate::storage::{blob, check_name, collect, not_found, receive, send_blob};
use crate::{ApiError, AppState, Caller, forbidden, internal, now, with};

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS schemes (
    id TEXT PRIMARY KEY, organization TEXT NOT NULL REFERENCES organizations(id),
    name TEXT NOT NULL, modified INTEGER NOT NULL,
    UNIQUE (organization, name));
CREATE TABLE IF NOT EXISTS scheme_files (
    scheme TEXT NOT NULL REFERENCES schemes(id) ON DELETE CASCADE,
    path TEXT NOT NULL, sha256 TEXT NOT NULL, size INTEGER NOT NULL, modified INTEGER NOT NULL,
    PRIMARY KEY (scheme, path));
";

/// A path below a scheme: segments that are names, no `.` or `..`.
fn check_path(path: &str) -> Result<String, ApiError> {
    let segments: Vec<&str> = path.split('/').collect();
    for s in &segments {
        check_name(s)?;
    }
    Ok(segments.join("/"))
}

fn scheme(c: &Connection, who: &Caller, id: &str) -> Result<CloudScheme, ApiError> {
    c.query_row(
        "SELECT id, name, modified FROM schemes WHERE id = ?1 AND organization = ?2",
        params![id, who.organization],
        |r| {
            Ok(CloudScheme {
                id: r.get(0)?,
                name: r.get(1)?,
                modified: r.get(2)?,
            })
        },
    )
    .optional()
    .map_err(internal)?
    .ok_or_else(|| not_found("No such master data scheme"))
}

/// `GET /schemes`: every member sees the organization's schemes (MD-004).
pub(crate) async fn list(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Vec<CloudScheme>>, ApiError> {
    with(s, h, |c, who| {
        let mut q = c
            .prepare("SELECT id, name, modified FROM schemes WHERE organization = ?1 ORDER BY name")
            .map_err(internal)?;
        q.query_map(params![who.organization], |r| {
            Ok(CloudScheme {
                id: r.get(0)?,
                name: r.get(1)?,
                modified: r.get(2)?,
            })
        })
        .map_err(internal)?
        .collect::<Result<Vec<_>, _>>()
        .map(axum::Json)
        .map_err(internal)
    })
    .await
}

/// `GET /schemes/{id}/files` (MD-006).
pub(crate) async fn files(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<axum::Json<Vec<SchemeFile>>, ApiError> {
    with(s, h, move |c, who| {
        scheme(c, &who, &id)?;
        let mut q = c
            .prepare(
                "SELECT path, sha256, size, modified FROM scheme_files WHERE scheme = ?1
                 ORDER BY path",
            )
            .map_err(internal)?;
        q.query_map(params![id], |r| {
            Ok(SchemeFile {
                path: r.get(0)?,
                sha256: r.get(1)?,
                size: u64::try_from(r.get::<_, i64>(2)?).unwrap_or(0),
                modified: r.get(3)?,
            })
        })
        .map_err(internal)?
        .collect::<Result<Vec<_>, _>>()
        .map(axum::Json)
        .map_err(internal)
    })
    .await
}

/// `GET /schemes/{id}/files/{*path}`.
pub(crate) async fn download(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((id, path)): UrlPath<(String, String)>,
) -> Result<Response, ApiError> {
    let dir = s.dir.clone();
    let (file, size, name) = with(s, h, move |c, who| {
        scheme(c, &who, &id)?;
        let (sha, size): (String, i64) = c
            .query_row(
                "SELECT sha256, size FROM scheme_files WHERE scheme = ?1 AND path = ?2",
                params![id, path],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(internal)?
            .ok_or_else(|| not_found("No such file in the scheme"))?;
        let f = std::fs::File::open(blob(&dir, &sha)).map_err(internal)?;
        let name = path.rsplit('/').next().unwrap_or("").to_string();
        Ok((f, u64::try_from(size).unwrap_or(0), name))
    })
    .await?;
    Ok(send_blob(file, size, &name, false))
}

fn may_upload(who: &Caller) -> Result<(), ApiError> {
    if role_allows(who.role, Op::Upload) {
        Ok(())
    } else {
        Err(forbidden("upload master data"))
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct Modified {
    #[serde(default)]
    modified: Option<i64>,
}

/// `PUT /schemes/by-name/{name}/files/{*path}?modified=T`: a file into scheme `name`, created
/// by its first upload (MD-004); a file of that path is overwritten, nothing is deleted.
pub(crate) async fn upload(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((name, path)): UrlPath<(String, String)>,
    Query(m): Query<Modified>,
    body: Body,
) -> Result<(StatusCode, axum::Json<SchemeFile>), ApiError> {
    let name = check_name(&name)?.to_string();
    let path = check_path(&path)?;
    with(s.clone(), h.clone(), |_, who| may_upload(&who)).await?;
    let (incoming, sha, size) = receive(&s, &h, body).await?;
    let dir = s.dir.clone();
    with(s, h, move |c, who| {
        may_upload(&who)?;
        let t = now();
        let id: String = match c
            .query_row(
                "SELECT id FROM schemes WHERE organization = ?1 AND name = ?2",
                params![who.organization, name],
                |r| r.get(0),
            )
            .optional()
            .map_err(internal)?
        {
            Some(id) => id,
            None => {
                let id = uuid::Uuid::new_v4().to_string();
                c.execute(
                    "INSERT INTO schemes (id, organization, name, modified) VALUES (?1, ?2, ?3, ?4)",
                    params![id, who.organization, name, t],
                )
                .map_err(internal)?;
                id
            }
        };
        incoming.store(&dir, &sha)?;
        let old: Option<String> = c
            .query_row(
                "SELECT sha256 FROM scheme_files WHERE scheme = ?1 AND path = ?2",
                params![id, path],
                |r| r.get(0),
            )
            .optional()
            .map_err(internal)?;
        let modified = m.modified.unwrap_or(t);
        c.execute(
            "INSERT INTO scheme_files (scheme, path, sha256, size, modified)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (scheme, path) DO UPDATE SET sha256 = ?3, size = ?4, modified = ?5",
            params![id, path, sha, size as i64, modified],
        )
        .map_err(internal)?;
        c.execute(
            "UPDATE schemes SET modified = ?2 WHERE id = ?1",
            params![id, t],
        )
        .map_err(internal)?;
        if let Some(old) = &old {
            collect(c, &dir, old)?;
        }
        let status = if old.is_some() {
            StatusCode::OK
        } else {
            StatusCode::CREATED
        };
        Ok((
            status,
            axum::Json(SchemeFile {
                path,
                sha256: sha,
                size,
                modified,
            }),
        ))
    })
    .await
}
