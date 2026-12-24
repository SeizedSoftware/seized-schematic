//! The parts catalog portal (T9.13, ADR-0151; spec CLD-041 … CLD-050): a server-wide catalog
//! of single-part packages the operator loads, its search, members' access, download lists,
//! feedback and part requests.

pub(crate) mod load;
pub(crate) mod more;

use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use rusqlite::{Connection, OptionalExtension, params};
use seized_core::catalog::{Query, page_rows, searched_text};
use seized_core::cloud::{
    CatalogPage, CatalogPart, CatalogSearch, Feedback, PartRequest, PartRequestRow, PortalAccess,
};
use seized_core::cloud_accounts::{Product, ProductRole, Roles};

use crate::storage::{bad, blob, not_found, send_blob};
use crate::{ApiError, AppState, Caller, forbidden, internal, now, with};

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS catalog_parts (
    id TEXT PRIMARY KEY, manufacturer TEXT NOT NULL, number TEXT NOT NULL,
    variant TEXT NOT NULL, type_number TEXT NOT NULL, order_number TEXT NOT NULL,
    product_group TEXT NOT NULL, designation TEXT NOT NULL, data_types TEXT NOT NULL,
    conformant INTEGER NOT NULL, data_sheet TEXT, accessories TEXT NOT NULL,
    package TEXT NOT NULL, macro TEXT, dxf TEXT,
    catalog TEXT NOT NULL DEFAULT '', classes TEXT NOT NULL DEFAULT '[]',
    properties TEXT NOT NULL DEFAULT '{}', graphics TEXT,
    UNIQUE (number, variant));
CREATE TABLE IF NOT EXISTS catalog_selectors (
    id TEXT PRIMARY KEY, selector TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS catalog_manufacturers (
    name TEXT PRIMARY KEY COLLATE NOCASE, contact TEXT NOT NULL);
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

const COLUMNS: &str = "id, manufacturer, number, variant, type_number, order_number, \
    product_group, designation, data_types, conformant, data_sheet, accessories, catalog, classes";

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
        catalog: r.get(12)?,
        classes: serde_json::from_str(&r.get::<_, String>(13)?).unwrap_or_default(),
    })
}

/// What `who` may use of the portal (CLD-041).
pub(crate) fn access(c: &Connection, who: &Caller) -> Result<PortalAccess, ApiError> {
    let has = |p| crate::accounts::role_in(c, &who.account.id, p).map(|r| r.is_some());
    Ok(PortalAccess {
        portal: has(Product::Portal)?,
        requests: has(Product::PartRequests)?,
    })
}

