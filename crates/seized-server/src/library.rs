//! The cloud parts library (T9.11, ADR-0150; spec CLD-060 … CLD-069): elements with draft
//! and released content, collections, documents, saved filters and settings.
//!
//! Every read goes through [`seen`]: a Designer sees an element's draft when there is one, a
//! User sees the release only, and an element never released is hidden from Users.

pub(crate) mod editing;
pub(crate) mod import;

use axum::body::Body;
use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use rusqlite::{Connection, OptionalExtension, params};
use seized_core::cloud::{
    Collection, CollectionEdit, Duplicate, ElementContent, ElementKind, ElementState,
    LibraryElement, LibraryEntry, LibrarySearch, LibrarySettings, NewElement, Release, SavedFilter,
    SortBy,
};
use seized_core::cloud_access::Role;
use seized_core::cloud_library as rules;

use crate::storage::{bad, blob, collect, not_found, receive, send_blob};
use crate::{ApiError, AppState, Caller, forbidden, internal, now, with};

use editing::Known;

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS library_elements (
    id TEXT PRIMARY KEY, organization TEXT NOT NULL REFERENCES organizations(id),
    kind TEXT NOT NULL, key TEXT NOT NULL, variant TEXT NOT NULL,
    draft TEXT, released TEXT, problems TEXT NOT NULL,
    created INTEGER NOT NULL, modified INTEGER NOT NULL, author TEXT NOT NULL,
    released_at INTEGER,
    UNIQUE (organization, kind, key, variant));
CREATE TABLE IF NOT EXISTS library_collections (
    id TEXT PRIMARY KEY, organization TEXT NOT NULL REFERENCES organizations(id),
    name TEXT NOT NULL, description TEXT NOT NULL, shared INTEGER NOT NULL,
    UNIQUE (organization, name));
CREATE TABLE IF NOT EXISTS library_collection_parts (
    collection TEXT NOT NULL REFERENCES library_collections(id) ON DELETE CASCADE,
    part TEXT NOT NULL, PRIMARY KEY (collection, part));
CREATE TABLE IF NOT EXISTS library_settings (
    account TEXT PRIMARY KEY REFERENCES accounts(id), comma INTEGER NOT NULL,
    places INTEGER NOT NULL, columns TEXT NOT NULL DEFAULT '[]');
CREATE TABLE IF NOT EXISTS library_versions (
    element TEXT NOT NULL REFERENCES library_elements(id) ON DELETE CASCADE,
    number INTEGER NOT NULL, released INTEGER NOT NULL, author TEXT NOT NULL,
    PRIMARY KEY (element, number));
CREATE TABLE IF NOT EXISTS library_properties (
    organization TEXT NOT NULL REFERENCES organizations(id), name TEXT NOT NULL,
    definition TEXT NOT NULL, PRIMARY KEY (organization, name));
CREATE TABLE IF NOT EXISTS library_filters (
    account TEXT NOT NULL REFERENCES accounts(id), name TEXT NOT NULL, search TEXT NOT NULL,
    PRIMARY KEY (account, name));
";

/// The columns the browser pages added (T14.31).
pub(crate) fn upgrade(c: &Connection) -> Result<(), String> {
    crate::add_columns(
        c,
        "library_settings",
        &[("columns", "TEXT NOT NULL DEFAULT '[]'")],
    )
}

/// Library Designers are the data-management Designers and Admins (ADR-0150).
fn designer(who: &Caller) -> bool {
    who.role >= Role::Designer
}

fn must_design(who: &Caller, what: &str) -> Result<(), ApiError> {
    if designer(who) {
        Ok(())
    } else {
        Err(forbidden(what))
    }
}

fn kind_text(k: ElementKind) -> &'static str {
    match k {
        ElementKind::Part => "part",
        ElementKind::Document => "document",
        ElementKind::AccessoryList => "accessory_list",
        ElementKind::Placement => "placement",
    }
}

