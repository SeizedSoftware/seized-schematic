//! The web project viewer on the server (T9.14, ADR-0147; spec CLD-070 … CLD-077): viewer
//! projects belonging to data-management project items, seen and shared as those items are,
//! their numbered versions as form blobs, the search over a version's pages, the license tier
//! and the viewer application itself.

use std::path::Path;

use axum::body::Body;
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::Response;
use rusqlite::{Connection, OptionalExtension, params};
use seized_core::cloud::{Item, ItemKind};
use seized_core::cloud_access::Op;
use seized_core::cloud_accounts::NoticeKind;
use seized_core::viewer::{Form, Hit, Tier, Version, ViewerProject};
use serde::Deserialize;

use crate::markups::attachments;
use crate::storage::{
    Incoming, bad, blob, checked, collect, not_found, receive_up_to, send_blob, sharing,
};
use crate::{ApiError, AppState, Caller, forbidden, internal, now, with};

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS viewer_projects (
    id TEXT PRIMARY KEY, organization TEXT NOT NULL REFERENCES organizations(id),
    item TEXT NOT NULL UNIQUE REFERENCES items(id) ON DELETE CASCADE,
    name TEXT NOT NULL, created INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS viewer_versions (
    project TEXT NOT NULL REFERENCES viewer_projects(id) ON DELETE CASCADE,
    number INTEGER NOT NULL, sha256 TEXT NOT NULL, author TEXT NOT NULL,
    created INTEGER NOT NULL, PRIMARY KEY (project, number));
CREATE TABLE IF NOT EXISTS viewer_tiers (
    organization TEXT PRIMARY KEY REFERENCES organizations(id), tier TEXT NOT NULL);
";

/// The organization's tier (CLD-070): free unless the operator set it.
fn tier(c: &Connection, org: &str) -> Result<Tier, ApiError> {
    Ok(c.query_row(
        "SELECT tier FROM viewer_tiers WHERE organization = ?1",
        params![org],
        |r| r.get::<_, String>(0),
    )
    .optional()
    .map_err(internal)?
    .and_then(|t| Tier::of(&t))
    .unwrap_or_default())
}

/// Sets organization `org`'s viewer tier in data directory `dir` (the operator's
/// `seized-server tier`; CLD-070).
pub fn set_tier(dir: &Path, org: &str, tier: Tier) -> Result<(), String> {
    let c = crate::open(dir)?;
    let id = crate::accounts::organizations::company(&c, org)?;
    c.execute(
        "INSERT INTO viewer_tiers (organization, tier) VALUES (?1, ?2)
         ON CONFLICT (organization) DO UPDATE SET tier = ?2",
        params![id, tier.label()],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn versions(c: &Connection, project: &str) -> Result<Vec<Version>, ApiError> {
    let mut q = c
        .prepare(
            "SELECT number, created, author FROM viewer_versions WHERE project = ?1
             ORDER BY number DESC",
        )
        .map_err(internal)?;
    q.query_map(params![project], |r| {
        Ok(Version {
            number: r.get(0)?,
            created: r.get(1)?,
            author: r.get(2)?,
        })
    })
    .map_err(internal)?
    .collect::<Result<Vec<_>, _>>()
    .map_err(internal)
}

/// Viewer project `id` as `who` may see it, after checking `op` on its item (CLD-071).
fn project(c: &Connection, who: &Caller, id: &str, op: Op) -> Result<ViewerProject, ApiError> {
    let (item, name): (String, String) = c
        .query_row(
            "SELECT item, name FROM viewer_projects WHERE id = ?1 AND organization = ?2",
            params![id, who.organization],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(internal)?
        .ok_or_else(|| not_found("No such viewer project"))?;
    checked(c, who, &item, op).map_err(|e| {
        if e.0 == StatusCode::NOT_FOUND {
            not_found("No such viewer project")
        } else {
            e
        }
    })?;
    let mut versions = versions(c, id)?;
    if !sees_older(c, who, &item) {
        versions.truncate(1);
    }
    Ok(ViewerProject {
        id: id.to_string(),
        item,
        name,
        versions,
    })
}

/// Whether `who` sees the older versions of project `item` (CLD-071): not a guest, and not who may
/// only view it.
pub(crate) fn sees_older(c: &Connection, who: &Caller, item: &str) -> bool {
    checked(c, who, item, Op::ViewFolderName).is_ok()
}

/// The contents of version `number` of `p`, which has the versions the caller sees.
fn seen_sha(c: &Connection, p: &ViewerProject, number: i64) -> Result<String, ApiError> {
    if !p.versions.iter().any(|v| v.number == number) {
        return Err(not_found("No such version"));
    }
    version_sha(c, &p.id, number)
}

/// `GET /viewer/projects`: the projects the caller sees (CLD-071).
pub(crate) async fn list(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Vec<ViewerProject>>, ApiError> {
    with(s, h, |c, who| {
        let mut q = c
            .prepare("SELECT id FROM viewer_projects WHERE organization = ?1 ORDER BY name")
            .map_err(internal)?;
        let ids: Vec<String> = q
            .query_map(params![who.organization], |r| r.get(0))
            .map_err(internal)?
            .collect::<Result<_, _>>()
            .map_err(internal)?;
        Ok(axum::Json(
            ids.iter()
                .filter_map(|id| project(c, &who, id, Op::OpenInViewer).ok())
                .collect(),
        ))
    })
    .await
}

/// Data-management project `item`, after checking that the caller may publish it: Publish on
/// the item, and no demo tier (CLD-070).
pub(crate) fn may_publish(c: &Connection, who: &Caller, item: &str) -> Result<Item, ApiError> {
    must_add(c, who)?;
    let (it, _) = checked(c, who, item, Op::Publish)?;
    if it.kind != ItemKind::Project {
        return Err(bad("Only projects are published"));
    }
    Ok(it)
}

/// Refuses an organization of the demo tier, which adds nothing (CLD-070).
pub(crate) fn must_add(c: &Connection, who: &Caller) -> Result<(), ApiError> {
    if tier(c, &who.organization)?.may_add() {
        Ok(())
    } else {
        Err(forbidden("add projects in the demo tier"))
    }
}

/// The largest form taken, in bytes: publishing and searching read it whole.
const MAX_FORM: u64 = 256 << 20;

/// `PUT /viewer/items/{item}/versions`: a new version of the viewer project of data-management
/// project `item`, the project made by its first version (CLD-074), drawn by the desktop.
pub(crate) async fn publish(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(item): UrlPath<String>,
    body: Body,
) -> Result<(StatusCode, axum::Json<ViewerProject>), ApiError> {
    let i = item.clone();
    with(s.clone(), h.clone(), move |c, who| {
        may_publish(c, &who, &i).map(drop)
    })
    .await?;
    let (incoming, sha, _) = receive_up_to(&s, &h, body, MAX_FORM).await?;
    add_version(s, h, item, incoming, sha, may_publish)
        .await
        .map(|p| (StatusCode::CREATED, axum::Json(p)))
}

/// Adds the form in `incoming` as the next version of the viewer project of `item`, and tells
/// everybody it is shared with (CLD-074), for whoever `may`.
pub(crate) async fn add_version(
    s: AppState,
    h: HeaderMap,
    item: String,
    incoming: Incoming,
    sha: String,
    may: crate::storage::MayPublish,
) -> Result<ViewerProject, ApiError> {
    let path = incoming.path.clone();
    tokio::task::spawn_blocking(move || {
        // What the program drew is as large as the project makes it.
        if std::fs::metadata(&path).map_err(internal)?.len() > MAX_FORM {
            return Err(bad("The project is too large for the viewer"));
        }
        let text = std::fs::read_to_string(&path).map_err(internal)?;
        serde_json::from_str::<Form>(&text)
            .map(drop)
            .map_err(|e| bad(format!("Not a viewer form: {e}")))
    })
    .await
    .map_err(internal)??;
    let (dir, url) = (s.dir.clone(), s.url.clone());
    with(s, h, move |c, who| {
        let it = may(c, &who, &item)?;
        incoming.store(&dir, &sha)?;
        let tx = c.unchecked_transaction().map_err(internal)?;
        let c = &*tx;
        let t = now();
        let id: String = match c
            .query_row(
                "SELECT id FROM viewer_projects WHERE item = ?1",
                params![item],
                |r| r.get(0),
            )
            .optional()
            .map_err(internal)?
        {
            Some(id) => id,
            None => {
                let id = uuid::Uuid::new_v4().to_string();
                let name = it
                    .name
                    .rsplit_once('.')
                    .map_or(it.name.as_str(), |(stem, _)| stem)
                    .to_string();
                c.execute(
                    "INSERT INTO viewer_projects (id, organization, item, name, created)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![id, who.organization, item, name, t],
                )
                .map_err(internal)?;
                id
            }
        };
        let next: i64 = c
            .query_row(
                "SELECT COALESCE(MAX(number), 0) + 1 FROM viewer_versions WHERE project = ?1",
                params![id],
                |r| r.get(0),
            )
            .map_err(internal)?;
        c.execute(
            "INSERT INTO viewer_versions (project, number, sha256, author, created)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, next, sha, who.account.id, t],
        )
        .map_err(internal)?;
        // CLD-033: the item is published.
        c.execute(
            "UPDATE items SET published = 1 WHERE id = ?1",
            params![item],
        )
        .map_err(internal)?;
        crate::accounts::notices::tell(c, &who.account.id, NoticeKind::Published, &it.name)?;
        let shown = project(c, &who, &id, Op::OpenInViewer)?;
        if next > 1 {
            sharing::mail_version(c, &who, &it, &shown.name, next, &url)?;
        }
        tx.commit().map_err(internal)?;
        Ok(shown)
    })
    .await
}

fn version_sha(c: &Connection, project: &str, number: i64) -> Result<String, ApiError> {
    c.query_row(
        "SELECT sha256 FROM viewer_versions WHERE project = ?1 AND number = ?2",
        params![project, number],
        |r| r.get(0),
    )
    .optional()
    .map_err(internal)?
    .ok_or_else(|| not_found("No such version"))
}

/// `GET /viewer/projects/{id}/versions/{n}/form` (CLD-074: older versions too).
pub(crate) async fn form(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((id, number)): UrlPath<(String, i64)>,
) -> Result<Response, ApiError> {
    let dir = s.dir.clone();
    let f = with(s, h, move |c, who| {
        let p = project(c, &who, &id, Op::OpenInViewer)?;
        let sha = seen_sha(c, &p, number)?;
        std::fs::File::open(blob(&dir, &sha)).map_err(internal)
    })
    .await?;
    let size = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mut r = send_blob(f, size, "form.json", true);
    r.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    Ok(r)
}

#[derive(Debug, Deserialize)]
pub(crate) struct SearchQuery {
    q: String,
    #[serde(default)]
    version: Option<i64>,
    #[serde(default)]
    language: String,
}

/// `GET /viewer/projects/{id}/search?q=…[&version=n][&language=…]` (CLD-072): the current
/// version unless one is named, in the languages it was published in unless one is.
pub(crate) async fn search(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    Query(q): Query<SearchQuery>,
) -> Result<axum::Json<Vec<Hit>>, ApiError> {
    let dir = s.dir.clone();
    let file = with(s, h, move |c, who| {
        let p = project(c, &who, &id, Op::OpenInViewer)?;
        let number = match q.version {
            Some(n) => n,
            None => p.current().ok_or_else(|| not_found("No version"))?.number,
        };
        let sha = seen_sha(c, &p, number)?;
        std::fs::File::open(blob(&dir, &sha)).map_err(internal)
    })
    .await?;
    // Beside the database: a large project takes a while to read.
    tokio::task::spawn_blocking(move || {
        let text = std::io::read_to_string(file).map_err(internal)?;
        let form: Form = serde_json::from_str(&text).map_err(internal)?;
        Ok(axum::Json(seized_core::viewer::search(
            &form,
            &q.q,
            &q.language,
        )))
    })
    .await
    .map_err(internal)?
}

/// `DELETE /viewer/projects/{id}/versions/{n}` (CLD-076): the version and its markups; the
/// one before the latest becomes current.
pub(crate) async fn delete_version(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((id, number)): UrlPath<(String, i64)>,
) -> Result<axum::Json<ViewerProject>, ApiError> {
    let dir = s.dir.clone();
    with(s, h, move |c, who| {
        project(c, &who, &id, Op::Delete)?;
        let mut files =
            attachments::files(c, "m.project = ?1 AND m.version = ?2", &[&id, &number])?;
        files.push(version_sha(c, &id, number)?);
        c.execute(
            "DELETE FROM viewer_versions WHERE project = ?1 AND number = ?2",
            params![id, number],
        )
        .map_err(internal)?;
        files.iter().try_for_each(|sha| collect(c, &dir, sha))?;
        project(c, &who, &id, Op::OpenInViewer).map(axum::Json)
    })
    .await
}

/// `DELETE /viewer/projects/{id}` (CLD-076): every version and its markups; the archive stays
/// in data management.
pub(crate) async fn delete_project(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<StatusCode, ApiError> {
    let dir = s.dir.clone();
    with(s, h, move |c, who| {
        let p = project(c, &who, &id, Op::Delete)?;
        let mut files = attachments::files(c, "m.project = ?1", &[&id])?;
        for v in &p.versions {
            files.push(version_sha(c, &id, v.number)?);
        }
        c.execute("DELETE FROM viewer_projects WHERE id = ?1", params![id])
            .map_err(internal)?;
        c.execute(
            "UPDATE items SET published = 0 WHERE id = ?1",
            params![p.item],
        )
        .map_err(internal)?;
        files.iter().try_for_each(|sha| collect(c, &dir, sha))?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `GET /viewer/tier`: the organization's tier (CLD-070).
pub(crate) async fn get_tier(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Tier>, ApiError> {
    with(s, h, |c, who| tier(c, &who.organization).map(axum::Json)).await
}

/// `GET /viewer/shortcuts`: the keyboard shortcuts (CLD-073), for the viewer application.
pub(crate) async fn shortcuts() -> axum::Json<Vec<seized_core::viewer::Shortcut>> {
    axum::Json(seized_core::viewer::shortcuts())
}

/// `GET /viewer/cube`: the navigation cube's targets and view directions (CLD-082), for the
/// viewer application.
pub(crate) async fn cube() -> axum::Json<
    Vec<(
        seized_core::markup::CubeTarget,
        [f64; 3],
        seized_core::markup::ViewKind,
    )>,
> {
    axum::Json(seized_core::markup::cube())
}
