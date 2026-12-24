//! Project storage (T9.9, ADR-0148; spec CLD-030 … CLD-037): projects and files in folders,
//! their content as blobs named by SHA-256, and what they are shared with.
//!
//! Large content never sits in memory: uploads are streamed into a temporary file while they
//! are hashed, downloads are streamed from the blob. The database lock is held only for the
//! checks and the bookkeeping around a transfer, never during one.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use axum::body::Body;
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::Response;
use http_body_util::BodyExt;
use rusqlite::{Connection, OptionalExtension, params};
use seized_core::cloud::{
    ExternalGrant, Grant, InvitedMember, Item, ItemKind, Move, MoveItem, Older, Progress, Removed,
    Rename, Shares, Subject, link_page,
};
use seized_core::cloud_access::{
    External, Op, Permission, Reach, Reaching, allowed, effective, may_reshare, role_allows,
};
use seized_core::cloud_accounts::{OrganizationKind, Product};
use serde::Serialize;
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;

use crate::{ApiError, AppState, Caller, forbidden, hash, internal, now, secret, with};

pub(crate) mod sharing;
mod unpack;

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS items (
    id TEXT PRIMARY KEY, organization TEXT NOT NULL REFERENCES organizations(id),
    folder TEXT NOT NULL REFERENCES folders(id), name TEXT NOT NULL, kind TEXT NOT NULL,
    size INTEGER NOT NULL, sha256 TEXT NOT NULL, author TEXT NOT NULL REFERENCES accounts(id),
    owner TEXT NOT NULL REFERENCES accounts(id), modified INTEGER NOT NULL,
    published INTEGER NOT NULL DEFAULT 0, format INTEGER,
    UNIQUE (folder, kind, name));
CREATE TABLE IF NOT EXISTS grants (
    item TEXT NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    account TEXT REFERENCES accounts(id), team TEXT REFERENCES teams(id),
    permission TEXT NOT NULL, until INTEGER);
CREATE TABLE IF NOT EXISTS links (
    hash TEXT PRIMARY KEY, item TEXT NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    email TEXT NOT NULL, access TEXT NOT NULL, until INTEGER);
";

/// The directory blobs live in.
fn blobs(dir: &Path) -> PathBuf {
    dir.join("blobs")
}

/// The file of the content with hash `sha`. What is no hash is no path either: it names a file
/// that is never there, whoever put it into a record.
pub(crate) fn blob(dir: &Path, sha: &str) -> PathBuf {
    let is_hash = sha.len() == 64 && sha.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    blobs(dir).join(if is_hash { sha } else { "none" })
}

fn kind_text(k: ItemKind) -> &'static str {
    match k {
        ItemKind::Project => "project",
        ItemKind::File => "file",
    }
}

fn kind_of(s: &str) -> ItemKind {
    if s == "project" {
        ItemKind::Project
    } else {
        ItemKind::File
    }
}

fn kind_of_segment(s: &str) -> Result<ItemKind, ApiError> {
    [ItemKind::Project, ItemKind::File]
        .into_iter()
        .find(|k| k.segment() == s)
        .ok_or_else(|| not_found("No such kind"))
}

fn permission_text(p: Permission) -> &'static str {
    match p {
        Permission::View => "View",
        Permission::Limited => "Limited",
        Permission::Edit => "Edit",
    }
}

fn permission_of(s: &str) -> Permission {
    match s {
        "Edit" => Permission::Edit,
        "Limited" => Permission::Limited,
        _ => Permission::View,
    }
}

fn external_text(e: External) -> &'static str {
    match e {
        External::View => "View",
        External::Download => "Download",
    }
}

fn external_of(s: &str) -> External {
    if s == "Download" {
        External::Download
    } else {
        External::View
    }
}

pub(crate) fn not_found(what: &str) -> ApiError {
    ApiError(StatusCode::NOT_FOUND, what.into())
}

pub(crate) fn bad(what: impl Into<String>) -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, what.into())
}

/// A name is one path segment of reasonable length without control characters.
pub(crate) fn check_name(name: &str) -> Result<&str, ApiError> {
    let n = name.trim();
    if n.is_empty()
        || n.len() > 255
        || n == "."
        || n == ".."
        || n.chars().any(|c| c.is_control() || c == '/' || c == '\\')
    {
        return Err(bad(format!("{name:?} is no valid name")));
    }
    Ok(n)
}

/// An item row before the caller's permission is added.
struct Row {
    item: Item,
    organization: String,
}

const ITEM_COLUMNS: &str = "id, folder, name, kind, size, sha256, author, owner, modified, published, format, organization,
    EXISTS (SELECT 1 FROM viewer_projects v WHERE v.item = items.id)";

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Row> {
    Ok(Row {
        item: Item {
            id: r.get(0)?,
            folder: r.get(1)?,
            name: r.get(2)?,
            kind: kind_of(&r.get::<_, String>(3)?),
            size: u64::try_from(r.get::<_, i64>(4)?).unwrap_or(0),
            sha256: r.get(5)?,
            author: r.get(6)?,
            owner: r.get(7)?,
            modified: r.get(8)?,
            published: r.get::<_, i64>(9)? != 0,
            viewer: r.get(12)?,
            format: r.get(10)?,
            permission: None,
        },
        organization: r.get(11)?,
    })
}

fn item_row(c: &Connection, id: &str) -> Result<Option<Row>, ApiError> {
    c.query_row(
        &format!("SELECT {ITEM_COLUMNS} FROM items WHERE id = ?1"),
        params![id],
        row,
    )
    .optional()
    .map_err(internal)
}

/// Item `id`, whoever asks.
pub(crate) fn stored_item(c: &Connection, id: &str) -> Result<Option<Item>, ApiError> {
    Ok(item_row(c, id)?.map(|r| r.item))
}

/// The folder `name` in `parent`, or at the top, made when it is missing.
pub(crate) fn folder(
    c: &Connection,
    who: &Caller,
    parent: Option<&str>,
    name: &str,
) -> Result<String, ApiError> {
    let there: Option<String> = c
        .query_row(
            "SELECT id FROM folders WHERE organization = ?1 AND parent IS ?2 AND name = ?3",
            params![who.organization, parent, name],
            |r| r.get(0),
        )
        .optional()
        .map_err(internal)?;
    if let Some(id) = there {
        return Ok(id);
    }
    let id = uuid::Uuid::new_v4().to_string();
    c.execute(
        "INSERT INTO folders (id, organization, parent, name, owner) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![id, who.organization, parent, name, who.account.id],
    )
    .map_err(internal)?;
    Ok(id)
}