pub(crate) fn must_portal(c: &Connection, who: &Caller) -> Result<(), ApiError> {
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
        if !who.manages {
            return Err(forbidden("set portal access"));
        }
        let member = crate::accounts_of(c, &who.organization)?
            .into_iter()
            .any(|m| m.id == account);
        if !member {
            return Err(not_found("No such member"));
        }
        for (product, has) in [
            (Product::Portal, a.portal),
            (Product::PartRequests, a.requests),
        ] {
            if has {
                let role = Roles::from([(product, ProductRole::User)]);
                crate::accounts::give_roles(c, &account, &role, "")?;
            } else {
                crate::accounts::members::unassign(c, &account, product)?;
            }
        }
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

/// The parts `q` finds, best first, a page of them (CLD-042).
pub(crate) fn find(c: &Connection, q: &CatalogSearch) -> Result<CatalogPage, ApiError> {
    let query = Query::parse(&q.query);
    let eq = |a: &str, b: &str| b.trim().is_empty() || a.eq_ignore_ascii_case(b.trim());
    let mut hits: Vec<(usize, CatalogPart)> = all_parts(c)?
        .into_iter()
        .filter(|p| eq(&p.manufacturer, &q.manufacturer))
        .filter(|p| eq(&p.product_group, &q.product_group))
        .filter(|p| eq(&p.catalog, &q.catalog))
        .filter(|p| q.class.trim().is_empty() || p.classes.iter().any(|k| eq(k, &q.class)))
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
    let range = page_rows(hits.len(), size, q.page);
    Ok(CatalogPage {
        total: hits.len(),
        rows: hits[range].iter().map(|(_, p)| p.clone()).collect(),
    })
}

/// `POST /catalog/search` (CLD-042): query, filters, ordered by score then number, a page.
pub(crate) async fn search(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(q): axum::Json<CatalogSearch>,
) -> Result<axum::Json<CatalogPage>, ApiError> {
    with(s, h, move |c, who| {
        must_portal(c, &who)?;
        find(c, &q).map(axum::Json)
    })
    .await
}

/// The parts package of catalog part `id`, as XML.
pub(crate) fn package_of(c: &Connection, id: &str) -> Result<String, ApiError> {
    c.query_row(
        "SELECT package FROM catalog_parts WHERE id = ?1",
        params![id],
        |r| r.get(0),
    )
    .optional()
    .map_err(internal)?
    .ok_or_else(|| not_found("No such catalog part"))
}

/// The macro the catalog has for a part: its blob and its file name.
pub(crate) fn part_macro(
    c: &Connection,
    number: &str,
    variant: &str,
) -> Result<Option<(String, String)>, ApiError> {
    let sha: Option<String> = c
        .query_row(
            "SELECT macro FROM catalog_parts WHERE number = ?1 AND variant = ?2",
            params![number, variant],
            |r| r.get(0),
        )
        .optional()
        .map_err(internal)?
        .flatten();
    let ext = seized_core::macros::Kind::Window.extension();
    Ok(sha.map(|sha| (sha, format!("{}.{ext}", file_name(number)))))
}

/// `number` as a file name, which holds none of the characters a part number may have.
fn file_name(number: &str) -> String {
    number.replace(|c: char| "/\\:*?\"<>|".contains(c) || c.is_control(), "_")
}

pub(crate) fn part_row(c: &Connection, id: &str) -> Result<CatalogPart, ApiError> {
    c.query_row(
        &format!("SELECT {COLUMNS} FROM catalog_parts WHERE id = ?1"),
        params![id],
        row,
    )
    .optional()
    .map_err(internal)?
    .ok_or_else(|| not_found("No such catalog part"))
}

/// `GET /catalog/parts/{id}/package`: the part's parts package, as XML (CLD-046).
pub(crate) async fn package(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<Response, ApiError> {
    let xml: String = with(s, h, move |c, who| {
        must_portal(c, &who)?;
        package_of(c, &id)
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
        Ok((f, format!("{}.{ext}", file_name(&p.number))))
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
        let part = part_row(c, &id)?;
        if !seized_core::catalog::can_submit(&f) {
            return Err(bad(
                "Feedback needs a kind and the consent to data protection",
            ));
        }
        crate::accounts::limit(
            c,
            &format!("catalog mail:{}", who.account.id),
            30,
            24 * 3600,
        )?;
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
        more::forward(
            c,
            &who,
            &part.manufacturer,
            &format!("Feedback on {}: {}", part.number, f.kind.trim()),
            &[
                ("Part number", &part.number),
                ("Type number", &part.type_number),
                ("Order number", &part.order_number),
                ("Kind", f.kind.trim()),
                ("Text", &f.text),
            ],
        )?;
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
        crate::accounts::limit(
            c,
            &format!("catalog mail:{}", who.account.id),
            30,
            24 * 3600,
        )?;
        let forwarded = more::forward(
            c,
            &who,
            &r.manufacturer,
            &format!("Request for the data of {}", more::named(&r)),
            &[
                ("Part number", &r.part_number),
                ("Type number", &r.type_number),
                ("Order number", &r.order_number),
                ("Text", &r.text),
            ],
        )?;
        let row = PartRequestRow {
            id: uuid::Uuid::new_v4().to_string(),
            request: r,
            requested_by: who.account.id.clone(),
            created: now(),
            status: if forwarded { "Forwarded" } else { "Requested" }.into(),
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
