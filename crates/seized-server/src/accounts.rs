//! People and organizations (T14.30, ADR-0301, ADR-0302; spec CLD-001 … CLD-026): who somebody
//! is ([`identity`]), how they prove it ([`credentials`], [`openid`]), and what the members of
//! an organization may use ([`organizations`], [`members`], [`teams`]).
//!
//! An `identities` row is a person. An `accounts` row is that person's membership of one
//! organization: projects, grants and orders refer to it, and it stays when the member leaves.

pub(crate) mod credentials;
pub(crate) mod devices;
pub(crate) mod directory;
pub(crate) mod identity;
pub(crate) mod mail;
pub(crate) mod members;
pub(crate) mod notices;
pub mod openid;
pub(crate) mod organizations;
pub(crate) mod teams;
pub(crate) mod tokens;
pub(crate) mod two_factor;

use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use rusqlite::{Connection, OptionalExtension, params};
use seized_core::cloud::{API, Account};
use seized_core::cloud_access::Role;
use seized_core::cloud_accounts::{OrganizationKind, Product, ProductRole, Roles, Step};

use crate::{ApiError, AppState, Caller, hash, internal, now};

/// The tables, beside `organizations`, `accounts`, `tokens` and `teams`.
pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS identities (
    id TEXT PRIMARY KEY, email TEXT NOT NULL, name TEXT NOT NULL,
    profile TEXT NOT NULL DEFAULT '{}', picture BLOB, settings TEXT NOT NULL DEFAULT '{}',
    created INTEGER NOT NULL,
    -- The address was confirmed, here or by a provider that checks addresses.
    confirmed INTEGER NOT NULL);
