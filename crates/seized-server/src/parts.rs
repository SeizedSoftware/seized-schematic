//! Cloud parts databases (T9.10, ADR-0149; spec CLD-038, CLD-039, PART-038): whole database
//! files in revisions, created online or uploaded, and parts edited in the server through the
//! desktop editor's own session and rules.

use std::path::Path;

use axum::body::Body;
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use rusqlite::{Connection, OptionalExtension, params};
use seized_core::cloud::{Accessories, NewPartsDatabase, PartEdit, PartRow, PartsDatabase};
use seized_core::cloud_access::{Op, role_allows};
use seized_core::command::Change;
use seized_core::value::{Lang, Value};
use seized_store::parts_store::PartsDb;
use serde::Deserialize;

use crate::storage::{
    Incoming, bad, blob, check_name, collect, hash_file, not_found, receive, send_blob,
};
use crate::{ApiError, AppState, Caller, forbidden, internal, now, with};

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS parts_databases (
    id TEXT PRIMARY KEY, organization TEXT NOT NULL REFERENCES organizations(id),
    name TEXT NOT NULL, description TEXT NOT NULL, revision INTEGER NOT NULL,
    size INTEGER NOT NULL, sha256 TEXT NOT NULL, modified INTEGER NOT NULL,
    author TEXT NOT NULL REFERENCES accounts(id),
    UNIQUE (organization, name));
";

