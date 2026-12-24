//! Cloud parts databases (T9.10, ADR-0149; spec CLD-038, CLD-039, PART-038): whole database
//! files in revisions, created online or uploaded, and parts edited in the server through the
//! desktop editor's own session and rules.

use axum::body::Body;
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use seized_core::cloud::{Accessories, NewRevisionedFile, PartEdit, PartRow, RevisionedFile};
use seized_core::command::Change;
use seized_core::object::ObjectId;
use seized_core::part_structure::{PLACEMENT_CLASS, PLACEMENT_NAME_KEY};
use seized_core::value::{Lang, Value};
use seized_i18n::I18n;
use seized_store::parts_store::PartsDb;
use serde::{Deserialize, Serialize};

use self::sheet::{Field, RowTable, SheetTab, Shown, Step};

use crate::revisions::{self, Kind, Revision, next_revision};
use crate::storage::{Incoming, Received, bad, blob, hash_file, not_found};
use crate::{ApiError, AppState, internal, with};

pub(crate) mod sheet;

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
/// the next revision. `seen` is the revision the change was made on, when the
/// caller names one: another is refused.
async fn edit<T: Send + 'static>(
    s: AppState,
    h: HeaderMap,
    id: String,
    seen: Option<i64>,
    edit: impl FnOnce(&mut PartsDb) -> Result<T, String> + Send + 'static,
) -> Result<(RevisionedFile, T), ApiError> {
    let db = with(s.clone(), h.clone(), move |c, who| {
        revisions::may_change(&FILES, &who)?;
        let db = revisions::find(c, &FILES, &who, &id)?;
        if seen.is_some_and(|r| r != db.revision) {
            return Err(revisions::conflict(&FILES, db.revision));
        }
        Ok(db)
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

fn part_id(p: &PartsDb, number: &str, variant: &str) -> Result<ObjectId, String> {
    seized_core::parts::find(&p.session.doc, number.trim(), variant.trim())
        .map(|o| o.id)
        .ok_or_else(|| format!("There is no part {number} ({variant})"))
}

pub(crate) async fn list_parts(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<axum::Json<Vec<PartRow>>, ApiError> {
    read(s, h, id, |p, _| {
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
}

/// What `read` finds in database `id`, for every member of the organization.
async fn read<T: Send + 'static>(
    s: AppState,
    h: HeaderMap,
    id: String,
    read: impl FnOnce(&PartsDb, &RevisionedFile) -> Result<T, ApiError> + Send + 'static,
) -> Result<T, ApiError> {
    let dir = s.dir.clone();
    let db = with(s, h, move |c, who| revisions::find(c, &FILES, &who, &id)).await?;
    tokio::task::spawn_blocking(move || {
        // Read from a copy: SQLite may write beside a file it opens, and a blob is never
        // touched once stored.
        let copy = Incoming::new(&dir)?;
        std::fs::copy(blob(&dir, &db.sha256), &copy.path).map_err(internal)?;
        let p = PartsDb::open(&copy.path, true).map_err(internal)?;
        read(&p, &db)
    })
    .await
    .map_err(internal)?
}

fn language(code: &str) -> Lang {
    Lang(match code.trim() {
        "" => "en".into(),
        l => l.into(),
    })
}

// ---- The editor of the browser (T14.31; CLD-039) ----

/// A part with the tabs of the editor.
#[derive(Debug, Serialize)]
pub(crate) struct PartSheet {
    revision: i64,
    number: String,
    variant: String,
    accessory: bool,
    properties: Vec<Field>,
    tables: Vec<RowTable>,
    /// Why the part cannot stay as it is.
    problems: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct WhichSheet {
    number: String,
    #[serde(default)]
    variant: String,
    #[serde(default)]
    language: String,
}

/// `GET /parts-databases/{id}/sheet?number=…&variant=…&language=…`.
pub(crate) async fn sheet(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    Query(w): Query<WhichSheet>,
) -> Result<axum::Json<PartSheet>, ApiError> {
    read(s, h, id, move |p, db| {
        let doc = &p.session.doc;
        let part = seized_core::parts::find(doc, w.number.trim(), w.variant.trim())
            .ok_or_else(|| not_found("There is no such part"))?;
        let shown = Shown::new(&w.language);
        Ok(axum::Json(PartSheet {
            revision: db.revision,
            number: w.number.trim().into(),
            variant: w.variant.trim().into(),
            accessory: seized_core::part_structure::is_accessory(part),
            properties: shown.fields(&p.session.registry, doc, part),
            tables: [
                SheetTab::Templates,
                SheetTab::Accessories,
                SheetTab::Drilling,
            ]
            .into_iter()
            .map(|t| shown.table(&p.session, part.id, t))
            .collect(),
            problems: seized_core::parts::check(doc, part),
        }))
    })
    .await
}

/// A change of a part, made on the revision its page showed.
#[derive(Debug, Deserialize)]
pub(crate) struct SheetEdit {
    number: String,
    variant: String,
    #[serde(default)]
    language: String,
    revision: i64,
    steps: Vec<Step>,
}

/// `PUT /parts-databases/{id}/sheet`: the steps of one Save, all or none.
pub(crate) async fn change_sheet(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(e): axum::Json<SheetEdit>,
) -> Result<axum::Json<RevisionedFile>, ApiError> {
    let (db, ()) = edit(s, h, id, Some(e.revision), move |p| {
        let part = part_id(p, &e.number, &e.variant)?;
        sheet::run(&mut p.session, part, &e.steps, &language(&e.language))
    })
    .await?;
    Ok(axum::Json(db))
}

/// An accessory placement: positions of accessories measured from a reference point.
#[derive(Debug, Serialize)]
pub(crate) struct PlacementSheet {
    name: String,
    properties: Vec<Field>,
    table: RowTable,
}

#[derive(Debug, Deserialize)]
pub(crate) struct InLanguage {
    #[serde(default)]
    language: String,
}

/// `GET /parts-databases/{id}/placements?language=…`: all of them, by name.
pub(crate) async fn placements(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    Query(q): Query<InLanguage>,
) -> Result<axum::Json<Vec<PlacementSheet>>, ApiError> {
    read(s, h, id, move |p, _| {
        let doc = &p.session.doc;
        let shown = Shown::new(&q.language);
        let mut all: Vec<PlacementSheet> = doc
            .of_class(PLACEMENT_CLASS)
            .map(|o| PlacementSheet {
                name: o.text(PLACEMENT_NAME_KEY).into(),
                properties: shown.fields(&p.session.registry, doc, o),
                table: shown.table(&p.session, o.id, SheetTab::Placement),
            })
            .collect();
        all.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(axum::Json(all))
    })
    .await
}

#[derive(Debug, Deserialize)]
pub(crate) struct PlacementName {
    name: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct PlacementEdit {
    name: String,
    #[serde(default)]
    language: String,
    revision: i64,
    steps: Vec<Step>,
}

fn placement_id(p: &PartsDb, name: &str) -> Result<ObjectId, String> {
    seized_core::part_structure::placement(&p.session.doc, name)
        .map(|o| o.id)
        .ok_or_else(|| "There is no such accessory placement".into())
}

/// `POST /parts-databases/{id}/placements`: an empty accessory placement of a name.
pub(crate) async fn create_placement(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(n): axum::Json<PlacementName>,
) -> Result<(StatusCode, axum::Json<RevisionedFile>), ApiError> {
    let (db, ()) = edit(s, h, id, None, move |p| {
        let name = n.name.trim();
        if name.is_empty() {
            return Err("An accessory placement needs a name".into());
        }
        if placement_id(p, name).is_ok() {
            return Err("There is an accessory placement of this name".into());
        }
        let (_, mut insert) = seized_core::part_structure::new_placement(&p.session.doc, p.root);
        if let Change::Insert(o) = &mut insert {
            o.props
                .insert_raw(PLACEMENT_NAME_KEY, 0, Value::Text(name.into()));
        }
        sheet::commit(&mut p.session, vec![insert])
    })
    .await?;
    Ok((StatusCode::CREATED, axum::Json(db)))
}

/// `PUT /parts-databases/{id}/placements`.
pub(crate) async fn change_placement(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(e): axum::Json<PlacementEdit>,
) -> Result<axum::Json<RevisionedFile>, ApiError> {
    let (db, ()) = edit(s, h, id, Some(e.revision), move |p| {
        let placement = placement_id(p, &e.name)?;
        sheet::run(&mut p.session, placement, &e.steps, &language(&e.language))
    })
    .await?;
    Ok(axum::Json(db))
}

/// `DELETE /parts-databases/{id}/placements?name=…`.
pub(crate) async fn delete_placement(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    Query(n): Query<PlacementName>,
) -> Result<axum::Json<RevisionedFile>, ApiError> {
    let (db, ()) = edit(s, h, id, None, move |p| {
        let placement = placement_id(p, &n.name)?;
        let changes = seized_core::parts::delete(&p.session.doc, &[placement])?;
        sheet::commit(&mut p.session, changes)
    })
    .await?;
    Ok(axum::Json(db))
}

/// An exact function definition a template can take.
#[derive(Debug, Serialize)]
pub(crate) struct Definition {
    key: String,
    name: String,
    path: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct FindDefinition {
    #[serde(default)]
    find: String,
    #[serde(default)]
    language: String,
}

/// How many definitions a search answers with.
const DEFINITIONS: usize = 100;

/// `GET /function-definitions?find=…&language=…`: the exact definitions of the delivered
/// library whose names hold every word.
pub(crate) async fn definitions(
    State(s): State<AppState>,
    h: HeaderMap,
    Query(q): Query<FindDefinition>,
) -> Result<axum::Json<Vec<Definition>>, ApiError> {
    with(s, h, |_, _| Ok(())).await?;
    let names = I18n::new(&language(&q.language).0);
    let words: Vec<String> = q.find.split_whitespace().map(str::to_lowercase).collect();
    Ok(axum::Json(
        seized_core::function_definitions::library()
            .definitions
            .iter()
            .filter(|d| !d.general && !d.deprecated)
            .map(|d| Definition {
                key: d.key.clone(),
                name: names.tr(d.name()).into(),
                path: d.path[..4]
                    .iter()
                    .map(|n| names.tr(n))
                    .collect::<Vec<_>>()
                    .join(" / "),
            })
            .filter(|d| {
                let text = format!("{} {}", d.path, d.name).to_lowercase();
                words.iter().all(|w| text.contains(w))
            })
            .take(DEFINITIONS)
            .collect(),
    ))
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
    let (db, ()) = edit(s, h, id, None, move |p| {
        let (part, insert) =
            seized_core::parts::new_part(&p.session.doc, p.root, &e.number, &e.variant)?;
        p.session
            .commit("Create part", vec![insert])
            .map_err(|e| e.to_string())?;
        let changes =
            sheet::value_changes(&p.session, part, &e.properties, &language(&e.language))?;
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
    let (db, ()) = edit(s, h, id, None, move |p| {
        let part = part_id(p, &e.number, &e.variant)?;
        let changes =
            sheet::value_changes(&p.session, part, &e.properties, &language(&e.language))?;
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
    let (db, ()) = edit(s, h, id, None, move |p| {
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
    let (db, ()) = edit(s, h, id, None, move |p| {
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