/// Whether `folder` has something of `kind` called `name`.
pub(crate) fn holds(
    c: &Connection,
    folder: &str,
    kind: ItemKind,
    name: &str,
) -> Result<bool, ApiError> {
    c.query_row(
        "SELECT EXISTS (SELECT 1 FROM items WHERE folder = ?1 AND kind = ?2 AND name = ?3)",
        params![folder, kind_text(kind), name],
        |r| r.get(0),
    )
    .map_err(internal)
}

/// What reaches account `account` on item `item` owned by `owner` (CLD-029): ownership, the
/// grants to the account and to its teams, and for a project in a machine documentation what
/// they see of that (CLD-059), which opens it in the web viewer.
pub(crate) fn reach(
    c: &Connection,
    item: &str,
    owner: &str,
    account: &str,
) -> Result<Reach, ApiError> {
    let mut q = c
        .prepare(
            "SELECT permission, until FROM grants WHERE item = ?1 AND (account = ?2
             OR team IN (SELECT team FROM team_members WHERE account = ?2))
             UNION ALL SELECT 'Limited', NULL WHERE EXISTS (
                 SELECT 1 FROM doc_contents k JOIN doc_files f ON f.content = k.id
                 JOIN documentations d ON d.id = f.documentation
                 JOIN account_roles r ON r.account = ?2 AND r.product = ?3
                 WHERE k.item = ?1 AND (r.role = 'Admin'
                     OR (r.role = 'Designer' AND d.owner = ?2)
                     OR (r.role <> 'Guest' AND EXISTS (SELECT 1 FROM doc_shares s
                         WHERE s.documentation = d.id AND s.account = ?2))))",
        )
        .map_err(internal)?;
    let grants = q
        .query_map(params![item, account, Product::Documentation.key()], |r| {
            Ok(Reaching {
                permission: permission_of(&r.get::<_, String>(0)?),
                until: r.get(1)?,
            })
        })
        .map_err(internal)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(internal)?;
    Ok(Reach {
        owner: owner == account,
        grants,
    })
}

/// Item `id` as the caller may see it, after checking they may do `op` on it. An item the
/// caller may not see answers as missing, so its existence does not leak.
pub(crate) fn checked(
    c: &Connection,
    who: &Caller,
    id: &str,
    op: Op,
) -> Result<(Item, Reach), ApiError> {
    let missing = || not_found("No such project or file");
    let r = item_row(c, id)?.ok_or_else(missing)?;
    if r.organization != who.organization {
        return Err(missing());
    }
    let role = who.role;
    let reach = reach(c, id, &r.item.owner, &who.account.id)?;
    let t = now();
    if !allowed(role, &reach, Op::ViewDetails, t) {
        return Err(missing());
    }
    if !allowed(role, &reach, op, t) {
        return Err(forbidden(op_text(op)));
    }
    let mut item = r.item;
    item.permission = effective(role, &reach, t);
    Ok((item, reach))
}

fn op_text(op: Op) -> &'static str {
    match op {
        Op::Download => "download this",
        Op::Upload => "upload this",
        Op::Delete => "delete this",
        Op::Move => "move this",
        Op::Publish => "publish this",
        Op::GenerateOlderVersion => "generate older versions of this",
        Op::Share => "share this",
        Op::ViewSharedWith => "see what this is shared with",
        _ => "do this",
    }
}

/// Whether `org` has the folder `folder`.
pub(crate) fn folder_exists(c: &Connection, org: &str, folder: &str) -> Result<bool, ApiError> {
    c.query_row(
        "SELECT COUNT(*) FROM folders WHERE id = ?1 AND organization = ?2",
        params![folder, org],
        |r| r.get::<_, i64>(0),
    )
    .map(|n| n > 0)
    .map_err(internal)
}

/// Removes blob `sha` when nothing refers to it any more: no item, no parts database, no
/// configurator model, no master data file, no library document's draft or release, no
/// production order's 3D model. A blob still open for a download cannot be removed on every
/// system; it is then left behind, which costs space, not data.
pub(crate) fn collect(c: &Connection, dir: &Path, sha: &str) -> Result<(), ApiError> {
    let users: i64 = c
        .query_row(
            "SELECT (SELECT COUNT(*) FROM items WHERE sha256 = ?1)
                  + (SELECT COUNT(*) FROM parts_databases WHERE sha256 = ?1)
                  + (SELECT COUNT(*) FROM config_models WHERE sha256 = ?1)
                  + (SELECT COUNT(*) FROM generator_libraries WHERE sha256 = ?1)
                  + (SELECT COUNT(*) FROM scheme_files WHERE sha256 = ?1)
                  + (SELECT COUNT(*) FROM catalog_parts WHERE macro = ?1 OR dxf = ?1)
                  + (SELECT COUNT(*) FROM viewer_versions WHERE sha256 = ?1)
                  + (SELECT COUNT(*) FROM viewer_attachments WHERE sha256 = ?1)
                  + (SELECT COUNT(*) FROM doc_versions WHERE sha256 = ?1)
                  + (SELECT COUNT(*) FROM doc_sent_files WHERE sha256 = ?1)
                  + (SELECT COUNT(*) FROM order_models WHERE sha256 = ?1)
                  + (SELECT COUNT(*) FROM library_elements
                     WHERE instr(coalesce(draft, ''), ?1) > 0
                        OR instr(coalesce(released, ''), ?1) > 0)",
            params![sha],
            |r| r.get(0),
        )
        .map_err(internal)?;
    if users == 0 {
        let _ = std::fs::remove_file(blob(dir, sha));
    }
    Ok(())
}

/// A temporary file below `blobs/`, removed when dropped unless kept.
pub(crate) struct Incoming {
    pub(crate) path: PathBuf,
    keep: bool,
}

impl Incoming {
    pub(crate) fn new(dir: &Path) -> Result<Incoming, ApiError> {
        let tmp = blobs(dir).join("incoming");
        std::fs::create_dir_all(&tmp).map_err(internal)?;
        Ok(Incoming {
            path: tmp.join(uuid::Uuid::new_v4().simple().to_string()),
            keep: false,
        })
    }

    /// Moves the file to blob `sha` (or drops it when that blob exists: same content).
    pub(crate) fn store(mut self, dir: &Path, sha: &str) -> Result<(), ApiError> {
        let target = blob(dir, sha);
        if !target.exists() {
            std::fs::rename(&self.path, &target).map_err(internal)?;
            self.keep = true;
        }
        Ok(())
    }
}

/// The files SQLite may leave beside a database it opened: a temporary file that was read as
/// a project or parts database has them until they are removed with it.
fn sqlite_siblings(path: &Path) -> impl Iterator<Item = PathBuf> + '_ {
    ["-wal", "-shm", "-journal"].into_iter().map(move |suffix| {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        PathBuf::from(name)
    })
}