const COLUMNS: &str = "id, name, description, revision, size, sha256, modified, author";

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<PartsDatabase> {
    Ok(PartsDatabase {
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

/// Parts database `id` of the caller's organization.
fn database(c: &Connection, who: &Caller, id: &str) -> Result<PartsDatabase, ApiError> {
    c.query_row(
        &format!("SELECT {COLUMNS} FROM parts_databases WHERE id = ?1 AND organization = ?2"),
        params![id, who.organization],
        row,
    )
    .optional()
    .map_err(internal)?
    .ok_or_else(|| not_found("No such parts database"))
}

fn may_change(who: &Caller) -> Result<(), ApiError> {
    if role_allows(who.account.role, Op::Upload) {
        Ok(())
    } else {
        Err(forbidden("change parts databases"))
    }
}

fn conflict(current: i64) -> ApiError {
    ApiError(
        StatusCode::CONFLICT,
        format!("The parts database changed meanwhile: it is at revision {current}"),
    )
}

/// A database file received or made, hashed and waiting to be stored.
struct Received {
    incoming: Incoming,
    sha: String,
    size: u64,
}

/// Records `file` as the next revision of `db`, which must still be at `base`.
fn next_revision(
    c: &Connection,
    dir: &Path,
    who: &Caller,
    db: &PartsDatabase,
    base: i64,
    file: Received,
) -> Result<PartsDatabase, ApiError> {
    let Received {
        incoming,
        sha,
        size,
    } = file;
    let current = database(c, who, &db.id)?;
    if current.revision != base {
        return Err(conflict(current.revision));
    }
    incoming.store(dir, &sha)?;
    c.execute(
        "UPDATE parts_databases SET revision = revision + 1, size = ?2, sha256 = ?3,
         modified = ?4, author = ?5 WHERE id = ?1",
        params![db.id, size as i64, sha, now(), who.account.id],
    )
    .map_err(internal)?;
    collect(c, dir, &current.sha256)?;
    database(c, who, &db.id)
}

pub(crate) async fn list(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Vec<PartsDatabase>>, ApiError> {
    with(s, h, |c, who| {
        let mut q = c
            .prepare(&format!(
                "SELECT {COLUMNS} FROM parts_databases WHERE organization = ?1 ORDER BY name"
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

/// `POST /parts-databases`: an empty parts database, created online (CLD-038).
pub(crate) async fn create(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<NewPartsDatabase>,
) -> Result<(StatusCode, axum::Json<PartsDatabase>), ApiError> {
    let dir = s.dir.clone();
    let name = check_name(&n.name)?.to_string();
    let org = with(s.clone(), h.clone(), move |_, who| {
        may_change(&who)?;
        Ok(who.organization)
    })
    .await?;
    let d = dir.clone();
    let db_name = name.clone();
    let (incoming, sha, size) = tokio::task::spawn_blocking(move || {
        let incoming = Incoming::new(&d)?;
        drop(PartsDb::create(&incoming.path, &db_name).map_err(internal)?);
        let (sha, size) = hash_file(&incoming.path)?;
        Ok::<_, ApiError>((incoming, sha, size))
    })
    .await
    .map_err(internal)??;
    with(s, h, move |c, who| {
        let taken: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM parts_databases WHERE organization = ?1 AND name = ?2",
                params![org, name],
                |r| r.get(0),
            )
            .map_err(internal)?;
        if taken > 0 {
            return Err(ApiError(
                StatusCode::CONFLICT,
                format!("A parts database {name} exists"),
            ));
        }
        incoming.store(&dir, &sha)?;
        let id = uuid::Uuid::new_v4().to_string();
        c.execute(
            "INSERT INTO parts_databases (id, organization, name, description, revision, size,
             sha256, modified, author) VALUES (?1, ?2, ?3, ?4, 1, ?5, ?6, ?7, ?8)",
            params![
                id,
                org,
                name,
                n.description.trim(),
                size as i64,
                sha,
                now(),
                who.account.id
            ],
        )
        .map_err(internal)?;
        Ok((StatusCode::CREATED, axum::Json(database(c, &who, &id)?)))
    })
    .await
}

#[derive(Debug, Deserialize)]
pub(crate) struct Revision {
    revision: Option<i64>,
    base: Option<i64>,
}

/// `GET /parts-databases/{id}/content?revision=N`: the file at revision N; 409 when the
/// database has moved on, so the file and its revision always agree.
pub(crate) async fn download(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    Query(q): Query<Revision>,
) -> Result<Response, ApiError> {
    let dir = s.dir.clone();
    let (file, db) = with(s, h, move |c, who| {
        let db = database(c, &who, &id)?;
        if q.revision.is_some_and(|r| r != db.revision) {
            return Err(conflict(db.revision));
        }
        let f = std::fs::File::open(blob(&dir, &db.sha256)).map_err(internal)?;
        Ok((f, db))
    })
    .await?;
    Ok(send_blob(
        file,
        db.size,
        &format!("{}.spdb", db.name),
        false,
    ))
}

/// `PUT /parts-databases/{id}/content?base=N`: a local file as the next revision (CLD-038:
/// synchronizing from the client); 409 when the database is no longer at revision N.
pub(crate) async fn upload(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    Query(q): Query<Revision>,
    body: Body,
) -> Result<axum::Json<PartsDatabase>, ApiError> {
    let base = q
        .base
        .ok_or_else(|| bad("Name the revision the upload is based on"))?;
    let i = id.clone();
    let db = with(s.clone(), h.clone(), move |c, who| {
        may_change(&who)?;
        let db = database(c, &who, &i)?;
        if db.revision != base {
            return Err(conflict(db.revision));
        }
        Ok(db)
    })
    .await?;
    let (incoming, sha, size) = receive(&s.dir, &h, body, s.max_upload).await?;
    let path = incoming.path.clone();
    tokio::task::spawn_blocking(move || PartsDb::open(&path, true).map(drop))
        .await
        .map_err(internal)?
        .map_err(|_| {
            ApiError(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "Only parts databases can be uploaded here".into(),
            )
        })?;
    let dir = s.dir.clone();
    with(s, h, move |c, who| {
        next_revision(
            c,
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

/// Changes parts database `id` in the server (CLD-039): `edit` runs on a copy of the current
/// revision through the parts session, with every rule of the desktop editor; the result is
/// the next revision.
async fn edit<T: Send + 'static>(
    s: AppState,
    h: HeaderMap,
    id: String,
    edit: impl FnOnce(&mut PartsDb) -> Result<T, String> + Send + 'static,
) -> Result<(PartsDatabase, T), ApiError> {
    let db = with(s.clone(), h.clone(), move |c, who| {
        may_change(&who)?;
        database(c, &who, &id)
    })
    .await?;
    let dir = s.dir.clone();
    let source = blob(&dir, &db.sha256);
    let (incoming, sha, size, out) = tokio::task::spawn_blocking(move || {
        let incoming = Incoming::new(&dir)?;
        std::fs::copy(&source, &incoming.path).map_err(internal)?;
        let out = {
            let mut parts = PartsDb::open(&incoming.path, false).map_err(internal)?;
            edit(&mut parts).map_err(bad)?
        };
        let (sha, size) = hash_file(&incoming.path)?;
        Ok::<_, ApiError>((incoming, sha, size, out))
    })
    .await
    .map_err(internal)??;
    let dir = s.dir.clone();
    let base = db.revision;
    let db = with(s, h, move |c, who| {
        next_revision(
            c,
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
    })
    .await?;
    Ok((db, out))
}

fn part_id(
    p: &PartsDb,
    number: &str,
    variant: &str,
) -> Result<seized_core::object::ObjectId, String> {
    seized_core::parts::find(&p.session.doc, number.trim(), variant.trim())
        .map(|o| o.id)
        .ok_or_else(|| format!("There is no part {number} ({variant})"))
}

/// The property changes `e` asks for on part `id`, each value read by its property's parser.
fn property_changes(
    p: &PartsDb,
    id: seized_core::object::ObjectId,
    e: &PartEdit,
) -> Result<Vec<Change>, String> {
    let lang = Lang(if e.language.trim().is_empty() {
        "en".into()
    } else {
        e.language.trim().to_string()
    });
    let part = p.session.doc.get(id).ok_or("The part is gone")?;
    e.properties
        .iter()
        .map(|(key, text)| {
            let def = p
                .session
                .registry
                .get(seized_core::parts::CLASS, key)
                .ok_or_else(|| format!("{key} is no property"))?;
            let value = seized_core::props::parse_value(def, text, part.get(key), &lang)?;
            Ok(match value {
                Some(v) => Change::set(id, key, v),
                None => Change::SetProp {
                    id,
                    key: key.clone(),
                    slot: 0,
                    value: None,
                },
            })
        })
        .collect()
}

pub(crate) async fn list_parts(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<axum::Json<Vec<PartRow>>, ApiError> {
    let dir = s.dir.clone();
    let db = with(s, h, move |c, who| database(c, &who, &id)).await?;
    tokio::task::spawn_blocking(move || {
        // Read from a copy: SQLite may write beside a file it opens, and a blob is never
        // touched once stored.
        let copy = Incoming::new(&dir)?;
        std::fs::copy(blob(&dir, &db.sha256), &copy.path).map_err(internal)?;
        let p = PartsDb::open(&copy.path, true).map_err(internal)?;
        let mut rows: Vec<PartRow> = seized_core::parts::parts(&p.session.doc)
            .map(|o| {
                let part = seized_core::parts::Part(o);
                PartRow {
                    number: part.number().to_string(),
                    variant: part.variant().to_string(),
                    accessory: seized_core::part_structure::is_accessory(o),
                }
            })
            .collect();
        rows.sort_by(|a, b| (&a.number, &a.variant).cmp(&(&b.number, &b.variant)));
        Ok(axum::Json(rows))
    })
    .await
    .map_err(internal)?
}

/// `POST /parts-databases/{id}/parts`: a new part variant; its number is required (CLD-039).
pub(crate) async fn create_part(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(e): axum::Json<PartEdit>,
) -> Result<(StatusCode, axum::Json<PartsDatabase>), ApiError> {
    if e.number.trim().is_empty() {
        return Err(bad("A part needs a part number"));
    }
    let (db, ()) = edit(s, h, id, move |p| {
        let (part, insert) =
            seized_core::parts::new_part(&p.session.doc, p.root, &e.number, &e.variant)?;
        p.session
            .commit("Create part", vec![insert])
            .map_err(|e| e.to_string())?;
        let changes = property_changes(p, part, &e)?;
        if !changes.is_empty() {
            p.session
                .commit("Part properties", changes)
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    })
    .await?;
    Ok((StatusCode::CREATED, axum::Json(db)))
}

/// `PUT /parts-databases/{id}/parts`: changes a part variant's properties (CLD-039).
pub(crate) async fn change_part(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(e): axum::Json<PartEdit>,
) -> Result<axum::Json<PartsDatabase>, ApiError> {
    let (db, ()) = edit(s, h, id, move |p| {
        let part = part_id(p, &e.number, &e.variant)?;
        let changes = property_changes(p, part, &e)?;
        p.session
            .commit("Part properties", changes)
            .map_err(|e| e.to_string())?;
        Ok(())
    })
    .await?;
    Ok(axum::Json(db))
}

#[derive(Debug, Deserialize)]
pub(crate) struct Which {
    number: String,
    #[serde(default)]
    variant: String,
}

/// `DELETE /parts-databases/{id}/parts?number=…&variant=…` (CLD-039).
pub(crate) async fn delete_part(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    Query(w): Query<Which>,
) -> Result<axum::Json<PartsDatabase>, ApiError> {
    let (db, ()) = edit(s, h, id, move |p| {
        let part = part_id(p, &w.number, &w.variant)?;
        let changes = seized_core::parts::delete(&p.session.doc, &[part])?;
        p.session
            .commit("Delete part", changes)
            .map_err(|e| e.to_string())?;
        Ok(())
    })
    .await?;
    Ok(axum::Json(db))
}

/// `PUT /parts-databases/{id}/accessories`: replaces a part's accessories (CLD-039); refused
/// for a part that is an accessory itself, by the parts rules.
pub(crate) async fn set_accessories(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(a): axum::Json<Accessories>,
) -> Result<axum::Json<PartsDatabase>, ApiError> {
    use seized_core::part_structure::{ACC_PART_KEY, ACC_VARIANT_KEY, ACCESSORIES};
    let (db, ()) = edit(s, h, id, move |p| {
        let part = part_id(p, &a.number, &a.variant)?;
        let doc = &p.session.doc;
        let mut changes: Vec<Change> = ACCESSORIES
            .of(doc, part)
            .iter()
            .map(|r| Change::Remove(r.id))
            .collect();
        // Positions count on from what is removed in the same commit; they stay unique.
        let mut scratch = doc.clone();
        for c in &changes {
            if let Change::Remove(id) = c {
                scratch.remove(*id);
            }
        }
        for (number, variant) in &a.accessories {
            let (_, insert) = ACCESSORIES.add(
                &scratch,
                part,
                &[
                    (ACC_PART_KEY, Value::Text(number.trim().to_string())),
                    (ACC_VARIANT_KEY, Value::Text(variant.trim().to_string())),
                ],
            );
            if let Change::Insert(o) = &insert {
                scratch.insert(o.clone());
            }
            changes.push(insert);
        }
        p.session
            .commit("Accessories", changes)
            .map_err(|e| e.to_string())?;
        Ok(())
    })
    .await?;
    Ok(axum::Json(db))
}