fn kind_of(s: &str) -> ElementKind {
    match s {
        "document" => ElementKind::Document,
        "accessory_list" => ElementKind::AccessoryList,
        "placement" => ElementKind::Placement,
        _ => ElementKind::Part,
    }
}

/// An element as stored: both contents.
#[derive(Debug, Clone)]
struct Stored {
    id: String,
    kind: ElementKind,
    key: String,
    variant: String,
    draft: Option<ElementContent>,
    released: Option<ElementContent>,
    problems: Vec<String>,
    created: i64,
    modified: i64,
    author: String,
    released_at: Option<i64>,
    /// How often it was released.
    releases: i64,
}

/// An element released before releases were counted had one.
const COLUMNS: &str =
    "id, kind, key, variant, draft, released, problems, created, modified, author, released_at,
     MAX(released IS NOT NULL, COALESCE((SELECT MAX(number) FROM library_versions
         WHERE element = library_elements.id), 0))";

fn json<T: serde::de::DeserializeOwned>(text: Option<String>) -> Option<T> {
    text.and_then(|t| serde_json::from_str(&t).ok())
}

fn stored(r: &rusqlite::Row<'_>) -> rusqlite::Result<Stored> {
    Ok(Stored {
        id: r.get(0)?,
        kind: kind_of(&r.get::<_, String>(1)?),
        key: r.get(2)?,
        variant: r.get(3)?,
        draft: json(r.get(4)?),
        released: json(r.get(5)?),
        problems: json(Some(r.get(6)?)).unwrap_or_default(),
        created: r.get(7)?,
        modified: r.get(8)?,
        author: r.get(9)?,
        released_at: r.get(10)?,
        releases: r.get(11)?,
    })
}

/// The element as `who` sees it (ADR-0150), none when hidden from them.
fn seen(who: &Caller, s: &Stored) -> Option<LibraryElement> {
    seen_as(designer(who), s)
}

/// The element as a Designer (`drafts`) or a User sees it.
fn seen_as(drafts: bool, s: &Stored) -> Option<LibraryElement> {
    let (content, state) = match (&s.draft, &s.released) {
        (Some(d), _) if drafts => (d.clone(), ElementState::Draft),
        // A User sees the release, also of an element a Designer is editing.
        (_, Some(r)) => (r.clone(), ElementState::Released),
        _ => return None,
    };
    Some(LibraryElement {
        id: s.id.clone(),
        kind: s.kind,
        key: s.key.clone(),
        variant: s.variant.clone(),
        state,
        version: rules::version(s.releases, state == ElementState::Draft),
        content,
        // What is wrong with a draft is told to whoever sees the draft.
        problems: match state {
            ElementState::Draft => s.problems.clone(),
            ElementState::Released => Vec::new(),
        },
        created: s.created,
        modified: s.modified,
        author: s.author.clone(),
        released: s.released_at,
    })
}

fn all(c: &Connection, org: &str) -> Result<Vec<Stored>, ApiError> {
    let mut q = c
        .prepare(&format!(
            "SELECT {COLUMNS} FROM library_elements WHERE organization = ?1"
        ))
        .map_err(internal)?;
    q.query_map(params![org], stored)
        .map_err(internal)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(internal)
}

fn element(c: &Connection, who: &Caller, id: &str) -> Result<Stored, ApiError> {
    c.query_row(
        &format!("SELECT {COLUMNS} FROM library_elements WHERE id = ?1 AND organization = ?2"),
        params![id, who.organization],
        stored,
    )
    .optional()
    .map_err(internal)?
    .filter(|s| seen(who, s).is_some())
    .ok_or_else(|| not_found("No such library element"))
}

fn part<'a>(elements: &'a [Stored], e: &LibraryEntry) -> Option<&'a Stored> {
    elements
        .iter()
        .find(|s| s.kind == ElementKind::Part && s.key == e.part && s.variant == e.variant)
}

/// The content a part has now: its draft, or its release.
fn current(s: &Stored) -> Option<&ElementContent> {
    s.draft.as_ref().or(s.released.as_ref())
}

fn text(v: &impl serde::Serialize) -> Result<String, ApiError> {
    serde_json::to_string(v).map_err(internal)
}