impl Drop for Incoming {
    fn drop(&mut self) {
        if !self.keep {
            let _ = std::fs::remove_file(&self.path);
        }
        for sibling in sqlite_siblings(&self.path) {
            let _ = std::fs::remove_file(sibling);
        }
    }
}

/// Refuses a database from outside that brings queries of its own: this program's have none,
/// and one that never ends would be run in the place of a table.
pub(crate) fn check_database(path: &Path) -> Result<(), String> {
    let c = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| e.to_string())?;
    let foreign: bool = c
        .query_row(
            // By the text, which is what SQLite goes by; it writes these beginnings itself.
            "SELECT EXISTS (SELECT 1 FROM sqlite_schema WHERE NOT (sql IS NULL
                 OR sql LIKE 'CREATE TABLE %' OR sql LIKE 'CREATE INDEX %'
                 OR sql LIKE 'CREATE UNIQUE INDEX %'))",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if foreign {
        return Err("The database has views or triggers".into());
    }
    Ok(())
}

/// The SHA-256 of the file at `path`, as hex, and its size.
pub(crate) fn hash_file(path: &Path) -> Result<(String, u64), ApiError> {
    let mut f = std::fs::File::open(path).map_err(internal)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut size = 0u64;
    loop {
        let n = std::io::Read::read(&mut f, &mut buf).map_err(internal)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        size += n as u64;
    }
    Ok((hex(&h.finalize()), size))
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The largest upload the caller may make now: a free organization has what is left of its
/// storage, since anybody can make one on an open server.
pub(crate) async fn allowance(s: &AppState, headers: &HeaderMap) -> Result<u64, ApiError> {
    let state = s.clone();
    with(s.clone(), headers.clone(), move |c, who| {
        Ok(state.max_upload.min(room(c, &state, &who.organization, 1)?))
    })
    .await
}

/// What organization `org` may still store, at least `needed` bytes; without end for a company.
pub(crate) fn room(c: &Connection, s: &AppState, org: &str, needed: u64) -> Result<u64, ApiError> {
    if crate::accounts::organizations::kind(c, org)? == OrganizationKind::Company {
        return Ok(u64::MAX);
    }
    let left = s.free_storage.saturating_sub(stored(c, &s.dir, org)?.total);
    if left < needed {
        return Err(ApiError(
            StatusCode::PAYLOAD_TOO_LARGE,
            "The organization's storage is full".into(),
        ));
    }
    Ok(left)
}

/// The files an organization keeps here, by the product they belong to.
const KEPT: [(Product, &str); 6] = [
    (
        Product::Documentation,
        "SELECT v.sha256 FROM doc_versions v JOIN doc_contents k ON k.id = v.content
             WHERE k.organization = ?1
         UNION SELECT f.sha256 FROM doc_sent_files f JOIN doc_sendings s ON s.id = f.sending
             WHERE s.organization = ?1",
    ),
    (
        Product::DataManagement,
        "SELECT sha256 FROM items WHERE organization = ?1
         UNION SELECT sha256 FROM parts_databases WHERE organization = ?1
         UNION SELECT f.sha256 FROM scheme_files f JOIN schemes s ON s.id = f.scheme
             WHERE s.organization = ?1",
    ),
    (
        Product::Library,
        "SELECT json_extract(draft, '$.document') FROM library_elements WHERE organization = ?1
         UNION SELECT json_extract(released, '$.document') FROM library_elements
             WHERE organization = ?1",
    ),
    (
        Product::Viewer,
        "SELECT v.sha256 FROM viewer_versions v JOIN viewer_projects p ON p.id = v.project
             WHERE p.organization = ?1
         UNION SELECT a.sha256 FROM viewer_attachments a
             JOIN viewer_markups m ON m.id = a.markup
             JOIN viewer_projects p ON p.id = m.project
             WHERE p.organization = ?1",
    ),
    (
        Product::Typicals,
        "SELECT sha256 FROM config_models WHERE organization = ?1
         UNION SELECT sha256 FROM generator_libraries WHERE organization = ?1",
    ),
    (
        Product::Worker,
        "SELECT sha256 FROM order_models WHERE organization = ?1",
    ),
];

/// The bytes of the files and orders organization `org` keeps here, in all and by product. A
/// file two products keep counts for each, but once in all.
fn stored(c: &Connection, dir: &Path, org: &str) -> Result<StorageUse, ApiError> {
    let mut sizes: HashMap<String, u64> = HashMap::new();
    let mut products = Vec::new();
    let orders: i64 = c
        .query_row(
            "SELECT coalesce(SUM(length(CAST(body AS BLOB))), 0) FROM orders WHERE organization = ?1",
            params![org],
            |r| r.get(0),
        )
        .map_err(internal)?;
    let orders = orders.unsigned_abs();
    for (product, sql) in KEPT {
        let files: Vec<Option<String>> = c
            .prepare(sql)
            .and_then(|mut q| {
                q.query_map(params![org], |r| r.get(0))?
                    .collect::<Result<_, _>>()
            })
            .map_err(internal)?;
        let mut bytes = 0;
        for sha in files.into_iter().flatten() {
            let size = std::fs::metadata(blob(dir, &sha)).map_or(0, |m| m.len());
            sizes.insert(sha, size);
            bytes += size;
        }
        if product == Product::Worker {
            bytes += orders;
        }
        products.push((product, bytes));
    }
    Ok(StorageUse {
        total: sizes.values().sum::<u64>() + orders,
        limit: None,
        products,
    })
}

/// What an organization keeps here (CLD-060), in bytes.
#[derive(Debug, Serialize)]
pub(crate) struct StorageUse {
    total: u64,
    /// The most it may keep; without one for a company organization.
    limit: Option<u64>,
    products: Vec<(Product, u64)>,
}

/// `GET /organization/storage`: drafts and releases count, so the figures can be more than a
/// member sees.
pub(crate) async fn usage(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<StorageUse>, ApiError> {
    let (dir, whole) = (s.dir.clone(), s.free_storage);
    with(s, h, move |c, who| {
        who.must_manage()?;
        let kind = crate::accounts::organizations::kind(c, &who.organization)?;
        Ok(axum::Json(StorageUse {
            limit: (kind != OrganizationKind::Company).then_some(whole),
            ..stored(c, &dir, &who.organization)?
        }))
    })
    .await
}

/// Streams `body` into a new temporary file, hashing it; refused with 413 past what the caller
/// may upload.
pub(crate) async fn receive(
    s: &AppState,
    headers: &HeaderMap,
    body: Body,
) -> Result<(Incoming, String, u64), ApiError> {
    receive_up_to(s, headers, body, u64::MAX).await
}

/// [`receive`] for a file of at most `most` bytes.
pub(crate) async fn receive_up_to(
    s: &AppState,
    headers: &HeaderMap,
    mut body: Body,
    most: u64,
) -> Result<(Incoming, String, u64), ApiError> {
    let limit = allowance(s, headers).await?.min(most);
    let too_large = || {
        ApiError(
            StatusCode::PAYLOAD_TOO_LARGE,
            format!("Uploads are limited to {} bytes", limit),
        )
    };
    let announced = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok());
    if announced.is_some_and(|n| n > limit) {
        return Err(too_large());
    }
    let incoming = Incoming::new(&s.dir)?;
    let mut file = tokio::fs::File::create(&incoming.path)
        .await
        .map_err(internal)?;
    let mut h = Sha256::new();
    let mut size = 0u64;
    while let Some(frame) = body.frame().await {
        let frame = frame.map_err(|e| bad(format!("The upload broke off: {e}")))?;
        if let Ok(data) = frame.into_data() {
            size += data.len() as u64;
            if size > limit {
                return Err(too_large());
            }
            h.update(&data);
            file.write_all(&data).await.map_err(internal)?;
        }
    }
    file.flush().await.map_err(internal)?;
    file.sync_all().await.map_err(internal)?;
    drop(file);
    // Again: other uploads may have come first, and each alone was within what was left.
    if size > allowance(s, headers).await? {
        return Err(too_large());
    }
    Ok((incoming, hex(&h.finalize()), size))
}

/// The blob's content as a streamed response.
pub(crate) fn send_blob(file: std::fs::File, size: u64, name: &str, inline: bool) -> Response {
    let stream = tokio_util::io::ReaderStream::new(tokio::fs::File::from_std(file));
    let disposition = format!(
        "{}; filename*=UTF-8''{}",
        if inline { "inline" } else { "attachment" },
        percent(name)
    );
    let mut r = Response::new(Body::from_stream(stream));
    let h = r.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(if inline && name.to_lowercase().ends_with(".pdf") {
            "application/pdf"
        } else {
            "application/octet-stream"
        }),
    );
    h.insert(header::CONTENT_LENGTH, HeaderValue::from(size));
    if let Ok(v) = HeaderValue::from_str(&disposition) {
        h.insert(header::CONTENT_DISPOSITION, v);
    }
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    r
}

