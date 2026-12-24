//! Cloud parts databases (T9.10, ADR-0149; spec CLD-038, CLD-039, PART-038): whole database
//! files in revisions, created online or uploaded, and parts edited in the server through the
//! desktop editor's own session and rules.

use axum::body::Body;
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use seized_core::cloud::{Accessories, NewRevisionedFile, PartEdit, PartRow, RevisionedFile};
use seized_core::command::Change;
use seized_core::value::{Lang, Value};
use seized_store::parts_store::PartsDb;
use serde::Deserialize;

use crate::revisions::{self, Kind, Revision, next_revision};
use crate::storage::{Incoming, Received, bad, blob, hash_file};
use crate::{ApiError, AppState, internal, with};

pub(crate) const FILES: Kind = Kind {
    table: "parts_databases",
    label: "parts database",
    change: "change parts databases",
    extension: "spdb",
    make: |p, name| PartsDb::create(p, name).map(drop),
    check: |p| PartsDb::open(p, true).map(drop),
};

pub(crate) async fn list(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Vec<RevisionedFile>>, ApiError> {
    revisions::list(&FILES, s, h).await
}

/// `POST /parts-databases`: an empty parts database, created online (CLD-038).
pub(crate) async fn create(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<NewRevisionedFile>,
) -> Result<(StatusCode, axum::Json<RevisionedFile>), ApiError> {
    revisions::create(&FILES, s, h, n).await
}

/// `GET /parts-databases/{id}/content?revision=N`.
pub(crate) async fn download(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    Query(q): Query<Revision>,
) -> Result<Response, ApiError> {
    revisions::download(&FILES, s, h, id, q).await
}

/// `PUT /parts-databases/{id}/content?base=N`.
pub(crate) async fn upload(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    Query(q): Query<Revision>,
    body: Body,
) -> Result<axum::Json<RevisionedFile>, ApiError> {
    revisions::upload(&FILES, s, h, id, q, body).await
}

/// Changes parts database `id` in the server (CLD-039): `edit` runs on a copy of the current
/// revision through the parts session, with every rule of the desktop editor; the result is
/// the next revision.
async fn edit<T: Send + 'static>(
    s: AppState,
    h: HeaderMap,
    id: String,
    edit: impl FnOnce(&mut PartsDb) -> Result<T, String> + Send + 'static,
) -> Result<(RevisionedFile, T), ApiError> {
    let db = with(s.clone(), h.clone(), move |c, who| {
        revisions::may_change(&FILES, &who)?;
        revisions::find(c, &FILES, &who, &id)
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
            &FILES,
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
    let db = with(s, h, move |c, who| revisions::find(c, &FILES, &who, &id)).await?;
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
) -> Result<(StatusCode, axum::Json<RevisionedFile>), ApiError> {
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
) -> Result<axum::Json<RevisionedFile>, ApiError> {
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
) -> Result<axum::Json<RevisionedFile>, ApiError> {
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
) -> Result<axum::Json<RevisionedFile>, ApiError> {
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
