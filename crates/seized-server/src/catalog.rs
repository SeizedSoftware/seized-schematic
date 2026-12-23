//! The parts catalog portal (T9.13, ADR-0151; spec CLD-041 … CLD-050): a server-wide catalog
//! of single-part packages the operator loads, its search, members' access, download lists,
//! feedback and part requests.

use std::path::{Path, PathBuf};

use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use rusqlite::{Connection, OptionalExtension, params};
use seized_core::catalog::{Query, searched_text};
use seized_core::cloud::{
    CatalogPage, CatalogPart, CatalogSearch, DataType, Feedback, PartRequest, PartRequestRow,
    PortalAccess,
};
use seized_core::cloud_access::Role;
use seized_core::command::Session;
use seized_core::object::Document;
use seized_core::parts::{self, Part};
use seized_core::parts_exchange::{self, Assignment, Behaviour, LengthUnit};
use seized_core::props::PropertyRegistry;
use seized_core::value::{DisplayFormat, Lang};
use serde::{Deserialize, Serialize};

use crate::storage::{bad, blob, hash_file, not_found, send_blob};
use crate::{ApiError, AppState, Caller, forbidden, internal, now, with};

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS catalog_parts (
    id TEXT PRIMARY KEY, manufacturer TEXT NOT NULL, number TEXT NOT NULL,
    variant TEXT NOT NULL, type_number TEXT NOT NULL, order_number TEXT NOT NULL,
    product_group TEXT NOT NULL, designation TEXT NOT NULL, data_types TEXT NOT NULL,
    conformant INTEGER NOT NULL, data_sheet TEXT, accessories TEXT NOT NULL,
    package TEXT NOT NULL, macro TEXT, dxf TEXT,
    UNIQUE (number, variant));