-- The native accounts: one an identity, one an address.
CREATE TABLE IF NOT EXISTS native_accounts (
    identity TEXT PRIMARY KEY REFERENCES identities(id) ON DELETE CASCADE,
    email TEXT NOT NULL UNIQUE COLLATE NOCASE, password TEXT NOT NULL,
    totp TEXT, totp_step INTEGER NOT NULL DEFAULT 0, pending_totp TEXT,
    recovery_used INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS recovery_codes (
    identity TEXT NOT NULL REFERENCES identities(id) ON DELETE CASCADE, hash TEXT NOT NULL,
    PRIMARY KEY (identity, hash));
CREATE TABLE IF NOT EXISTS external_accounts (
    id TEXT PRIMARY KEY, identity TEXT NOT NULL REFERENCES identities(id) ON DELETE CASCADE,
    provider TEXT NOT NULL REFERENCES providers(key), subject TEXT NOT NULL, label TEXT NOT NULL,
    UNIQUE (provider, subject));
CREATE TABLE IF NOT EXISTS providers (
    key TEXT PRIMARY KEY, name TEXT NOT NULL, kind TEXT NOT NULL, issuer TEXT NOT NULL,
    client TEXT NOT NULL, secret TEXT NOT NULL, directory TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS sessions (
    hash TEXT PRIMARY KEY, identity TEXT NOT NULL REFERENCES identities(id) ON DELETE CASCADE,
    account TEXT REFERENCES accounts(id), provider TEXT NOT NULL, program TEXT,
    code_needed INTEGER NOT NULL, created INTEGER NOT NULL, expires INTEGER NOT NULL,
    proved INTEGER NOT NULL DEFAULT 0, tenant TEXT NOT NULL DEFAULT '',
    -- What reads the directory in the person's name, from which provider and tenant.
    directory TEXT NOT NULL DEFAULT '', directory_tenant TEXT NOT NULL DEFAULT '',
    directory_token TEXT NOT NULL DEFAULT '', directory_expires INTEGER NOT NULL DEFAULT 0);
-- A sign-in at a provider that is under way.
CREATE TABLE IF NOT EXISTS external_flows (
    state TEXT PRIMARY KEY, provider TEXT NOT NULL, nonce TEXT NOT NULL, verifier TEXT NOT NULL,
    purpose TEXT NOT NULL, session TEXT, invitation TEXT, created INTEGER NOT NULL,
    expires INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS devices (
    hash TEXT PRIMARY KEY, code TEXT NOT NULL UNIQUE, name TEXT NOT NULL,
    expires INTEGER NOT NULL, session TEXT);
-- The codes sent to addresses, and the tickets confirmed ones became.
CREATE TABLE IF NOT EXISTS confirmations (
    request TEXT PRIMARY KEY, purpose TEXT NOT NULL, email TEXT NOT NULL COLLATE NOCASE,
    code TEXT NOT NULL, expires INTEGER NOT NULL, tries INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS tickets (
    hash TEXT PRIMARY KEY, email TEXT NOT NULL, expires INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS attempts (
    key TEXT PRIMARY KEY, count INTEGER NOT NULL, until INTEGER NOT NULL, last INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS account_roles (
    account TEXT NOT NULL REFERENCES accounts(id), product TEXT NOT NULL, role TEXT NOT NULL,
    -- '' given by hand, 'team' by the templates of the member's teams, else the id of the
    -- default template it came with.
    via TEXT NOT NULL DEFAULT '', PRIMARY KEY (account, product));
CREATE TABLE IF NOT EXISTS role_templates (
    id TEXT PRIMARY KEY, organization TEXT NOT NULL REFERENCES organizations(id),
    name TEXT NOT NULL, standard INTEGER NOT NULL, roles TEXT NOT NULL,
    UNIQUE (organization, name));
CREATE TABLE IF NOT EXISTS invitations (
    account TEXT PRIMARY KEY REFERENCES accounts(id), hash TEXT NOT NULL,
    created INTEGER NOT NULL, expires INTEGER NOT NULL, mail INTEGER);
CREATE TABLE IF NOT EXISTS notices (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    account TEXT NOT NULL REFERENCES accounts(id), created INTEGER NOT NULL,
    kind TEXT NOT NULL, subject TEXT NOT NULL, read INTEGER NOT NULL DEFAULT 0);
";

/// The columns older databases lack: table, column, definition.
const COLUMNS: &[(&str, &str, &str)] = &[
    ("organizations", "kind", "TEXT NOT NULL DEFAULT 'company'"),
    ("organizations", "main_admin", "TEXT"),
    ("organizations", "customer", "TEXT"),
    ("organizations", "serial", "TEXT"),
    ("organizations", "deleted", "INTEGER"),
    ("organizations", "policy", "TEXT NOT NULL DEFAULT '{}'"),
    // The connected directory: the provider's key and the tenant.
    ("organizations", "directory", "TEXT NOT NULL DEFAULT ''"),
    ("organizations", "tenant", "TEXT NOT NULL DEFAULT ''"),
    ("accounts", "identity", "TEXT REFERENCES identities(id)"),
    ("accounts", "state", "TEXT NOT NULL DEFAULT 'joined'"),
    ("accounts", "since", "INTEGER"),
    // The user's id in the connected directory, for members that come from there.
    ("accounts", "directory", "TEXT"),
    ("tokens", "id", "TEXT"),
    ("tokens", "name", "TEXT NOT NULL DEFAULT ''"),
    ("tokens", "product", "TEXT"),
    ("tokens", "created", "INTEGER"),
    ("tokens", "reminded", "INTEGER NOT NULL DEFAULT 0"),
    ("teams", "short", "TEXT NOT NULL DEFAULT ''"),
    ("teams", "description", "TEXT NOT NULL DEFAULT ''"),
    ("teams", "template", "TEXT"),
    ("teams", "directory", "TEXT"),
];

fn has_column(c: &Connection, table: &str, column: &str) -> Result<bool, String> {
    c.query_row(
        "SELECT COUNT(*) FROM pragma_table_info(?1) WHERE name = ?2",
        params![table, column],
        |r| r.get::<_, i64>(0),
    )
    .map(|n| n > 0)
    .map_err(|e| e.to_string())
}

/// Brings a database made before there were identities up to date: its organizations are
/// company organizations, and each member's one role becomes roles by product (ADR-0301).
pub(crate) fn upgrade(c: &Connection) -> Result<(), String> {
    let tx = c.unchecked_transaction().map_err(|e| e.to_string())?;
    for (table, column, definition) in COLUMNS {
        if !has_column(&tx, table, column)? {
            tx.execute_batch(&format!(
                "ALTER TABLE {table} ADD COLUMN {column} {definition}"
            ))
            .map_err(|e| e.to_string())?;
        }
    }
    if has_column(&tx, "accounts", "role")? {
        // A database older than the portal has no such table.
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS portal_access (
                 account TEXT PRIMARY KEY, portal INTEGER NOT NULL, requests INTEGER NOT NULL);",
        )
        .map_err(|e| e.to_string())?;
        let members: Vec<(String, String)> = tx
            .prepare("SELECT id, role FROM accounts")
            .and_then(|mut q| {
                q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                    .collect::<Result<_, _>>()
            })
            .map_err(|e| e.to_string())?;
        for (id, role) in members {
            let role = Role::from_label(&role).unwrap_or(Role::Guest);
            let mut roles = seized_core::cloud_accounts::roles_from(role);
            let access: Option<(bool, bool)> = tx
                .query_row(
                    "SELECT portal, requests FROM portal_access WHERE account = ?1",
                    params![id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            if let Some((portal, requests)) = access {
                if !portal {
                    roles.remove(&Product::Portal);
                }
                if !requests {
                    roles.remove(&Product::PartRequests);
                }
            }
            give_roles(&tx, &id, &roles, "").map_err(|e| e.1)?;
        }
        tx.execute_batch(
            "UPDATE organizations SET main_admin =
                 (SELECT id FROM accounts WHERE organization = organizations.id
                  AND role = 'Admin' ORDER BY rowid LIMIT 1) WHERE main_admin IS NULL;
             ALTER TABLE accounts DROP COLUMN role;
             DROP TABLE portal_access;",
        )
        .map_err(|e| e.to_string())?;
    }
    // Every token can be listed and deleted.
    tx.execute(
        "UPDATE tokens SET id = lower(hex(randomblob(16))) WHERE id IS NULL",
        [],
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())
}

/// Gives member `account` each of `roles`, replacing what it had in those products.
pub(crate) fn give_roles(
    c: &Connection,
    account: &str,
    roles: &Roles,
    via: &str,
) -> Result<(), ApiError> {
    for (p, r) in roles {
        c.execute(
            "INSERT INTO account_roles (account, product, role, via) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (account, product) DO UPDATE SET role = ?3, via = ?4",
            params![account, p.key(), r.label(), via],
        )
        .map_err(internal)?;
    }
    Ok(())
}

/// Member `account`'s roles.
pub(crate) fn roles_of(c: &Connection, account: &str) -> Result<Roles, ApiError> {
    let mut q = c
        .prepare_cached("SELECT product, role FROM account_roles WHERE account = ?1")
        .map_err(internal)?;
    let rows: Vec<(String, String)> = q
        .query_map(params![account], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(internal)?
        .collect::<Result<_, _>>()
        .map_err(internal)?;
    Ok(rows
        .iter()
        .filter_map(|(p, r)| Some((Product::from_key(p)?, ProductRole::from_label(r)?)))
        .collect())
}

/// Member `account`'s role in `product`.
pub(crate) fn role_in(
    c: &Connection,
    account: &str,
    product: Product,
) -> Result<Option<ProductRole>, ApiError> {
    Ok(c.query_row(
        "SELECT role FROM account_roles WHERE account = ?1 AND product = ?2",
        params![account, product.key()],
        |r| r.get::<_, String>(0),
    )
    .optional()
    .map_err(internal)?
    .and_then(|r| ProductRole::from_label(&r)))
}

pub(crate) fn kind_of(text: &str) -> OrganizationKind {
    if text == "free" {
        OrganizationKind::Free
    } else {
        OrganizationKind::Company
    }
}

/// The product the API path `path` belongs to; none for what every member may ask.
fn product_of(path: &str) -> Option<Product> {
    let first = path
        .strip_prefix(API)?
        .trim_start_matches('/')
        .split('/')
        .next()?;
    match first {
        "folders"
        | "items"
        | "parts-databases"
        | "function-definitions"
        | "config-models"
        | "schemes"
        | "orders"
        | "order-models"
        | "monitoring"
        | "production" => Some(Product::DataManagement),
        // Listing the workers is for whoever sees the jobs; the rest is a worker's own.
        "jobs" if path.contains("/jobs/workers/") => Some(Product::Worker),
        "jobs" => Some(Product::DataManagement),
        "viewer" => Some(Product::Viewer),
        "documentations" => Some(Product::Documentation),
        "library" => Some(Product::Library),
        "generator" => Some(Product::Typicals),
        // What the caller may use of the portal is asked by those who may not, too.
        "catalog" if path.ends_with("/catalog/access") => None,
        "catalog" if path.ends_with("/catalog/requests") => Some(Product::PartRequests),
        "catalog" => Some(Product::Portal),
        "downloads" => Some(Product::Downloads),
        _ => None,
    }
}

/// The header [`mark_product`] tells the handlers the product with.
const PRODUCT: &str = "seized-product";

/// The header the handlers read the client's network address from.
const CLIENT: &str = "seized-client";

/// The header that says the server is reached over HTTPS.
const SECURE: &str = "seized-secure";

/// The network a request comes from, for the limits: an IPv4 address, or the /64 network an
/// IPv6 subscriber has to themselves. A reverse proxy is believed about whom it speaks for,
/// when it is on this computer or named in `proxies`; from anyone else the header is a claim.
/// Empty when it is not known: the requests of one computer behind a proxy that does not say
/// must not count against everybody.
fn client_of(
    peer: Option<std::net::IpAddr>,
    headers: &HeaderMap,
    proxies: &[std::net::IpAddr],
) -> String {
    use std::net::IpAddr;
    let Some(peer) = peer.map(|p| p.to_canonical()) else {
        return String::new();
    };
    let address = if peer.is_loopback() || proxies.contains(&peer) {
        // The last entry is the one the proxy added.
        headers
            .get_all("x-forwarded-for")
            .iter()
            .next_back()
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.rsplit(',').next())
            .and_then(|v| v.trim().parse::<IpAddr>().ok())
            .map(|a| a.to_canonical())
    } else {
        Some(peer)
    };
    match address {
        None => String::new(),
        Some(IpAddr::V4(a)) => a.to_string(),
        Some(IpAddr::V6(a)) => {
            let s = a.segments();
            format!("{:x}:{:x}:{:x}:{:x}", s[0], s[1], s[2], s[3])
        }
    }
}

/// The client as [`mark_request`] noted it; empty when it is not known.
pub(crate) fn client(headers: &HeaderMap) -> &str {
    headers
        .get(CLIENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
}

/// Notes on each request which product its path belongs to, so that every handler checks the
/// caller's role in that product and a token of another one is refused (CLD-012, CLD-018),
/// and which client it comes from. What a client sends under those names is dropped.
pub(crate) async fn mark_request(
    axum::extract::State(s): axum::extract::State<AppState>,
    mut req: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    let product = match product_of(req.uri().path()) {
        // A worker registers where the list of workers is read.
        Some(Product::DataManagement)
            if req.method() == axum::http::Method::POST
                && req.uri().path().ends_with("/jobs/workers") =>
        {
            Some(Product::Worker)
        }
        p => p,
    };
    let peer = req
        .extensions()
        .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
        .map(|a| a.0.ip());
    let client = client_of(peer, req.headers(), &s.proxies);
    let headers = req.headers_mut();
    headers.remove(PRODUCT);
    headers.remove(CLIENT);
    headers.remove(SECURE);
    if let Ok(v) = HeaderValue::from_str(&client) {
        headers.insert(CLIENT, v);
    }
    if s.url.starts_with("https://") {
        headers.insert(SECURE, HeaderValue::from_static("1"));
    }
    if let Some(p) = product {
        headers.insert(PRODUCT, HeaderValue::from_static(p.key()));
    }
    next.run(req).await
}

pub(crate) fn unauthorized() -> ApiError {
    ApiError(
        StatusCode::UNAUTHORIZED,
        "A valid token or sign-in is needed".into(),
    )
}

/// The header a browser's page sends with its cookie. Another site cannot send it without
/// asking first, which this server never allows, so a cookie alone never acts for anyone.
pub(crate) const PAGE_HEADER: &str = "seized-page";

/// The cookie a browser's sign-in is kept in.
const COOKIE: &str = "seized-session";

/// The secret a request carries: a token or a program's sign-in in `Authorization`, a
/// browser's sign-in in the cookie.
pub(crate) fn secret_of(headers: &HeaderMap) -> Option<String> {
    let bearer = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(s) = bearer {
        return Some(s.to_string());
    }
    headers.get(PAGE_HEADER)?;
    cookie(headers, COOKIE)
}

/// What browsers let only this very host set, over HTTPS: a neighbour below the same domain
/// cannot plant a cookie of that name.
const HOST: &str = "__Host-";

/// The value of cookie `name`, which [`kept`] made.
pub(crate) fn cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    let name = if headers.contains_key(SECURE) {
        format!("{HOST}{name}")
    } else {
        name.to_string()
    };
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|c| c.trim().split_once('='))
        .find(|(n, _)| *n == name)
        .map(|(_, v)| v.to_string())
}

/// The `Set-Cookie` value keeping `value` as cookie `name` for `seconds` (0 removes it).
pub(crate) fn kept(
    s: &crate::Shared,
    name: &str,
    value: &str,
    same_site: &str,
    seconds: i64,
) -> HeaderValue {
    let (host, secure) = if s.url.starts_with("https://") {
        (HOST, "; Secure")
    } else {
        ("", "")
    };
    // A secret is hexadecimal, so the value is always a valid header.
    HeaderValue::from_str(&format!(
        "{host}{name}={value}; Path=/; HttpOnly; SameSite={same_site}; Max-Age={seconds}{secure}"
    ))
    .unwrap_or_else(|_| HeaderValue::from_static(""))
}

/// The cookie keeping sign-in `secret` for `seconds`.
pub(crate) fn session_cookie(s: &AppState, secret: &str, seconds: i64) -> HeaderValue {
    kept(s, COOKIE, secret, "Strict", seconds)
}

/// A sign-in as the request carries it.
pub(crate) struct Session {
    pub(crate) hash: String,
    pub(crate) identity: String,
    pub(crate) account: Option<String>,
    /// The provider it came through; empty for the native account.
    pub(crate) provider: String,
    /// The tenant of the provider's directory the person signed in from.
    pub(crate) tenant: String,
    /// The program signed in; none for a browser.
    pub(crate) program: Option<String>,
    pub(crate) code_needed: bool,
    pub(crate) proved: i64,
}

fn find_session(c: &Connection, secret: &str) -> Result<Option<Session>, ApiError> {
    c.query_row(
        "SELECT hash, identity, account, provider, tenant, program, code_needed, proved
         FROM sessions WHERE hash = ?1 AND expires >= ?2",
        params![hash(secret), now()],
        |r| {
            Ok(Session {
                hash: r.get(0)?,
                identity: r.get(1)?,
                account: r.get(2)?,
                provider: r.get(3)?,
                tenant: r.get(4)?,
                program: r.get(5)?,
                code_needed: r.get(6)?,
                proved: r.get(7)?,
            })
        },
    )
    .optional()
    .map_err(internal)
}

/// The sign-in of a request, which may still need its code.
pub(crate) fn any_session(c: &Connection, headers: &HeaderMap) -> Result<Session, ApiError> {
    let secret = secret_of(headers).ok_or_else(unauthorized)?;
    find_session(c, &secret)?.ok_or_else(unauthorized)
}

/// The sign-in of a request with everything it asked for.
pub(crate) fn session(c: &Connection, headers: &HeaderMap) -> Result<Session, ApiError> {
    let s = any_session(c, headers)?;
    if s.code_needed {
        return Err(ApiError(
            StatusCode::UNAUTHORIZED,
            "Enter the code of your authenticator app".into(),
        ));
    }
    Ok(s)
}

/// How long a proof holds (CLD-010).
pub(crate) const PROOF: i64 = 300;

/// [`session`], refused unless the person proved who they are within [`PROOF`] seconds: for
/// what changes the sign-in or hands out access (CLD-010, CLD-011, CLD-012).
pub(crate) fn proved_session(c: &Connection, headers: &HeaderMap) -> Result<Session, ApiError> {
    let s = session(c, headers)?;
    if s.proved + PROOF < now() {
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "Confirm your sign-in first".into(),
        ));
    }
    Ok(s)
}

/// What organization `org` still asks of `s` (CLD-022).
pub(crate) fn step_for(c: &Connection, s: &Session, org: &str) -> Result<Step, ApiError> {
    let policy = organizations::policy(c, org)?;
    if policy.directory {
        let (provider, tenant) = organizations::directory(c, org)?;
        if s.provider != provider || s.tenant != tenant {
            return Ok(Step::Directory);
        }
    }
    if policy.two_factor && s.provider.is_empty() && !two_factor::enabled(c, &s.identity)? {
        return Ok(Step::Enroll);
    }
    Ok(Step::Ready)
}

/// The member `account` with who they are, when the organization is there and they are in it.
fn member(c: &Connection, account: &str) -> Result<Option<(Account, String, String)>, ApiError> {
    c.query_row(
        "SELECT a.id, a.email, a.name, a.organization, o.main_admin
         FROM accounts a JOIN organizations o ON o.id = a.organization
         WHERE a.id = ?1 AND a.state = 'joined' AND o.deleted IS NULL",
        params![account],
        |r| {
            Ok((
                Account {
                    id: r.get(0)?,
                    email: r.get(1)?,
                    name: r.get(2)?,
                    role: None,
                },
                r.get(3)?,
                r.get::<_, Option<String>>(4)?.unwrap_or_default(),
            ))
        },
    )
    .optional()
    .map_err(internal)
}

pub(crate) fn other_product(p: Product) -> ApiError {
    ApiError(
        StatusCode::FORBIDDEN,
        format!("This token is not for {}", p.label()),
    )
}

pub(crate) fn no_role(p: Product) -> ApiError {
    ApiError(
        StatusCode::FORBIDDEN,
        format!("You have no role in {}", p.label()),
    )
}

/// The caller of a request: the member its token or sign-in names, with the role they have in
/// the product the request is for.
pub(crate) fn caller(c: &Connection, headers: &HeaderMap) -> Result<Caller, ApiError> {
    let secret = secret_of(headers).ok_or_else(unauthorized)?;
    let token: Option<(String, Option<i64>, Option<String>)> = c
        .query_row(
            "SELECT account, expires, product FROM tokens WHERE hash = ?1",
            params![hash(&secret)],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(internal)?;
    let signed_in = token.is_none();
    let (id, expires, scope) = match token {
        Some((_, Some(e), _)) if e < now() => return Err(unauthorized()),
        Some((account, expires, scope)) => {
            // An unknown scope opens nothing.
            let scope = match scope {
                None => None,
                Some(p) => Some(Product::from_key(&p).ok_or_else(unauthorized)?),
            };
            (account, expires, scope)
        }
        None => {
            let s = session(c, headers)?;
            let account = s.account.clone().ok_or_else(|| {
                ApiError(StatusCode::FORBIDDEN, "Choose an organization first".into())
            })?;
            let (_, org, _) = member(c, &account)?.ok_or_else(unauthorized)?;
            match step_for(c, &s, &org)? {
                Step::Enroll => {
                    return Err(ApiError(
                        StatusCode::FORBIDDEN,
                        "This organization asks for two factors: set them up first".into(),
                    ));
                }
                Step::Directory => {
                    return Err(ApiError(
                        StatusCode::FORBIDDEN,
                        "This organization takes its directory's accounts only".into(),
                    ));
                }
                _ => {}
            }
            (account, None, None)
        }
    };
    let (mut account, organization, main_admin) = member(c, &id)?.ok_or_else(unauthorized)?;
    let roles = roles_of(c, &id)?;
    account.role = roles.get(&Product::DataManagement).map(|r| r.access());
    let product = headers
        .get(PRODUCT)
        .and_then(|v| v.to_str().ok())
        .and_then(Product::from_key);
    let role = match product {
        None => Role::Guest,
        Some(p) => {
            if scope.is_some_and(|s| s != p) {
                return Err(other_product(p));
            }
            if p == Product::Worker {
                // A worker's word is taken for job results and mails: whoever runs one is
                // somebody the operator made a contract with (ADR-0311).
                organizations::must_company(c, &organization, "job workers")?;
            }
            roles.get(&p).ok_or_else(|| no_role(p))?.access()
        }
    };
    let main = main_admin == id;
    let whole = scope.is_none_or(|s| s == Product::UserManagement);
    Ok(Caller {
        signed_in,
        any_role: main || !roles.is_empty(),
        manages: whole && (main || roles.contains_key(&Product::UserManagement)),
        main_administrator: whole && main,
        account,
        role,
        organization,
        expires,
        scope,
    })
}

/// Runs `f` with the database, off the async workers.
pub(crate) async fn db<T: Send + 'static>(
    s: &AppState,
    f: impl FnOnce(&Connection) -> Result<T, ApiError> + Send + 'static,
) -> Result<T, ApiError> {
    let s = s.clone();
    tokio::task::spawn_blocking(move || f(&s.db()))
        .await
        .map_err(internal)?
}

/// [`db`] in a transaction: nothing stays of what an error interrupts.
pub(crate) async fn change<T: Send + 'static>(
    s: &AppState,
    f: impl FnOnce(&Connection) -> Result<T, ApiError> + Send + 'static,
) -> Result<T, ApiError> {
    db(s, move |c| {
        let tx = c.unchecked_transaction().map_err(internal)?;
        let out = f(&tx)?;
        tx.commit().map_err(internal)?;
        Ok(out)
    })
    .await
}

/// The turns of the slow steps, by what they wait for: hashing takes 19 MiB each, a provider
/// or a directory may be out of reach, and neither holds up the others.
pub(crate) struct Turns {
    pub(crate) hashing: tokio::sync::Semaphore,
    pub(crate) providers: tokio::sync::Semaphore,
    pub(crate) directories: tokio::sync::Semaphore,
    pub(crate) assistants: tokio::sync::Semaphore,
}

impl Default for Turns {
    fn default() -> Turns {
        let of = tokio::sync::Semaphore::new;
        Turns {
            hashing: of(4),
            providers: of(16),
            directories: of(8),
            assistants: of(32),
        }
    }
}

/// How long a request waits for its turn before it is told to come back.
const PATIENCE: std::time::Duration = std::time::Duration::from_secs(15);

/// Runs slow `f` without the database when it is its turn in `turns`.
pub(crate) async fn slowly<T: Send + 'static>(
    turns: &tokio::sync::Semaphore,
    f: impl FnOnce() -> T + Send + 'static,
) -> Result<T, ApiError> {
    let _turn = tokio::time::timeout(PATIENCE, turns.acquire())
        .await
        .map_err(|_| busy())?
        .map_err(internal)?;
    tokio::task::spawn_blocking(f).await.map_err(internal)
}

pub(crate) fn busy() -> ApiError {
    ApiError(
        StatusCode::SERVICE_UNAVAILABLE,
        "The server is busy: try again in a moment".into(),
    )
}

/// Failures of one kind that cost nothing.
const FREE_TRIES: i64 = 5;

/// Refuses while `key` waits after too many failures.
pub(crate) fn check_attempts(c: &Connection, key: &str) -> Result<(), ApiError> {
    let until: Option<i64> = c
        .query_row(
            "SELECT until FROM attempts WHERE key = ?1",
            params![key.to_lowercase()],
            |r| r.get(0),
        )
        .optional()
        .map_err(internal)?;
    match until.map(|u| u - now()).filter(|w| *w > 0) {
        None => Ok(()),
        Some(wait) => Err(too_many(wait)),
    }
}

fn too_many(wait: i64) -> ApiError {
    ApiError(
        StatusCode::TOO_MANY_REQUESTS,
        format!("Too many attempts: try again in {wait} seconds"),
    )
}

pub(crate) const HOUR: i64 = 3600;
pub(crate) const DAY: i64 = 24 * HOUR;

/// Counts one more use of `key`, of which there are `most` in `seconds` from the first on.
pub(crate) fn limit(c: &Connection, key: &str, most: i64, seconds: i64) -> Result<(), ApiError> {
    let (key, t) = (key.to_lowercase(), now());
    let (count, until): (i64, i64) = c
        .query_row(
            "INSERT INTO attempts (key, count, until, last) VALUES (?1, 1, ?2 + ?3, ?2)
             ON CONFLICT (key) DO UPDATE SET last = ?2,
                 count = CASE WHEN until <= ?2 THEN 1 ELSE count + 1 END,
                 until = CASE WHEN until <= ?2 THEN ?2 + ?3 ELSE until END
             RETURNING count, until",
            params![key, t, seconds],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(internal)?;
    if count > most {
        Err(too_many(until - t))
    } else {
        Ok(())
    }
}

/// [`limit`] for everything the client of `headers` does of kind `what` without a sign-in.
/// Nothing is counted when the client is not known.
pub(crate) fn limit_client(
    c: &Connection,
    headers: &HeaderMap,
    what: &str,
    most: i64,
) -> Result<(), ApiError> {
    match client(headers) {
        "" => Ok(()),
        client => limit(c, &format!("{what}@{client}"), most, HOUR),
    }
}

/// Takes one use counted by [`limit_client`] back: it was a good one.
pub(crate) fn good_client(c: &Connection, headers: &HeaderMap, what: &str) -> Result<(), ApiError> {
    c.execute(
        "UPDATE attempts SET count = count - 1 WHERE key = ?1 AND count > 0",
        params![format!("{what}@{}", client(headers)).to_lowercase()],
    )
    .map(drop)
    .map_err(internal)
}

/// Counts an attempt at `key` before its outcome is known, so that attempts side by side
/// count too: after five, each further one has to wait, from 30 seconds up to a quarter of
/// an hour. A success clears it with [`clear_attempts`], a quiet day does too.
pub(crate) fn count_attempt(c: &Connection, key: &str) -> Result<(), ApiError> {
    check_attempts(c, key)?;
    let (key, t) = (key.to_lowercase(), now());
    c.execute(
        "INSERT INTO attempts (key, count, until, last) VALUES (?1, 1, 0, ?2)
         ON CONFLICT (key) DO UPDATE SET last = ?2,
             count = CASE WHEN last < ?2 - 86400 THEN 1 ELSE count + 1 END",
        params![key, t],
    )
    .map_err(internal)?;
    let count: i64 = c
        .query_row(
            "SELECT count FROM attempts WHERE key = ?1",
            params![key],
            |r| r.get(0),
        )
        .map_err(internal)?;
    if count >= FREE_TRIES {
        let wait = (30i64 << (count - FREE_TRIES).min(5)).min(900);
        c.execute(
            "UPDATE attempts SET until = ?2 WHERE key = ?1",
            params![key, t + wait],
        )
        .map_err(internal)?;
    }
    Ok(())
}

pub(crate) fn clear_attempts(c: &Connection, key: &str) -> Result<(), ApiError> {
    c.execute(
        "DELETE FROM attempts WHERE key = ?1",
        params![key.to_lowercase()],
    )
    .map_err(internal)?;
    Ok(())
}

/// Removes what ended: sign-ins, codes, tickets, flows, and organizations deleted longer than
/// they can be restored; reminds of tokens that end soon.
pub(crate) fn tidy(s: &crate::Shared) -> Result<(), ApiError> {
    let c = s.db();
    let t = now();
    for table in [
        "sessions",
        "confirmations",
        "tickets",
        "external_flows",
        "devices",
    ] {
        c.execute(
            &format!("DELETE FROM {table} WHERE expires < ?1"),
            params![t],
        )
        .map_err(internal)?;
    }
    c.execute("DELETE FROM attempts WHERE last < ?1", params![t - 86_400])
        .map_err(internal)?;
    c.execute(
        "DELETE FROM notices WHERE created < ?1",
        params![t - 90 * 86_400],
    )
    .map_err(internal)?;
    tokens::remind(&c, t)?;
    crate::documentation::sending::tidy(&c, &s.dir, t)?;
    organizations::purge(&c, &s.dir, t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_service_asks_for_a_role() {
        // What every member may ask, whatever their roles.
        const OPEN: [&str; 4] = ["accounts", "mails", "me", "teams"];
        let routes = include_str!("lib.rs");
        for path in routes.split("&format!(\"{API}/").skip(1) {
            let first = path.split(['/', '"']).next().unwrap();
            assert!(
                product_of(&format!("{API}/{first}")).is_some() || OPEN.contains(&first),
                "{first}: name its product in product_of"
            );
        }
        assert_eq!(
            product_of(&format!("{API}/config-models")),
            Some(Product::DataManagement)
        );
    }

    #[test]
    fn every_table_of_files_is_counted_and_cleaned() {
        let tmp = tempfile::tempdir().unwrap();
        crate::init(tmp.path(), "Acme", "a@example.com", "Ada").unwrap();
        let c = crate::open(tmp.path()).unwrap();
        let mut q = c
            .prepare(
                "SELECT m.name FROM sqlite_master m JOIN pragma_table_info(m.name) i
                 WHERE m.type = 'table' AND i.name = 'sha256'",
            )
            .unwrap();
        let tables: Vec<String> = q
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert!(tables.iter().any(|t| t == "config_models"));
        let named = |source: &str, table: &str| {
            source
                .split(|ch: char| !ch.is_alphanumeric() && ch != '_')
                .collect::<Vec<_>>()
                .windows(2)
                .filter(|w| w == &["FROM", table])
                .count()
        };
        for t in tables {
            // `collect` and `KEPT`; the purge of an organization.
            assert!(named(include_str!("storage.rs"), &t) >= 2, "{t}");
            assert!(
                named(include_str!("accounts/organizations.rs"), &t) >= 1,
                "{t}"
            );
        }
    }
}