/// RFC 5987 encoding of a file name for `Content-Disposition`.
fn percent(name: &str) -> String {
    name.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

/// The items the caller sees (CLD-030: creator, grantees and organization administrators),
/// with their permission on each.
pub(crate) async fn list_items(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Vec<Item>>, ApiError> {
    with(s, h, |c, who| {
        let mut q = c
            .prepare(&format!(
                "SELECT {ITEM_COLUMNS} FROM items WHERE organization = ?1 ORDER BY name"
            ))
            .map_err(internal)?;
        let rows = q
            .query_map(params![who.organization], row)
            .map_err(internal)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(internal)?;
        let t = now();
        let mut out = Vec::new();
        for r in rows {
            let reach = reach(c, &r.item.id, &r.item.owner, &who.account.id)?;
            if allowed(who.role, &reach, Op::ViewDetails, t) {
                let mut item = r.item;
                item.permission = effective(who.role, &reach, t);
                out.push(item);
            }
        }
        Ok(axum::Json(out))
    })
    .await
}

/// What an upload asks for beside being stored.
#[derive(Debug, Default, serde::Deserialize)]
pub(crate) struct UploadQuery {
    /// The project's documents and images go into folders beside it, too (CLD-030).
    #[serde(default)]
    unpack: bool,
}

/// `PUT /folders/{folder}/{projects|files}/{name}[?unpack=true]`: uploads into a folder; the
/// same name and kind there is replaced whole (CLD-030).
pub(crate) async fn upload(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((folder, segment, name)): UrlPath<(String, String, String)>,
    Query(q): Query<UploadQuery>,
    body: Body,
) -> Result<(StatusCode, axum::Json<Item>), ApiError> {
    let kind = kind_of_segment(&segment)?;
    let name = check_name(&name)?.to_string();
    // Refused before anything is transferred when the caller may not upload here.
    let (f, n) = (folder.clone(), name.clone());
    with(s.clone(), h.clone(), move |c, who| {
        may_upload(c, &who, &f, kind, &n).map(|_| ())
    })
    .await?;
    let (incoming, sha, size) = receive(&s, &h, body).await?;
    if kind == ItemKind::Project {
        let path = incoming.path.clone();
        tokio::task::spawn_blocking(move || {
            check_database(&path)?;
            seized_store::backup::read_info(&path).map_err(|e| e.to_string())
        })
        .await
        .map_err(internal)?
        .map_err(|_| {
            ApiError(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "Only project backups can be stored as projects".into(),
            )
        })?;
    }
    let unpacked = if q.unpack && kind == ItemKind::Project {
        let (dir, archive) = (s.dir.clone(), incoming.path.clone());
        let files = tokio::task::spawn_blocking(move || unpack::read(&dir, &archive))
            .await
            .map_err(internal)??;
        let more = files.iter().map(unpack::Unpacked::size).sum::<u64>();
        if size.saturating_add(more) > allowance(&s, &h).await? {
            return Err(ApiError(
                StatusCode::PAYLOAD_TOO_LARGE,
                "The organization's storage is full".into(),
            ));
        }
        files
    } else {
        Vec::new()
    };
    let dir = s.dir.clone();
    with(s, h, move |c, who| {
        let tx = c.unchecked_transaction().map_err(internal)?;
        let mut replaced = Vec::new();
        let received = Received {
            incoming,
            sha,
            size,
        };
        let (status, id) = put_item(
            &tx,
            &dir,
            &who,
            (&folder, kind, &name),
            received,
            &mut replaced,
        )?;
        unpack::store(&tx, &dir, &who, &folder, &name, unpacked, &mut replaced)?;
        tx.commit().map_err(internal)?;
        for sha in &replaced {
            collect(c, &dir, sha)?;
        }
        let (item, _) = checked(c, &who, &id, Op::ViewDetails)?;
        Ok((status, axum::Json(item)))
    })
    .await
}

/// A file received or made, hashed and waiting for its place.
pub(crate) struct Received {
    pub(crate) incoming: Incoming,
    pub(crate) sha: String,
    pub(crate) size: u64,
}

/// Puts `file` into a folder under a kind and a name, replacing what is there; the item's id.
/// The content it replaced goes to `replaced`, to be collected after the transaction.
pub(crate) fn put_item(
    c: &Connection,
    dir: &Path,
    who: &Caller,
    (folder, kind, name): (&str, ItemKind, &str),
    file: Received,
    replaced: &mut Vec<String>,
) -> Result<(StatusCode, String), ApiError> {
    // Checked again: a concurrent upload may have created the item meanwhile.
    let existing = may_upload(c, who, folder, kind, name)?;
    file.incoming.store(dir, &file.sha)?;
    if let Some(old) = existing {
        c.execute(
            "UPDATE items SET size = ?2, sha256 = ?3, author = ?4, modified = ?5,
             published = 0 WHERE id = ?1",
            params![old.id, file.size as i64, file.sha, who.account.id, now()],
        )
        .map_err(internal)?;
        replaced.push(old.sha256);
        return Ok((StatusCode::OK, old.id));
    }
    let id = uuid::Uuid::new_v4().to_string();
    c.execute(
        "INSERT INTO items (id, organization, folder, name, kind, size, sha256, author,
         owner, modified) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8, ?9)",
        params![
            id,
            who.organization,
            folder,
            name,
            kind_text(kind),
            file.size as i64,
            file.sha,
            who.account.id,
            now()
        ],
    )
    .map_err(internal)?;
    Ok((StatusCode::CREATED, id))
}