CREATE TABLE IF NOT EXISTS portal_access (
    account TEXT PRIMARY KEY REFERENCES accounts(id), portal INTEGER NOT NULL,
    requests INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS download_lists (
    account TEXT NOT NULL REFERENCES accounts(id), part TEXT NOT NULL,
    position INTEGER NOT NULL, PRIMARY KEY (account, part));
CREATE TABLE IF NOT EXISTS catalog_feedback (
    id TEXT PRIMARY KEY, part TEXT NOT NULL, account TEXT NOT NULL REFERENCES accounts(id),
    kind TEXT NOT NULL, text TEXT NOT NULL, created INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS part_requests (
    id TEXT PRIMARY KEY, organization TEXT NOT NULL REFERENCES organizations(id),
    account TEXT NOT NULL REFERENCES accounts(id), request TEXT NOT NULL,
    created INTEGER NOT NULL, status TEXT NOT NULL);
";

/// What the operator says about a part beyond its package (ADR-0151).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogExtra {
    pub number: String,
    #[serde(default = "first_variant")]
    pub variant: String,
    /// The logic macro's file.
    #[serde(default)]
    pub macro_file: Option<PathBuf>,
    /// The DXF drawing's file.
    #[serde(default)]
    pub dxf_file: Option<PathBuf>,
    #[serde(default)]
    pub graphics_2d: bool,
    #[serde(default)]
    pub graphics_3d: bool,
    #[serde(default)]
    pub function_template: bool,
    #[serde(default)]
    pub data_sheet: Option<String>,
    #[serde(default)]
    pub conformant: bool,
}

fn first_variant() -> String {
    "1".into()
}

fn json<T: Serialize>(v: &T) -> Result<String, String> {
    serde_json::to_string(v).map_err(|e| e.to_string())
}

/// Stores file `path` as a blob of data directory `dir`; returns its SHA-256.
fn store_file(dir: &Path, path: &Path) -> Result<String, String> {
    let (sha, _) = hash_file(path).map_err(|e| e.1)?;
    let target = blob(dir, &sha);
    if !target.exists() {
        std::fs::create_dir_all(target.parent().expect("blobs dir")).map_err(|e| e.to_string())?;
        std::fs::copy(path, &target).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(sha)
}

/// Loads parts package `package` (its XML) into the catalog of data directory `dir`, every part
/// as a package of its own with what it names; `extras` add files and flags per part. A part
/// loaded again is replaced. Returns the parts loaded.
pub fn load_catalog(dir: &Path, package: &str, extras: &[CatalogExtra]) -> Result<usize, String> {
    let pkg = seized_store::parts_xml::from_xml(package)?;
    let registry = PropertyRegistry::standard();
    let mut doc = Document::new();
    let root = parts::new_database("Catalog");
    let root_id = root.id;
    doc.insert(root);
    let imported = parts_exchange::import(
        &doc,
        &registry,
        root_id,
        &pkg,
        Behaviour::AddNew,
        &Assignment::default(),
    )?;
    let mut session = Session::new(doc, registry);
    session
        .commit("Catalog", imported.changes)
        .map_err(|e| e.to_string())?;
    let doc = &session.doc;
    let fmt = DisplayFormat::new(Lang("en".into()), Lang("en".into()));
    let c = crate::open(dir)?;
    let mut loaded = 0;
    for o in parts::parts(doc) {
        let p = Part(o);
        let (number, variant) = (p.number().to_string(), p.variant().to_string());
        let text = |key: &str| o.get(key).map(|v| v.display(&fmt)).unwrap_or_default();
        let single = parts_exchange::export(doc, &[o.id], true, LengthUnit::Mm);
        let xml = seized_store::parts_xml::to_xml(&single);
        let accessories: Vec<String> = seized_core::part_structure::ACCESSORIES
            .of(doc, o.id)
            .iter()
            .map(|r| {
                r.text(seized_core::part_structure::ACC_PART_KEY)
                    .to_string()
            })
            .collect();
        let extra = extras
            .iter()
            .find(|e| e.number == number && e.variant == variant)
            .cloned()
            .unwrap_or_default();
        let mut data_types = vec![DataType::CommercialData];
        let macro_sha = match &extra.macro_file {
            Some(f) => {
                data_types.push(DataType::LogicMacro);
                Some(store_file(dir, f)?)
            }
            None => None,
        };
        let dxf_sha = match &extra.dxf_file {
            Some(f) => {
                data_types.push(DataType::Dxf);
                Some(store_file(dir, f)?)
            }
            None => None,
        };
        for (flag, t) in [
            (extra.function_template, DataType::FunctionTemplate),
            (extra.graphics_2d, DataType::Graphics2d),
            (extra.graphics_3d, DataType::Graphics3d),
        ] {
            if flag {
                data_types.push(t);
            }
        }
        data_types.sort();
        c.execute(
            "INSERT INTO catalog_parts (id, manufacturer, number, variant, type_number,
             order_number, product_group, designation, data_types, conformant, data_sheet,
             accessories, package, macro, dxf)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
             ON CONFLICT (number, variant) DO UPDATE SET manufacturer = ?2, type_number = ?5,
             order_number = ?6, product_group = ?7, designation = ?8, data_types = ?9,
             conformant = ?10, data_sheet = ?11, accessories = ?12, package = ?13, macro = ?14,
             dxf = ?15",
            params![
                uuid::Uuid::new_v4().to_string(),
                text(parts::MANUFACTURER_KEY),
                number,
                variant,
                text("part.type_number"),
                text("part.order_number"),
                text(parts::GROUP_KEY),
                text("part.description"),
                json(&data_types)?,
                extra.conformant,
                extra.data_sheet,
                json(&accessories)?,
                xml,
                macro_sha,
                dxf_sha
            ],
        )
        .map_err(|e| e.to_string())?;
        loaded += 1;
    }
    Ok(loaded)
}

const COLUMNS: &str = "id, manufacturer, number, variant, type_number, order_number, \
    product_group, designation, data_types, conformant, data_sheet, accessories";

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<CatalogPart> {
    Ok(CatalogPart {
        id: r.get(0)?,
        manufacturer: r.get(1)?,
        number: r.get(2)?,
        variant: r.get(3)?,
        type_number: r.get(4)?,
        order_number: r.get(5)?,
        product_group: r.get(6)?,
        designation: r.get(7)?,
        data_types: serde_json::from_str(&r.get::<_, String>(8)?).unwrap_or_default(),
        conformant: r.get::<_, i64>(9)? != 0,
        data_sheet: r.get(10)?,
        accessories: serde_json::from_str(&r.get::<_, String>(11)?).unwrap_or_default(),
    })
}

/// What `who` may use of the portal (CLD-041); both on unless an administrator turned them off.
fn access(c: &Connection, who: &Caller) -> Result<PortalAccess, ApiError> {
    Ok(c.query_row(
        "SELECT portal, requests FROM portal_access WHERE account = ?1",
        params![who.account.id],
        |r| {
            Ok(PortalAccess {
                portal: r.get::<_, i64>(0)? != 0,
                requests: r.get::<_, i64>(1)? != 0,
            })
        },
    )
    .optional()
    .map_err(internal)?
    .unwrap_or(PortalAccess {
        portal: true,
        requests: true,
    }))
}

fn must_portal(c: &Connection, who: &Caller) -> Result<(), ApiError> {
    if access(c, who)?.portal {
        Ok(())
    } else {
        Err(forbidden("use the parts catalog portal"))
    }
}

pub(crate) async fn get_access(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<PortalAccess>, ApiError> {
    with(s, h, |c, who| access(c, &who).map(axum::Json)).await
}

/// `PUT /accounts/{id}/portal`: an administrator sets a member's portal access (CLD-041).
pub(crate) async fn put_access(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(account): UrlPath<String>,
    axum::Json(a): axum::Json<PortalAccess>,
) -> Result<axum::Json<PortalAccess>, ApiError> {
    with(s, h, move |c, who| {
        if who.account.role != Role::Admin {
            return Err(forbidden("set portal access"));
        }
        let member = crate::accounts_of(c, &who.organization)?
            .into_iter()
            .any(|m| m.id == account);
        if !member {
            return Err(not_found("No such member"));
        }
        c.execute(
            "INSERT INTO portal_access (account, portal, requests) VALUES (?1, ?2, ?3)
             ON CONFLICT (account) DO UPDATE SET portal = ?2, requests = ?3",
            params![account, a.portal, a.requests],
        )
        .map_err(internal)?;
        Ok(axum::Json(a))
    })
    .await
}

fn all_parts(c: &Connection) -> Result<Vec<CatalogPart>, ApiError> {
    let mut q = c
        .prepare(&format!("SELECT {COLUMNS} FROM catalog_parts"))
        .map_err(internal)?;
    q.query_map([], row)
        .map_err(internal)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(internal)
}

/// The default rows a page (CLD-045).
const PAGE_SIZE: usize = 20;

/// `POST /catalog/search` (CLD-042): query, filters, ordered by score then number, a page.
pub(crate) async fn search(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(q): axum::Json<CatalogSearch>,
) -> Result<axum::Json<CatalogPage>, ApiError> {
    with(s, h, move |c, who| {
        must_portal(c, &who)?;
        let query = Query::parse(&q.query);
        let eq = |a: &str, b: &str| b.trim().is_empty() || a.eq_ignore_ascii_case(b.trim());
        let mut hits: Vec<(usize, CatalogPart)> = all_parts(c)?
            .into_iter()
            .filter(|p| eq(&p.manufacturer, &q.manufacturer))
            .filter(|p| eq(&p.product_group, &q.product_group))
            .filter(|p| q.data_types.iter().all(|t| p.data_types.contains(t)))
            .filter(|p| !q.conformant_only || p.conformant)
            .filter_map(|p| {
                if query.is_empty() {
                    Some((0, p))
                } else {
                    query.score(&searched_text(&p)).map(|s| (s, p))
                }
            })
            .collect();
        hits.sort_by(|(sa, a), (sb, b)| {
            sb.cmp(sa)
                .then_with(|| (&a.number, &a.variant).cmp(&(&b.number, &b.variant)))
        });
        let size = if q.page_size == 0 {
            PAGE_SIZE
        } else {
            q.page_size.min(200)
        };
        let range = seized_core::catalog::page_rows(hits.len(), size, q.page);
        Ok(axum::Json(CatalogPage {
            total: hits.len(),
            rows: hits[range].iter().map(|(_, p)| p.clone()).collect(),
        }))
    })
    .await
}

fn part_row(c: &Connection, id: &str) -> Result<CatalogPart, ApiError> {
    c.query_row(
        &format!("SELECT {COLUMNS} FROM catalog_parts WHERE id = ?1"),
        params![id],
        row,
    )
    .optional()
    .map_err(internal)?
    .ok_or_else(|| not_found("No such catalog part"))
}

/// `GET /catalog/parts/{id}` (CLD-044).
pub(crate) async fn detail(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<axum::Json<CatalogPart>, ApiError> {
    with(s, h, move |c, who| {
        must_portal(c, &who)?;
        part_row(c, &id).map(axum::Json)
    })
    .await
}

/// `GET /catalog/parts/{id}/package`: the part's parts package, as XML (CLD-046).
pub(crate) async fn package(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<Response, ApiError> {
    let xml: String = with(s, h, move |c, who| {
        must_portal(c, &who)?;
        c.query_row(
            "SELECT package FROM catalog_parts WHERE id = ?1",
            params![id],
            |r| r.get(0),
        )
        .optional()
        .map_err(internal)?
        .ok_or_else(|| not_found("No such catalog part"))
    })
    .await?;
    let mut r = Response::new(axum::body::Body::from(xml));
    r.headers_mut().insert(
        axum::http::header::CONTENT_TYPE,
        axum::http::HeaderValue::from_static("application/xml"),
    );
    Ok(r)
}

async fn file_of(
    s: AppState,
    h: HeaderMap,
    id: String,
    column: &'static str,
) -> Result<Response, ApiError> {
    let dir = s.dir.clone();
    let (f, name) = with(s, h, move |c, who| {
        must_portal(c, &who)?;
        let p = part_row(c, &id)?;
        let sha: Option<String> = c
            .query_row(
                &format!("SELECT {column} FROM catalog_parts WHERE id = ?1"),
                params![id],
                |r| r.get(0),
            )
            .map_err(internal)?;
        let sha = sha.ok_or_else(|| not_found("The part has no such data"))?;
        let f = std::fs::File::open(blob(&dir, &sha)).map_err(internal)?;
        let ext = if column == "macro" {
            seized_core::macros::Kind::Window.extension()
        } else {
            "dxf"
        };
        Ok((f, format!("{}.{ext}", p.number)))
    })
    .await?;
    let size = f.metadata().map(|m| m.len()).unwrap_or(0);
    Ok(send_blob(f, size, &name, false))
}

/// `GET /catalog/parts/{id}/macro` (CLD-047).
pub(crate) async fn macro_file(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<Response, ApiError> {
    file_of(s, h, id, "macro").await
}

/// `GET /catalog/parts/{id}/dxf` (CLD-048).
pub(crate) async fn dxf_file(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<Response, ApiError> {
    file_of(s, h, id, "dxf").await
}

/// `GET /catalog/download-list` (CLD-045).
pub(crate) async fn get_list(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Vec<CatalogPart>>, ApiError> {
    with(s, h, |c, who| {
        must_portal(c, &who)?;
        let mut q = c
            .prepare(&format!(
                "SELECT {} FROM catalog_parts p JOIN download_lists l ON l.part = p.id
                 WHERE l.account = ?1 ORDER BY l.position",
                COLUMNS
                    .split(", ")
                    .map(|k| format!("p.{k}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
            .map_err(internal)?;
        q.query_map(params![who.account.id], row)
            .map_err(internal)?
            .collect::<Result<Vec<_>, _>>()
            .map(axum::Json)
            .map_err(internal)
    })
    .await
}

/// `PUT /catalog/download-list`: the list, in order (CLD-045).
pub(crate) async fn put_list(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(ids): axum::Json<Vec<String>>,
) -> Result<StatusCode, ApiError> {
    with(s, h, move |c, who| {
        must_portal(c, &who)?;
        let tx = c.unchecked_transaction().map_err(internal)?;
        tx.execute(
            "DELETE FROM download_lists WHERE account = ?1",
            params![who.account.id],
        )
        .map_err(internal)?;
        for (k, id) in ids.iter().enumerate() {
            part_row(&tx, id)?;
            tx.execute(
                "INSERT OR IGNORE INTO download_lists (account, part, position) VALUES (?1, ?2, ?3)",
                params![who.account.id, id, k as i64],
            )
            .map_err(internal)?;
        }
        tx.commit().map_err(internal)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `POST /catalog/parts/{id}/feedback` (CLD-049): refused without consent.
pub(crate) async fn feedback(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(f): axum::Json<Feedback>,
) -> Result<StatusCode, ApiError> {
    with(s, h, move |c, who| {
        must_portal(c, &who)?;
        part_row(c, &id)?;
        if !seized_core::catalog::can_submit(&f) {
            return Err(bad(
                "Feedback needs a kind and the consent to data protection",
            ));
        }
        c.execute(
            "INSERT INTO catalog_feedback (id, part, account, kind, text, created)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                uuid::Uuid::new_v4().to_string(),
                id,
                who.account.id,
                f.kind.trim(),
                f.text,
                now()
            ],
        )
        .map_err(internal)?;
        Ok(StatusCode::CREATED)
    })
    .await
}

/// `POST /catalog/requests` (CLD-050): needs the request access, consent and a part.
pub(crate) async fn request(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(r): axum::Json<PartRequest>,
) -> Result<(StatusCode, axum::Json<PartRequestRow>), ApiError> {
    with(s, h, move |c, who| {
        if !access(c, &who)?.requests {
            return Err(forbidden("request parts"));
        }
        if !r.consent {
            return Err(bad(
                "A request needs the consent to forward your contact data",
            ));
        }
        if r.manufacturer.trim().is_empty()
            || (r.part_number.trim().is_empty()
                && r.type_number.trim().is_empty()
                && r.order_number.trim().is_empty())
        {
            return Err(bad(
                "A request needs the manufacturer and a part, type or order number",
            ));
        }
        let row = PartRequestRow {
            id: uuid::Uuid::new_v4().to_string(),
            request: r,
            requested_by: who.account.id.clone(),
            created: now(),
            status: "Requested".into(),
        };
        c.execute(
            "INSERT INTO part_requests (id, organization, account, request, created, status)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                row.id,
                who.organization,
                row.requested_by,
                serde_json::to_string(&row.request).map_err(internal)?,
                row.created,
                row.status
            ],
        )
        .map_err(internal)?;
        Ok((StatusCode::CREATED, axum::Json(row)))
    })
    .await
}

/// `GET /catalog/requests`: the organization's requests with their status (CLD-050).
pub(crate) async fn requests(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Vec<PartRequestRow>>, ApiError> {
    with(s, h, |c, who| {
        if !access(c, &who)?.requests {
            return Err(forbidden("see part requests"));
        }
        let mut q = c
            .prepare(
                "SELECT id, account, request, created, status FROM part_requests
                 WHERE organization = ?1 ORDER BY created DESC",
            )
            .map_err(internal)?;
        let rows: Vec<(String, String, String, i64, String)> = q
            .query_map(params![who.organization], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })
            .map_err(internal)?
            .collect::<Result<_, _>>()
            .map_err(internal)?;
        Ok(axum::Json(
            rows.into_iter()
                .filter_map(|(id, by, req, created, status)| {
                    serde_json::from_str(&req)
                        .ok()
                        .map(|request| PartRequestRow {
                            id,
                            request,
                            requested_by: by,
                            created,
                            status,
                        })
                })
                .collect(),
        ))
    })
    .await
}