fn write_draft(
    c: &Connection,
    who: &Caller,
    s: &Stored,
    content: &ElementContent,
    known: &mut Known,
) -> Result<(), ApiError> {
    let problems = known.check(s.kind, &s.key, &s.variant, content)?;
    c.execute(
        "UPDATE library_elements SET draft = ?2, problems = ?3, modified = ?4, author = ?5
         WHERE id = ?1",
        params![
            s.id,
            text(content)?,
            text(&problems)?,
            now(),
            who.account.id
        ],
    )
    .map_err(internal)?;
    Ok(())
}

fn insert(
    c: &Connection,
    who: &Caller,
    kind: ElementKind,
    key: &str,
    variant: &str,
    content: &ElementContent,
    known: &mut Known,
) -> Result<String, ApiError> {
    let problems = known.check(kind, key, variant, content)?;
    let id = uuid::Uuid::new_v4().to_string();
    let t = now();
    c.execute(
        "INSERT INTO library_elements (id, organization, kind, key, variant, draft, released,
         problems, created, modified, author) VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, ?7, ?8, ?8, ?9)",
        params![
            id,
            who.organization,
            kind_text(kind),
            key,
            variant,
            text(content)?,
            text(&problems)?,
            t,
            who.account.id
        ],
    )
    .map_err(|e| match e {
        rusqlite::Error::SqliteFailure(f, _) if f.code == rusqlite::ErrorCode::ConstraintViolation => {
            ApiError(StatusCode::CONFLICT, format!("{key} {variant} exists in the library"))
        }
        e => internal(e),
    })?;
    Ok(id)
}

fn key_and_variant(
    kind: ElementKind,
    key: &str,
    variant: &str,
) -> Result<(String, String), ApiError> {
    Ok(match kind {
        ElementKind::Part => (
            key.trim().to_string(),
            rules::variant(variant).map_err(bad)?,
        ),
        ElementKind::Document => (rules::document_name(key).map_err(bad)?, String::new()),
        _ => (key.trim().to_string(), String::new()),
    })
}

fn view(c: &Connection, who: &Caller, id: &str) -> Result<axum::Json<LibraryElement>, ApiError> {
    let s = element(c, who, id)?;
    seen(who, &s)
        .map(axum::Json)
        .ok_or_else(|| not_found("No such library element"))
}

/// `POST /library/elements`: a new element, a Draft (CLD-062, CLD-069).
pub(crate) async fn create(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<NewElement>,
) -> Result<(StatusCode, axum::Json<LibraryElement>), ApiError> {
    with(s, h, move |c, who| {
        must_design(&who, "create library elements")?;
        if n.kind == ElementKind::Part && n.key.trim().is_empty() {
            return Err(bad("A part needs a part number"));
        }
        let (key, variant) = key_and_variant(n.kind, &n.key, &n.variant)?;
        // A file is uploaded, never named: the name of another one would open it.
        let content = ElementContent {
            document: None,
            ..n.content
        };
        let id = insert(
            c,
            &who,
            n.kind,
            &key,
            &variant,
            &content,
            &mut Known::load(c, &who.organization)?,
        )?;
        Ok((StatusCode::CREATED, view(c, &who, &id)?))
    })
    .await
}

/// `PUT /library/elements/{id}`: new content; a released element becomes a Draft (CLD-063).
pub(crate) async fn edit(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(content): axum::Json<ElementContent>,
) -> Result<axum::Json<LibraryElement>, ApiError> {
    with(s, h, move |c, who| {
        must_design(&who, "edit library elements")?;
        let e = element(c, &who, &id)?;
        // As in [`create`].
        let content = ElementContent {
            document: current(&e).and_then(|c| c.document.clone()),
            ..content
        };
        write_draft(
            c,
            &who,
            &e,
            &content,
            &mut Known::load(c, &who.organization)?,
        )?;
        view(c, &who, &id)
    })
    .await
}