/// Whether the caller may upload `name` of `kind` into `folder`: the existing item to replace,
/// if any.
pub(crate) fn may_upload(
    c: &Connection,
    who: &Caller,
    folder: &str,
    kind: ItemKind,
    name: &str,
) -> Result<Option<Item>, ApiError> {
    if !role_allows(who.role, Op::Upload) {
        return Err(forbidden("upload"));
    }
    if !folder_exists(c, &who.organization, folder)? {
        return Err(not_found("No such folder"));
    }
    let existing: Option<String> = c
        .query_row(
            "SELECT id FROM items WHERE folder = ?1 AND kind = ?2 AND name = ?3",
            params![folder, kind_text(kind), name],
            |r| r.get(0),
        )
        .optional()
        .map_err(internal)?;
    match existing {
        Some(id) => checked(c, who, &id, Op::Upload).map(|(i, _)| Some(i)),
        None => Ok(None),
    }
}

/// `GET /items/{id}/content`: the content, streamed (CLD-031, CLD-036).
pub(crate) async fn download(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<Response, ApiError> {
    let dir = s.dir.clone();
    let (file, item) = with(s, h, move |c, who| {
        let (item, _) = checked(c, &who, &id, Op::Download)?;
        // Opened under the lock, so a concurrent replacement cannot remove it first.
        let f = std::fs::File::open(blob(&dir, &item.sha256)).map_err(internal)?;
        Ok((f, item))
    })
    .await?;
    Ok(send_blob(file, item.size, &item.name, false))
}

/// `GET /items/{id}/view`: a file to look at (CLD-028: whoever may view it, download it or
/// not), where a browser can show its kind.
pub(crate) async fn view(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<Response, ApiError> {
    let dir = s.dir.clone();
    let (file, item, kind) = with(s, h, move |c, who| {
        let (item, _) = checked(c, &who, &id, Op::ViewContent)?;
        let kind = shown_as(&item)?;
        let f = std::fs::File::open(blob(&dir, &item.sha256)).map_err(internal)?;
        Ok((f, item, kind))
    })
    .await?;
    Ok(send_shown(file, item.size, &item.name, kind))
}

/// The type a browser shows `item` as, refused for what it cannot show.
fn shown_as(item: &Item) -> Result<&'static str, ApiError> {
    if item.kind == ItemKind::Project {
        return Err(bad("A project is viewed in the web viewer"));
    }
    crate::shown::kind_of(&item.name).ok_or_else(|| {
        ApiError(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "The browser cannot show this kind of file: download it".into(),
        )
    })
}

/// File `name` that somebody uploaded: shown by the browser where it can, else to save.
pub(crate) fn send_stored(file: std::fs::File, size: u64, name: &str) -> Response {
    match crate::shown::kind_of(name) {
        Some(kind) => send_shown(file, size, name, kind),
        None => send_blob(file, size, name, false),
    }
}

fn send_shown(file: std::fs::File, size: u64, name: &str, kind: &'static str) -> Response {
    let mut r = send_blob(file, size, name, true);
    let h = r.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(kind));
    // What somebody uploaded runs nothing, opened by itself as well.
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("sandbox; default-src 'none'; style-src 'unsafe-inline'"),
    );
    r
}

/// `POST /items/{id}/move`: into another folder, refused where its name is taken (CLD-028).
pub(crate) async fn move_item(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(m): axum::Json<MoveItem>,
) -> Result<axum::Json<Item>, ApiError> {
    with(s, h, move |c, who| {
        let (item, _) = checked(c, &who, &id, Op::Move)?;
        if !folder_exists(c, &who.organization, &m.folder)? {
            return Err(not_found("No such folder"));
        }
        let taken: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM items WHERE folder = ?1 AND kind = ?2 AND name = ?3 AND id != ?4",
                params![m.folder, kind_text(item.kind), item.name, id],
                |r| r.get(0),
            )
            .map_err(internal)?;
        if taken > 0 {
            return Err(ApiError(
                StatusCode::CONFLICT,
                format!("The folder already holds {}", item.name),
            ));
        }
        c.execute(
            "UPDATE items SET folder = ?2 WHERE id = ?1",
            params![id, m.folder],
        )
        .map_err(internal)?;
        checked(c, &who, &id, Op::ViewDetails).map(|(i, _)| axum::Json(i))
    })
    .await
}