/// The unreleased elements `content` refers to: parts by number and variant.
fn unreleased_references<'a>(elements: &'a [Stored], content: &ElementContent) -> Vec<&'a Stored> {
    content
        .entries
        .iter()
        .filter_map(|e| part(elements, e))
        .filter(|s| s.released.is_none() || s.draft.is_some())
        .collect()
}

fn release_one(c: &Connection, who: &Caller, s: &Stored) -> Result<(), ApiError> {
    let Some(draft) = &s.draft else {
        return Ok(());
    };
    if !s.problems.is_empty() {
        return Err(bad(format!(
            "{} is Invalid and cannot be released: {}",
            s.key,
            s.problems.join("; ")
        )));
    }
    c.execute(
        "UPDATE library_elements SET released = ?2, draft = NULL, released_at = ?3,
         modified = ?3, author = ?4 WHERE id = ?1",
        params![s.id, text(draft)?, now(), who.account.id],
    )
    .map_err(internal)?;
    c.execute(
        "INSERT INTO library_versions (element, number, released, author) VALUES (?1, ?2, ?3, ?4)",
        params![s.id, s.releases + 1, now(), who.account.id],
    )
    .map_err(internal)?;
    Ok(())
}

/// `POST /library/elements/{id}/release` (CLD-062): refused while what it refers to is
/// unreleased, naming it; with `all`, that is released too.
pub(crate) async fn release(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(r): axum::Json<Release>,
) -> Result<axum::Json<LibraryElement>, ApiError> {
    let dir = s.dir.clone();
    with(s, h, move |c, who| {
        must_design(&who, "release library elements")?;
        let e = element(c, &who, &id)?;
        let elements = all(c, &who.organization)?;
        let pending: Vec<Stored> = current(&e)
            .map(|content| unreleased_references(&elements, content))
            .unwrap_or_default()
            .into_iter()
            .cloned()
            .collect();
        if !pending.is_empty() && !r.all {
            let names: Vec<String> = pending
                .iter()
                .map(|p| format!("{} ({})", p.key, p.variant))
                .collect();
            return Err(ApiError(
                StatusCode::CONFLICT,
                format!("Release these first, or release all: {}", names.join(", ")),
            ));
        }
        let tx = c.unchecked_transaction().map_err(internal)?;
        for p in &pending {
            release_one(&tx, &who, p)?;
        }
        release_one(&tx, &who, &e)?;
        tx.commit().map_err(internal)?;
        // The file of the release before: only documents have one, and nothing refers to them.
        collect_document(c, &dir, e.released.as_ref())?;
        view(c, &who, &id)
    })
    .await
}

/// `POST /library/elements/{id}/discard`: back to the last release (CLD-062).
pub(crate) async fn discard(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<axum::Json<LibraryElement>, ApiError> {
    let dir = s.dir.clone();
    with(s, h, move |c, who| {
        must_design(&who, "discard drafts")?;
        let e = element(c, &who, &id)?;
        if e.released.is_none() {
            return Err(bad(
                "The element was never released: there is nothing to go back to",
            ));
        }
        c.execute(
            "UPDATE library_elements SET draft = NULL, problems = '[]', modified = ?2
             WHERE id = ?1",
            params![id, now()],
        )
        .map_err(internal)?;
        collect_document(c, &dir, e.draft.as_ref())?;
        view(c, &who, &id)
    })
    .await
}

/// Removes the file of `content`, which its element no longer has, unless another one has it.
fn collect_document(
    c: &Connection,
    dir: &std::path::Path,
    content: Option<&ElementContent>,
) -> Result<(), ApiError> {
    match content.and_then(|c| c.document.as_ref()) {
        Some(sha) => collect(c, dir, sha),
        None => Ok(()),
    }
}

fn collections_holding(c: &Connection, org: &str, part: &str) -> Result<Vec<String>, ApiError> {
    let mut q = c
        .prepare(
            "SELECT k.id FROM library_collections k JOIN library_collection_parts p
             ON p.collection = k.id WHERE k.organization = ?1 AND p.part = ?2",
        )
        .map_err(internal)?;
    q.query_map(params![org, part], |r| r.get(0))
        .map_err(internal)?
        .collect::<Result<Vec<String>, _>>()
        .map_err(internal)
}

/// `POST /library/elements/{id}/duplicate`: a Draft copy under a new key (CLD-062).
pub(crate) async fn duplicate(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(d): axum::Json<Duplicate>,
) -> Result<(StatusCode, axum::Json<LibraryElement>), ApiError> {
    with(s, h, move |c, who| {
        must_design(&who, "duplicate library elements")?;
        let e = element(c, &who, &id)?;
        let content = current(&e).cloned().unwrap_or_default();
        let (key, variant) = key_and_variant(e.kind, &d.key, &e.variant)?;
        let new = insert(c, &who, e.kind, &key, &variant, &content, &mut Known::load(c, &who.organization)?)?;
        if d.keep_collections && e.kind == ElementKind::Part {
            for k in collections_holding(c, &who.organization, &e.key)? {
                c.execute(
                    "INSERT OR IGNORE INTO library_collection_parts (collection, part) VALUES (?1, ?2)",
                    params![k, key],
                )
                .map_err(internal)?;
            }
        }
        Ok((StatusCode::CREATED, view(c, &who, &new)?))
    })
    .await
}

/// `DELETE /library/elements/{id}` (CLD-062): a part only when no collection holds it;
/// references to it stay as names.
pub(crate) async fn delete(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<StatusCode, ApiError> {
    let dir = s.dir.clone();
    with(s, h, move |c, who| {
        must_design(&who, "delete library elements")?;
        let e = element(c, &who, &id)?;
        if e.kind == ElementKind::Part {
            let variants: i64 = c
                .query_row(
                    "SELECT COUNT(*) FROM library_elements WHERE organization = ?1
                     AND kind = 'part' AND key = ?2",
                    params![who.organization, e.key],
                    |r| r.get(0),
                )
                .map_err(internal)?;
            // The part leaves the library with its last variant.
            if variants == 1 && !collections_holding(c, &who.organization, &e.key)?.is_empty() {
                return Err(ApiError(
                    StatusCode::CONFLICT,
                    format!(
                        "{} is in a collection: remove it from the collection first",
                        e.key
                    ),
                ));
            }
        }
        c.execute("DELETE FROM library_elements WHERE id = ?1", params![id])
            .map_err(internal)?;
        collect_document(c, &dir, e.draft.as_ref())?;
        collect_document(c, &dir, e.released.as_ref())?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `PUT /library/documents/{name}`: a document's file (CLD-068), creating its element or
/// making it a Draft.
pub(crate) async fn upload_document(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(name): UrlPath<String>,
    body: Body,
) -> Result<axum::Json<LibraryElement>, ApiError> {
    let name = rules::document_name(&name).map_err(bad)?;
    with(s.clone(), h.clone(), |_, who| {
        must_design(&who, "add documents")
    })
    .await?;
    let (incoming, sha, _) = receive(&s, &h, body).await?;
    let dir = s.dir.clone();
    with(s, h, move |c, who| {
        must_design(&who, "add documents")?;
        incoming.store(&dir, &sha)?;
        let existing: Option<Stored> = c
            .query_row(
                &format!(
                    "SELECT {COLUMNS} FROM library_elements WHERE organization = ?1
                     AND kind = 'document' AND key = ?2"
                ),
                params![who.organization, name],
                stored,
            )
            .optional()
            .map_err(internal)?;
        let id = match existing {
            Some(e) => {
                let mut content = current(&e).cloned().unwrap_or_default();
                content.document = Some(sha.clone());
                write_draft(
                    c,
                    &who,
                    &e,
                    &content,
                    &mut Known::load(c, &who.organization)?,
                )?;
                collect_document(c, &dir, e.draft.as_ref())?;
                e.id
            }
            None => insert(
                c,
                &who,
                ElementKind::Document,
                &name,
                "",
                &ElementContent {
                    document: Some(sha.clone()),
                    ..Default::default()
                },
                &mut Known::load(c, &who.organization)?,
            )?,
        };
        view(c, &who, &id)
    })
    .await
}

/// `GET /library/elements/{id}/document`: the document's file as the caller sees it.
pub(crate) async fn download_document(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<Response, ApiError> {
    let dir = s.dir.clone();
    let (file, name) = with(s, h, move |c, who| {
        let e = element(c, &who, &id)?;
        let shown = seen(&who, &e).ok_or_else(|| not_found("No such library element"))?;
        let sha = shown
            .content
            .document
            .ok_or_else(|| not_found("The element has no file"))?;
        let f = std::fs::File::open(blob(&dir, &sha)).map_err(internal)?;
        Ok((f, e.key))
    })
    .await?;
    let size = file.metadata().map(|m| m.len()).unwrap_or(0);
    let shown = name.rsplit('/').next().unwrap_or(&name).to_string();
    Ok(send_blob(file, size, &shown, true))
}

fn collection_parts(c: &Connection, id: &str) -> Result<Vec<String>, ApiError> {
    let mut q = c
        .prepare("SELECT part FROM library_collection_parts WHERE collection = ?1 ORDER BY part")
        .map_err(internal)?;
    q.query_map(params![id], |r| r.get(0))
        .map_err(internal)?
        .collect::<Result<Vec<String>, _>>()
        .map_err(internal)
}

fn collections_seen(c: &Connection, who: &Caller) -> Result<Vec<Collection>, ApiError> {
    let mut q = c
        .prepare(
            "SELECT id, name, description, shared FROM library_collections
             WHERE organization = ?1 ORDER BY name",
        )
        .map_err(internal)?;
    let rows: Vec<(String, String, String, bool)> = q
        .query_map(params![who.organization], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, i64>(3)? != 0))
        })
        .map_err(internal)?
        .collect::<Result<_, _>>()
        .map_err(internal)?;
    let elements = all(c, &who.organization)?;
    rows.into_iter()
        .filter(|(_, _, _, shared)| *shared || designer(who))
        .map(|(id, name, description, shared)| {
            // CLD-066 AC: a User sees a shared collection's released parts only.
            let parts = collection_parts(c, &id)?
                .into_iter()
                .filter(|p| {
                    elements.iter().any(|e| {
                        e.kind == ElementKind::Part && &e.key == p && seen(who, e).is_some()
                    })
                })
                .collect();
            Ok(Collection {
                id,
                name,
                description,
                shared,
                parts,
            })
        })
        .collect()
}

pub(crate) async fn list_collections(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Vec<Collection>>, ApiError> {
    with(s, h, |c, who| collections_seen(c, &who).map(axum::Json)).await
}

fn write_collection(c: &Connection, id: &str, parts: &[String]) -> Result<(), ApiError> {
    c.execute(
        "DELETE FROM library_collection_parts WHERE collection = ?1",
        params![id],
    )
    .map_err(internal)?;
    for p in parts {
        c.execute(
            "INSERT OR IGNORE INTO library_collection_parts (collection, part) VALUES (?1, ?2)",
            params![id, p.trim()],
        )
        .map_err(internal)?;
    }
    Ok(())
}

fn collection_named(c: &Connection, who: &Caller, id: &str) -> Result<Collection, ApiError> {
    collections_seen(c, who)?
        .into_iter()
        .find(|k| k.id == id)
        .ok_or_else(|| not_found("No such collection"))
}

fn make_collection(
    c: &Connection,
    who: &Caller,
    e: &CollectionEdit,
) -> Result<Collection, ApiError> {
    let name = crate::storage::check_name(&e.name)?.to_string();
    let id = uuid::Uuid::new_v4().to_string();
    c.execute(
        "INSERT INTO library_collections (id, organization, name, description, shared)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![id, who.organization, name, e.description.trim(), e.shared],
    )
    .map_err(|_| ApiError(StatusCode::CONFLICT, format!("A collection {name} exists")))?;
    write_collection(c, &id, &e.parts)?;
    collection_named(c, who, &id)
}

/// `POST /library/collections` (CLD-066).
pub(crate) async fn create_collection(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(e): axum::Json<CollectionEdit>,
) -> Result<(StatusCode, axum::Json<Collection>), ApiError> {
    with(s, h, move |c, who| {
        must_design(&who, "create collections")?;
        Ok((
            StatusCode::CREATED,
            axum::Json(make_collection(c, &who, &e)?),
        ))
    })
    .await
}

/// `PUT /library/collections/{id}`: name, description, sharing and parts (CLD-066); parts
/// removed stay in the library.
pub(crate) async fn edit_collection(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(e): axum::Json<CollectionEdit>,
) -> Result<axum::Json<Collection>, ApiError> {
    with(s, h, move |c, who| {
        must_design(&who, "edit collections")?;
        collection_named(c, &who, &id)?;
        let name = crate::storage::check_name(&e.name)?.to_string();
        c.execute(
            "UPDATE library_collections SET name = ?2, description = ?3, shared = ?4 WHERE id = ?1",
            params![id, name, e.description.trim(), e.shared],
        )
        .map_err(|_| ApiError(StatusCode::CONFLICT, format!("A collection {name} exists")))?;
        write_collection(c, &id, &e.parts)?;
        collection_named(c, &who, &id).map(axum::Json)
    })
    .await
}

/// `DELETE /library/collections/{id}` (CLD-066): its parts stay in the library.
pub(crate) async fn delete_collection(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<StatusCode, ApiError> {
    with(s, h, move |c, who| {
        must_design(&who, "delete collections")?;
        collection_named(c, &who, &id)?;
        c.execute("DELETE FROM library_collections WHERE id = ?1", params![id])
            .map_err(internal)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `POST /library/collections/{id}/release`: every part of the collection and what they refer
/// to (CLD-062).
pub(crate) async fn release_collection(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<axum::Json<Collection>, ApiError> {
    with(s, h, move |c, who| {
        must_design(&who, "release parts")?;
        let k = collection_named(c, &who, &id)?;
        let elements = all(c, &who.organization)?;
        let tx = c.unchecked_transaction().map_err(internal)?;
        for e in elements
            .iter()
            .filter(|e| e.kind == ElementKind::Part && k.parts.contains(&e.key))
        {
            if let Some(content) = current(e) {
                for r in unreleased_references(&elements, content) {
                    release_one(&tx, &who, r)?;
                }
            }
            release_one(&tx, &who, e)?;
        }
        tx.commit().map_err(internal)?;
        collection_named(c, &who, &id).map(axum::Json)
    })
    .await
}

fn has(content: &ElementContent, key: &str, wanted: &str) -> bool {
    wanted.trim().is_empty()
        || content
            .properties
            .get(key)
            .is_some_and(|v| v.eq_ignore_ascii_case(wanted.trim()))
}

/// `POST /library/search` (CLD-061): what the caller sees, filtered and sorted.
pub(crate) async fn search(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(q): axum::Json<LibrarySearch>,
) -> Result<axum::Json<Vec<LibraryElement>>, ApiError> {
    with(s, h, move |c, who| {
        let members = match &q.collection {
            Some(k) => Some(collection_named(c, &who, k)?.parts),
            None => None,
        };
        let text = q.text.trim().to_lowercase();
        let mut out: Vec<LibraryElement> = all(c, &who.organization)?
            .iter()
            .filter_map(|s| seen_as(designer(&who) && !q.released_only, s))
            .filter(|e| q.kind.is_none_or(|k| k == e.kind))
            .filter(|e| members.as_ref().is_none_or(|m| m.contains(&e.key)))
            .filter(|e| {
                text.is_empty()
                    || e.key.to_lowercase().contains(&text)
                    || ["part.type_number", "part.erp_pdm_number_n_description"]
                        .iter()
                        .filter_map(|k| e.content.properties.get(*k))
                        .any(|v| v.to_lowercase().contains(&text))
            })
            .filter(|e| has(&e.content, "part.manufacturer", &q.manufacturer))
            .filter(|e| has(&e.content, "part.product_group", &q.product_group))
            .filter(|e| has(&e.content, "part.record_type", &q.record_type))
            .filter(|e| q.valid.is_none_or(|v| v == e.problems.is_empty()))
            .collect();
        match q.sort {
            SortBy::Created => out.sort_by_key(|e| e.created),
            SortBy::Modified => out.sort_by_key(|e| e.modified),
            SortBy::Name => out.sort_by(|a, b| {
                (a.key.to_lowercase(), &a.variant).cmp(&(b.key.to_lowercase(), &b.variant))
            }),
        }
        if q.descending {
            out.reverse();
        }
        Ok(axum::Json(out))
    })
    .await
}

/// `GET /library/settings` (CLD-060).
pub(crate) async fn get_settings(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<LibrarySettings>, ApiError> {
    with(s, h, |c, who| {
        Ok(axum::Json(
            c.query_row(
                "SELECT comma, places, columns FROM library_settings WHERE account = ?1",
                params![who.account.id],
                |r| {
                    Ok(LibrarySettings {
                        comma: r.get::<_, i64>(0)? != 0,
                        places: u8::try_from(r.get::<_, i64>(1)?).unwrap_or(2),
                        columns: json(Some(r.get(2)?)).unwrap_or_default(),
                    })
                },
            )
            .optional()
            .map_err(internal)?
            .unwrap_or_default(),
        ))
    })
    .await
}

/// `PUT /library/settings` (CLD-060).
pub(crate) async fn put_settings(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(v): axum::Json<LibrarySettings>,
) -> Result<axum::Json<LibrarySettings>, ApiError> {
    with(s, h, move |c, who| {
        if v.places > 6 {
            return Err(bad("At most six decimal places"));
        }
        if v.columns.len() > 20 {
            return Err(bad("At most twenty columns"));
        }
        c.execute(
            "INSERT INTO library_settings (account, comma, places, columns) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (account) DO UPDATE SET comma = ?2, places = ?3, columns = ?4",
            params![
                who.account.id,
                v.comma,
                i64::from(v.places),
                text(&v.columns)?
            ],
        )
        .map_err(internal)?;
        Ok(axum::Json(v))
    })
    .await
}

/// `GET /library/filters` (CLD-061).
pub(crate) async fn get_filters(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Vec<SavedFilter>>, ApiError> {
    with(s, h, |c, who| {
        let mut q = c
            .prepare("SELECT name, search FROM library_filters WHERE account = ?1 ORDER BY name")
            .map_err(internal)?;
        let rows: Vec<(String, String)> = q
            .query_map(params![who.account.id], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(internal)?
            .collect::<Result<_, _>>()
            .map_err(internal)?;
        Ok(axum::Json(
            rows.into_iter()
                .filter_map(|(name, search)| {
                    serde_json::from_str(&search)
                        .ok()
                        .map(|search| SavedFilter { name, search })
                })
                .collect(),
        ))
    })
    .await
}

/// `PUT /library/filters`: saves a filter under its name (CLD-061).
pub(crate) async fn put_filter(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(f): axum::Json<SavedFilter>,
) -> Result<StatusCode, ApiError> {
    with(s, h, move |c, who| {
        let name = crate::storage::check_name(&f.name)?.to_string();
        c.execute(
            "INSERT INTO library_filters (account, name, search) VALUES (?1, ?2, ?3)
             ON CONFLICT (account, name) DO UPDATE SET search = ?3",
            params![who.account.id, name, text(&f.search)?],
        )
        .map_err(internal)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

#[derive(Debug, serde::Deserialize)]
pub(crate) struct FilterName {
    name: String,
}

/// `DELETE /library/filters?name=…`.
pub(crate) async fn delete_filter(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::extract::Query(f): axum::extract::Query<FilterName>,
) -> Result<StatusCode, ApiError> {
    with(s, h, move |c, who| {
        c.execute(
            "DELETE FROM library_filters WHERE account = ?1 AND name = ?2",
            params![who.account.id, f.name],
        )
        .map_err(internal)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}