/// `DELETE /items/{id}`: gone for every grantee (CLD-034).
pub(crate) async fn delete_item(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<StatusCode, ApiError> {
    let dir = s.dir.clone();
    with(s, h, move |c, who| {
        let (item, _) = checked(c, &who, &id, Op::Delete)?;
        remove_item(c, &dir, &item)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// Removes `item`; its grants, its links and what the web viewer shows of it go with it.
fn remove_item(c: &Connection, dir: &Path, item: &Item) -> Result<(), ApiError> {
    let files = forget_item(c, item)?;
    files.iter().try_for_each(|sha| collect(c, dir, sha))
}

/// [`remove_item`] in a transaction: the hashes of the files that may have gone.
pub(crate) fn forget_item(c: &Connection, item: &Item) -> Result<Vec<String>, ApiError> {
    let files = files_of(c, item)?;
    c.execute("DELETE FROM items WHERE id = ?1", params![item.id])
        .map_err(internal)?;
    Ok(files)
}

/// The hashes of the files that belong to `item`: its content, its published versions and what
/// is attached to their red-linings.
fn files_of(c: &Connection, item: &Item) -> Result<Vec<String>, ApiError> {
    c.prepare(
        "SELECT sha256 FROM items WHERE id = ?1
         UNION SELECT v.sha256 FROM viewer_versions v JOIN viewer_projects p ON p.id = v.project
             WHERE p.item = ?1
         UNION SELECT a.sha256 FROM viewer_attachments a
             JOIN viewer_markups m ON m.id = a.markup
             JOIN viewer_projects p ON p.id = m.project
             WHERE p.item = ?1",
    )
    .and_then(|mut q| q.query_map(params![item.id], |r| r.get(0))?.collect())
    .map_err(internal)
}

/// The work of publishing item `id`, among what the program does.
pub(crate) fn publishing(id: &str) -> String {
    format!("publish:{id}")
}

/// `GET /items/{id}/publish`: how far publishing it is, for whoever may publish it.
pub(crate) async fn publish_progress(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<axum::Json<Progress>, ApiError> {
    let state = s.clone();
    with(s, h, move |c, who| {
        checked(c, &who, &id, Op::Publish)?;
        Ok(axum::Json(state.program.progress(&publishing(&id))))
    })
    .await
}

/// `POST /items/{id}/publish` (CLD-033): the program draws the stored project, which becomes
/// the next version in the web viewer (ADR-0304). That takes a while, so the answer comes
/// before.
pub(crate) async fn publish(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<(StatusCode, axum::Json<Progress>), ApiError> {
    begin_publishing(&s, &h, &id, crate::viewer::may_publish).await?;
    Ok((StatusCode::ACCEPTED, axum::Json(Progress::Running)))
}

/// Finds the stored project, when the caller may have it published.
pub(crate) type MayPublish = fn(&Connection, &Caller, &str) -> Result<Item, ApiError>;

/// Begins drawing the stored project `id` for the web viewer, for whoever `may`.
pub(crate) async fn begin_publishing(
    s: &AppState,
    h: &HeaderMap,
    id: &str,
    may: MayPublish,
) -> Result<(), ApiError> {
    let (s, h, id) = (s.clone(), h.clone(), id.to_string());
    let (dir, i) = (s.dir.clone(), id.clone());
    let archive = with(s.clone(), h.clone(), move |c, who| {
        let item = may(c, &who, &i)?;
        if item.format.is_some() {
            return Err(bad("A copy for an older version is not published"));
        }
        // Opened under the lock, so a concurrent replacement cannot remove it first.
        std::fs::File::open(blob(&dir, &item.sha256)).map_err(internal)
    })
    .await?;
    let begun = crate::program::begin(&s, publishing(&id))?;
    tokio::spawn(async move {
        match draw(&s, &h, &id, archive, may).await {
            Ok(()) => begun.done(),
            Err(e) => begun.failed(e.1),
        }
    });
    Ok(())
}

/// Draws the project in `archive` and adds it as the next version of `item`'s project.
async fn draw(
    s: &AppState,
    h: &HeaderMap,
    item: &str,
    mut archive: std::fs::File,
    may: MayPublish,
) -> Result<(), ApiError> {
    let work = crate::program::Folder::new(&s.dir)?;
    let copy = work.path().join("project.sschbak");
    let to = copy.clone();
    tokio::task::spawn_blocking(move || {
        let mut f = std::fs::File::create(&to)?;
        std::io::copy(&mut archive, &mut f)
    })
    .await
    .map_err(internal)?
    .map_err(internal)?;
    let form = Incoming::new(&s.dir)?;
    let out = std::path::absolute(&form.path).map_err(internal)?;
    let args = vec!["viewer-form".into(), copy.into(), out.into()];
    s.program
        .run(args, work.path().to_path_buf())
        .await?
        .map_err(|e| bad(format!("The project cannot be drawn: {e}")))?;
    let path = form.path.clone();
    let (sha, _) = tokio::task::spawn_blocking(move || hash_file(&path))
        .await
        .map_err(internal)??;
    crate::viewer::add_version(s.clone(), h.clone(), item.to_string(), form, sha, may)
        .await
        .map(drop)
}

/// The name of the copy of `name` for format `format` (CLD-032): `Plant.sschbak` becomes
/// `Plant (format 1).sschbak`.
pub fn older_name(name: &str, format: i64) -> String {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => format!("{stem} (format {format}).{ext}"),
        _ => format!("{name} (format {format})"),
    }
}

/// `POST /items/{id}/older`: a separate copy of a project in an older format (CLD-032), with the
/// original's owner and grants.
pub(crate) async fn older(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(o): axum::Json<Older>,
) -> Result<(StatusCode, axum::Json<Item>), ApiError> {
    let dir = s.dir.clone();
    let source = with(s.clone(), h.clone(), move |c, who| {
        let (item, _) = checked(c, &who, &id, Op::GenerateOlderVersion)?;
        if item.kind != ItemKind::Project || item.format.is_some() {
            return Err(bad(
                "Only current projects are generated for older versions",
            ));
        }
        if !seized_store::older_formats().contains(&o.format) {
            return Err(bad(format!("There is no older format {}", o.format)));
        }
        Ok(item)
    })
    .await?;
    let src = blob(&dir, &source.sha256);
    let d = dir.clone();
    let (incoming, sha, size) = tokio::task::spawn_blocking(move || {
        let incoming = Incoming::new(&d)?;
        std::fs::copy(&src, &incoming.path).map_err(internal)?;
        seized_store::downgrade(&incoming.path, o.format)
            .map_err(|e| bad(format!("The project cannot be lowered: {e}")))?;
        let (sha, size) = hash_file(&incoming.path)?;
        Ok::<_, ApiError>((incoming, sha, size))
    })
    .await
    .map_err(internal)??;
    with(s, h, move |c, who| {
        // The source may have gone meanwhile.
        let (source, _) = checked(c, &who, &source.id, Op::GenerateOlderVersion)?;
        let name = older_name(&source.name, o.format);
        let old: Option<(String, bool)> = c
            .query_row(
                "SELECT id, format IS NOT NULL FROM items
                 WHERE folder = ?1 AND kind = 'project' AND name = ?2",
                params![source.folder, name],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(internal)?;
        if let Some((old, copy)) = old {
            // Whoever may make a copy may make it again; a project somebody gave that name
            // goes only by who may delete it.
            let op = if copy {
                Op::GenerateOlderVersion
            } else {
                Op::Delete
            };
            let (old, _) = checked(c, &who, &old, op)?;
            remove_item(c, &dir, &old)?;
        }
        incoming.store(&dir, &sha)?;
        let id = uuid::Uuid::new_v4().to_string();
        c.execute(
            "INSERT INTO items (id, organization, folder, name, kind, size, sha256, author, owner,
             modified, format) VALUES (?1, ?2, ?3, ?4, 'project', ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                id,
                who.organization,
                source.folder,
                name,
                size as i64,
                sha,
                who.account.id,
                source.owner,
                now(),
                o.format
            ],
        )
        .map_err(internal)?;
        c.execute(
            "INSERT INTO grants (item, account, team, permission, until)
             SELECT ?1, account, team, permission, until FROM grants WHERE item = ?2",
            params![id, source.id],
        )
        .map_err(internal)?;
        let (item, _) = checked(c, &who, &id, Op::ViewDetails)?;
        crate::accounts::notices::tell(
            c,
            &who.account.id,
            seized_core::cloud_accounts::NoticeKind::OlderVersion,
            &item.name,
        )?;
        Ok((StatusCode::CREATED, axum::Json(item)))
    })
    .await
}

fn shares_of(c: &Connection, item: &str) -> Result<Shares, ApiError> {
    let mut q = c
        .prepare("SELECT account, team, permission, until FROM grants WHERE item = ?1")
        .map_err(internal)?;
    let internal_grants = q
        .query_map(params![item], |r| {
            let account: Option<String> = r.get(0)?;
            let team: Option<String> = r.get(1)?;
            Ok(Grant {
                subject: match account {
                    Some(a) => Subject::Account(a),
                    None => Subject::Team(team.unwrap_or_default()),
                },
                permission: permission_of(&r.get::<_, String>(2)?),
                until: r.get(3)?,
            })
        })
        .map_err(internal)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(internal)?;
    let mut q = c
        .prepare("SELECT email, access, until FROM links WHERE item = ?1 ORDER BY email")
        .map_err(internal)?;
    let external = q
        .query_map(params![item], |r| {
            Ok(ExternalGrant {
                email: r.get(0)?,
                access: external_of(&r.get::<_, String>(1)?),
                until: r.get(2)?,
                link: None,
            })
        })
        .map_err(internal)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(internal)?;
    let invited = c
        .prepare(
            "SELECT a.id, a.email FROM grants g JOIN accounts a ON a.id = g.account
             WHERE g.item = ?1 AND a.state = 'invited' ORDER BY a.email",
        )
        .and_then(|mut q| {
            q.query_map(params![item], |r| {
                Ok(InvitedMember {
                    account: r.get(0)?,
                    email: r.get(1)?,
                })
            })?
            .collect::<Result<_, _>>()
        })
        .map_err(internal)?;
    Ok(Shares {
        internal: internal_grants,
        external,
        invited,
    })
}

/// `GET /items/{id}/shares` (CLD-037).
pub(crate) async fn get_shares(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<axum::Json<Shares>, ApiError> {
    with(s, h, move |c, who| {
        checked(c, &who, &id, Op::ViewSharedWith)?;
        shares_of(c, &id).map(axum::Json)
    })
    .await
}

/// The caller's own permission period on an item: none (no end) for the owner, else the
/// latest end among the running grants giving Edit (CLD-029 chain sharing).
fn own_period(reach: &Reach, t: i64) -> Option<i64> {
    if reach.owner {
        return None;
    }
    let edits = reach
        .grants
        .iter()
        .filter(|g| g.permission == Permission::Edit && g.until.is_none_or(|u| t <= u));
    let mut latest = Some(i64::MIN);
    for g in edits {
        latest = match (latest, g.until) {
            (_, None) | (None, _) => None,
            (Some(a), Some(b)) => Some(a.max(b)),
        };
    }
    latest
}

/// `PUT /items/{id}/shares`: replaces everything the item is shared with, as the dialog's Apply
/// does (CLD-037). A grant kept unchanged is not checked again; a new or changed one must lie
/// within the sharer's own permission and period. External recipients new to the item get a
/// link, returned this once.
pub(crate) async fn put_shares(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(wanted): axum::Json<Shares>,
) -> Result<axum::Json<Shares>, ApiError> {
    let url = s.url.clone();
    with(s, h, move |c, who| {
        let (item, reach) = checked(c, &who, &id, Op::Share)?;
        let t = now();
        let mine = effective(who.role, &reach, t).unwrap_or(Permission::View);
        let my_until = own_period(&reach, t);
        let before = shares_of(c, &id)?;
        let members: Vec<String> = crate::accounts_of(c, &who.organization)?
            .into_iter()
            .map(|a| a.id)
            .collect();
        let teams: Vec<String> = crate::teams_of(c, &who.organization)?
            .into_iter()
            .map(|t| t.id)
            .collect();
        let invited = |a: &String| before.invited.iter().any(|i| i.account == *a);
        for g in &wanted.internal {
            match &g.subject {
                Subject::Account(a) if !members.contains(a) && !invited(a) => {
                    return Err(bad(format!("{a} is no member")));
                }
                Subject::Team(tm) if !teams.contains(tm) => {
                    return Err(bad(format!("{tm} is no team")));
                }
                _ => {}
            }
            if !before.internal.contains(g) && !may_reshare(mine, my_until, g.permission, g.until) {
                return Err(forbidden(
                    "grant more than your own permission or beyond your own period",
                ));
            }
        }
        let mut emails = Vec::new();
        for e in &wanted.external {
            let email = e.email.trim().to_lowercase();
            if !email.contains('@') {
                return Err(bad(format!("{:?} is no e-mail address", e.email)));
            }
            if emails.contains(&email) {
                return Err(bad(format!("{email} is listed twice")));
            }
            let unchanged = before
                .external
                .iter()
                .any(|b| b.email == email && b.access == e.access && b.until == e.until);
            if !unchanged && !may_reshare(mine, my_until, Permission::View, e.until) {
                return Err(forbidden("share beyond your own period"));
            }
            emails.push(email);
        }
        let tx = c.unchecked_transaction().map_err(internal)?;
        let c = &*tx;
        c.execute("DELETE FROM grants WHERE item = ?1", params![id])
            .map_err(internal)?;
        for g in &wanted.internal {
            let (account, team) = match &g.subject {
                Subject::Account(a) => (Some(a.as_str()), None),
                Subject::Team(tm) => (None, Some(tm.as_str())),
            };
            c.execute(
                "INSERT INTO grants (item, account, team, permission, until)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![id, account, team, permission_text(g.permission), g.until],
            )
            .map_err(internal)?;
        }
        // External links: a recipient already listed keeps their link.
        let placeholders = vec!["?"; emails.len()].join(", ");
        let mut drop_args: Vec<&dyn rusqlite::ToSql> = vec![&id];
        drop_args.extend(emails.iter().map(|e| e as &dyn rusqlite::ToSql));
        c.execute(
            &format!("DELETE FROM links WHERE item = ?1 AND email NOT IN ({placeholders})"),
            drop_args.as_slice(),
        )
        .map_err(internal)?;
        let mut out = Vec::new();
        for (e, email) in wanted.external.iter().zip(&emails) {
            let kept = c
                .execute(
                    "UPDATE links SET access = ?3, until = ?4 WHERE item = ?1 AND email = ?2",
                    params![id, email, external_text(e.access), e.until],
                )
                .map_err(internal)?
                > 0;
            let link = if kept {
                None
            } else {
                let s = secret();
                c.execute(
                    "INSERT INTO links (hash, item, email, access, until)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![hash(&s), id, email, external_text(e.access), e.until],
                )
                .map_err(internal)?;
                sharing::mail_link(c, &who, &item.name, email, &link_page(&url, &s), e.until)?;
                Some(s)
            };
            out.push(ExternalGrant {
                email: email.clone(),
                access: e.access,
                until: e.until,
                link,
            });
        }
        let mut now_shared = shares_of(c, &id)?;
        tx.commit().map_err(internal)?;
        now_shared.external = out;
        Ok(axum::Json(now_shared))
    })
    .await
}

/// The folder and every folder below it.
fn subtree(c: &Connection, folder: &str) -> Result<Vec<String>, ApiError> {
    let mut q = c
        .prepare(
            "WITH RECURSIVE t(id) AS (SELECT ?1 UNION SELECT f.id FROM folders f JOIN t ON f.parent = t.id)
             SELECT id FROM t",
        )
        .map_err(internal)?;
    q.query_map(params![folder], |r| r.get(0))
        .map_err(internal)?
        .collect::<Result<Vec<String>, _>>()
        .map_err(internal)
}

/// The items below the folders `folders`, each checked for `op` (CLD-035: only the owner or a
/// grantee of every contained project may move or delete the folder).
fn items_below(
    c: &Connection,
    who: &Caller,
    folders: &[String],
    op: Op,
) -> Result<Vec<Item>, ApiError> {
    let mut out = Vec::new();
    let mut q = c
        .prepare("SELECT id FROM items WHERE folder = ?1")
        .map_err(internal)?;
    for f in folders {
        let ids = q
            .query_map(params![f], |r| r.get::<_, String>(0))
            .map_err(internal)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(internal)?;
        for id in ids {
            match checked(c, who, &id, op) {
                Ok((item, _)) => out.push(item),
                Err(_) => {
                    return Err(forbidden(
                        "change this folder: it holds projects or files you may not",
                    ));
                }
            }
        }
    }
    Ok(out)
}

fn folder_of(c: &Connection, who: &Caller, id: &str) -> Result<(Option<String>, String), ApiError> {
    if !role_allows(who.role, Op::ManageFolders) {
        return Err(forbidden("change folders"));
    }
    c.query_row(
        "SELECT parent, name FROM folders WHERE id = ?1 AND organization = ?2",
        params![id, who.organization],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
    .map_err(internal)?
    .ok_or_else(|| not_found("No such folder"))
}

fn sibling_named(
    c: &Connection,
    org: &str,
    parent: Option<&str>,
    name: &str,
    except: &str,
) -> Result<bool, ApiError> {
    c.query_row(
        "SELECT COUNT(*) FROM folders WHERE organization = ?1 AND parent IS ?2 AND name = ?3
         AND id != ?4",
        params![org, parent, name, except],
        |r| r.get::<_, i64>(0),
    )
    .map(|n| n > 0)
    .map_err(internal)
}

/// `POST /folders/{id}/rename` (CLD-035).
pub(crate) async fn rename_folder(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(r): axum::Json<Rename>,
) -> Result<StatusCode, ApiError> {
    with(s, h, move |c, who| {
        let (parent, _) = folder_of(c, &who, &id)?;
        let name = check_name(&r.name)?;
        if sibling_named(c, &who.organization, parent.as_deref(), name, &id)? {
            return Err(ApiError(
                StatusCode::CONFLICT,
                format!("A folder {name} exists here"),
            ));
        }
        c.execute(
            "UPDATE folders SET name = ?2 WHERE id = ?1",
            params![id, name],
        )
        .map_err(internal)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `POST /folders/{id}/move` (CLD-035): refused onto a target holding a folder of the same
/// name, and below itself.
pub(crate) async fn move_folder(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(m): axum::Json<Move>,
) -> Result<StatusCode, ApiError> {
    with(s, h, move |c, who| {
        let (_, name) = folder_of(c, &who, &id)?;
        let below = subtree(c, &id)?;
        if let Some(target) = &m.parent {
            if !folder_exists(c, &who.organization, target)? {
                return Err(not_found("No such folder"));
            }
            if below.contains(target) {
                return Err(bad("A folder cannot be moved below itself"));
            }
        }
        if sibling_named(c, &who.organization, m.parent.as_deref(), &name, &id)? {
            return Err(ApiError(
                StatusCode::CONFLICT,
                format!("The target already holds a folder {name}"),
            ));
        }
        items_below(c, &who, &below, Op::Move)?;
        c.execute(
            "UPDATE folders SET parent = ?2 WHERE id = ?1",
            params![id, m.parent],
        )
        .map_err(internal)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `DELETE /folders/{id}` (CLD-035): the folder, the folders below and their items, gone for
/// every grantee too.
pub(crate) async fn delete_folder(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<axum::Json<Removed>, ApiError> {
    let dir = s.dir.clone();
    with(s, h, move |c, who| {
        folder_of(c, &who, &id)?;
        let below = subtree(c, &id)?;
        let items = items_below(c, &who, &below, Op::Delete)?;
        let mut files = Vec::new();
        for item in &items {
            files.append(&mut files_of(c, item)?);
        }
        let tx = c.unchecked_transaction().map_err(internal)?;
        for item in &items {
            tx.execute("DELETE FROM items WHERE id = ?1", params![item.id])
                .map_err(internal)?;
        }
        // One statement: SQLite checks the folders' references to each other at its end.
        tx.execute(
            "WITH RECURSIVE t(id) AS (SELECT ?1 UNION SELECT f.id FROM folders f JOIN t ON f.parent = t.id)
             DELETE FROM folders WHERE id IN (SELECT id FROM t)",
            params![id],
        )
        .map_err(internal)?;
        tx.commit().map_err(internal)?;
        for sha in &files {
            collect(c, &dir, sha)?;
        }
        let projects = items.iter().filter(|i| i.kind == ItemKind::Project).count() as u64;
        Ok(axum::Json(Removed {
            folders: below.len() as u64,
            projects,
            files: items.len() as u64 - projects,
        }))
    })
    .await
}
