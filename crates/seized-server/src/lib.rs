//! The self-hostable online services (T9.8, ADR-0146): an HTTP JSON API under `/api/v1/` with
//! its state in `server.db` (SQLite) in a data directory. Every request carries a personal
//! access token or a program's sign-in (`Authorization: Bearer …`), or a browser's sign-in (a
//! cookie); that names the member, and the member their organization and their role in the
//! product asked for ([`accounts`]). Permissions follow `seized_core::cloud_access`.

mod accounts;
mod assistant;
mod callbacks;
mod catalog;
mod documentation;
mod downloads;
mod generator;
mod jobs;
mod library;
mod mailer;
mod markups;
mod models;
mod orders;
mod pages;
mod parts;
mod production;
mod program;
mod revisions;
mod schemes;
pub mod seats;
pub mod service;
mod shown;
mod storage;
mod tls;
mod usage;
mod viewer;

pub use accounts::openid::{
    Registration, Request as WebRequest, Web, register_provider, remove_provider,
};
pub use accounts::organizations::{CompanyCommand, company_command};
pub use accounts::two_factor::totp;
pub use callbacks::{Callback, Origin};
pub use catalog::load::{
    CatalogExtra, catalog_messages, load_catalog, load_selectors, set_catalog_contact,
    set_request_status,
};
pub use downloads::load_downloads;
pub use jobs::Results;
pub use markups::{relay_mails, take_mails};
pub use program::{Run, beside, process};
pub use storage::older_name;
pub use tls::Https;
pub use usage::reports as usage_reports;
pub use viewer::set_tier;

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use axum::Router;
use axum::extract::{DefaultBodyLimit, Path as UrlPath, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use rusqlite::{Connection, OptionalExtension, params};
use seized_core::cloud::{
    API, Account, ErrorBody, Folder, LINK, MAX_UPLOAD, Me, NewAccount, NewFolder, NewTeam,
    NewToken, Team, Token, TokenInfo,
};
use seized_core::cloud_access::{Op, Role, role_allows};
use seized_core::cloud_accounts::{Product, roles_from};
use sha2::{Digest, Sha256};

/// The database file in a data directory.
pub const DATABASE: &str = "server.db";

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS organizations (id TEXT PRIMARY KEY, name TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS accounts (
    id TEXT PRIMARY KEY, organization TEXT NOT NULL REFERENCES organizations(id),
    email TEXT NOT NULL, name TEXT NOT NULL,
    UNIQUE (organization, email));
CREATE TABLE IF NOT EXISTS tokens (
    hash TEXT PRIMARY KEY, account TEXT NOT NULL REFERENCES accounts(id), expires INTEGER);
CREATE TABLE IF NOT EXISTS teams (
    id TEXT PRIMARY KEY, organization TEXT NOT NULL REFERENCES organizations(id), name TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS team_members (
    team TEXT NOT NULL REFERENCES teams(id), account TEXT NOT NULL REFERENCES accounts(id),
    PRIMARY KEY (team, account));
CREATE TABLE IF NOT EXISTS folders (
    id TEXT PRIMARY KEY, organization TEXT NOT NULL REFERENCES organizations(id),
    parent TEXT REFERENCES folders(id), name TEXT NOT NULL, owner TEXT NOT NULL REFERENCES accounts(id));
";

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// A new secret: 256 random bits from the operating system's generator (two v4 UUIDs carry
/// 122 random bits each; a third tops it up), as hex.
pub(crate) fn secret() -> String {
    (0..3)
        .map(|_| uuid::Uuid::new_v4().simple().to_string())
        .collect::<String>()
}

pub(crate) fn hash(secret: &str) -> String {
    Sha256::digest(secret.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub(crate) fn open(dir: &Path) -> Result<Connection, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let file = dir.join(DATABASE);
    // It holds the secrets of sign-in providers and what people keep to themselves, so nobody
    // else on the computer reads it.
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(&file)
            // One made by an older version, or restored from a backup, was open to others.
            .and_then(|f| f.set_permissions(std::fs::Permissions::from_mode(0o600)))
            .map_err(|e| format!("{}: {e}", file.display()))?;
    }
    let mut c = Connection::open(&file).map_err(|e| e.to_string())?;
    // The mail relay and the operator's commands use the file beside the server. A transaction
    // that reads first and then finds another one writing is refused at once, without waiting,
    // because both would wait for each other. One that asks to write at its start waits its turn.
    c.set_transaction_behavior(rusqlite::TransactionBehavior::Immediate);
    c.execute_batch("PRAGMA foreign_keys = ON;")
        .map_err(|e| e.to_string())?;
    c.execute_batch(SCHEMA).map_err(|e| e.to_string())?;
    c.execute_batch(storage::SCHEMA)
        .map_err(|e| e.to_string())?;
    for kind in [&parts::FILES, &models::FILES] {
        c.execute_batch(&revisions::schema(kind))
            .map_err(|e| e.to_string())?;
    }
    c.execute_batch(schemes::SCHEMA)
        .map_err(|e| e.to_string())?;
    c.execute_batch(library::SCHEMA)
        .map_err(|e| e.to_string())?;
    library::upgrade(&c)?;
    c.execute_batch(catalog::SCHEMA)
        .map_err(|e| e.to_string())?;
    catalog::load::upgrade(&c)?;
    c.execute_batch(viewer::SCHEMA).map_err(|e| e.to_string())?;
    c.execute_batch(documentation::SCHEMA)
        .map_err(|e| e.to_string())?;
    c.execute_batch(generator::SCHEMA)
        .map_err(|e| e.to_string())?;
    c.execute_batch(markups::SCHEMA)
        .map_err(|e| e.to_string())?;
    markups::upgrade(&c)?;
    c.execute_batch(jobs::SCHEMA).map_err(|e| e.to_string())?;
    jobs::upgrade(&c)?;
    c.execute_batch(orders::SCHEMA).map_err(|e| e.to_string())?;
    c.execute_batch(production::SCHEMA)
        .map_err(|e| e.to_string())?;
    c.execute_batch(usage::SCHEMA).map_err(|e| e.to_string())?;
    c.execute_batch(assistant::SCHEMA)
        .map_err(|e| e.to_string())?;
    c.execute_batch(accounts::SCHEMA)
        .map_err(|e| e.to_string())?;
    accounts::upgrade(&c)?;
    Ok(c)
}

/// Adds the `columns` (name and definition) that `table` of an older data directory lacks.
pub(crate) fn add_columns(
    c: &Connection,
    table: &str,
    columns: &[(&str, &str)],
) -> Result<(), String> {
    let have: Vec<String> = c
        .prepare(&format!("SELECT name FROM pragma_table_info('{table}')"))
        .map_err(|e| e.to_string())?
        .query_map([], |r| r.get(0))
        .map_err(|e| e.to_string())?
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    for (col, def) in columns {
        if !have.iter().any(|h| h == col) {
            c.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {col} {def}"))
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn new_token(
    c: &Connection,
    account: &str,
    expires: Option<i64>,
    scope: Option<Product>,
) -> Result<Token, String> {
    let s = secret();
    c.execute(
        "INSERT INTO tokens (hash, account, expires, product, id, created)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            hash(&s),
            account,
            expires,
            scope.map(Product::key),
            uuid::Uuid::new_v4().to_string(),
            now()
        ],
    )
    .map_err(|e| e.to_string())?;
    Ok(Token { secret: s, expires })
}

/// Sets up data directory `dir` with organization `org` and its first administrator
/// (`seized-server init`); returns the administrator's token, shown this once.
pub fn init(dir: &Path, org: &str, email: &str, name: &str) -> Result<Token, String> {
    let c = open(dir)?;
    let org_id = uuid::Uuid::new_v4().to_string();
    c.execute(
        "INSERT INTO organizations (id, name) VALUES (?1, ?2)",
        params![org_id, org],
    )
    .map_err(|e| e.to_string())?;
    let account = accounts::members::add(&c, &org_id, email, name, "joined").map_err(|e| e.1)?;
    accounts::give_roles(&c, &account, &roles_from(Role::Admin), "").map_err(|e| e.1)?;
    c.execute(
        "UPDATE organizations SET main_admin = ?2 WHERE id = ?1",
        params![org_id, account],
    )
    .map_err(|e| e.to_string())?;
    new_token(&c, &account, None, None)
}

/// The server's state: its data directory and database.
pub struct Shared {
    pub dir: PathBuf,
    db: Mutex<Connection>,
    /// The largest upload taken, in bytes (CLD-030).
    max_upload: u64,
    /// The days finished jobs are kept (ECC-040).
    cleanup_days: u32,
    /// The URL groups answered (ECC-046).
    exposed: Exposed,
    /// Delivers a finished job's status to its callback (ECS-046).
    callback: Callback,
    /// Where callbacks may go (ADR-0294).
    callbacks: Vec<Origin>,
    /// The mails finished jobs send (ECS-038).
    mail: JobMails,
    /// The folders job results lie below (ADR-0311).
    results: Vec<Results>,
    /// The address people reach the server at, without a slash at its end.
    pub(crate) url: String,
    /// Anyone may register (CLD-002).
    pub(crate) open: bool,
    /// The operator's address (CLD-007).
    pub(crate) contact: String,
    /// How sign-in providers are reached (ADR-0302), and what they said of themselves.
    pub(crate) web: Web,
    pub(crate) known: accounts::openid::Known,
    /// The turns of the slow steps.
    pub(crate) turns: accounts::Turns,
    /// The reverse proxies believed about their clients, beside those on this computer.
    pub(crate) proxies: Vec<std::net::IpAddr>,
    /// What a free organization may store, in bytes.
    pub(crate) free_storage: u64,
    /// The AI services the assistant may use (ADR-0323).
    pub(crate) assistants: Vec<String>,
    /// The command line program that draws projects (ADR-0304).
    pub(crate) program: program::Program,
}

impl Shared {
    /// The database. A panic in an earlier request does not keep it from the later ones: a
    /// transaction that request had open was rolled back when it unwound.
    pub(crate) fn db(&self) -> MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// How a server is set up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// The largest upload taken, in bytes: [`MAX_UPLOAD`] unless a deployment or a test asks
    /// for less.
    pub max_upload: u64,
    /// The days finished jobs and their results are kept (ECC-040, ECA-063): 1 to 99.
    pub cleanup_days: u32,
    /// The job server URL groups this server answers (ECC-046); the others are denied. All
    /// by default: a reverse proxy usually does the restricting.
    pub exposed: Exposed,
    /// The mails a finished job sends (ECS-038, ECA-031).
    pub mail: JobMails,
    /// The folders job results lie below (ADR-0311): only from there does the server offer
    /// downloads and remove the results of old jobs. None by default, so that a worker's
    /// report alone never makes it serve or delete a folder.
    pub results: Vec<Results>,
    /// Where the callbacks of finished jobs may go (ADR-0294); a request naming another place
    /// is refused. Nowhere by default: the server reaches what its callers do not.
    pub callbacks: Vec<Origin>,
    /// Where it answers over HTTPS too (ECA-013); nowhere by default.
    pub https: Option<Https>,
    /// The address people reach the server at (`https://…`): links in mails and the way back
    /// from sign-in providers use it, and browsers keep a sign-in over https only when it is
    /// one (ADR-0301).
    pub url: String,
    /// Anyone may register and make organizations; otherwise invited people and holders of a
    /// company organization's numbers only (CLD-002).
    pub open: bool,
    /// The operator's address, which the pages offer to write to (CLD-007).
    pub contact: String,
    /// The operator's relay and the sender it mails from: the server hands it the waiting
    /// mails every few seconds. Without one, `seized-server mails` does (ADR-0152).
    pub relay: Option<Relay>,
    /// Reverse proxies on other computers: what they say about whom they speak for is
    /// believed, which the limits against guessing need. One on this computer always is.
    pub proxies: Vec<std::net::IpAddr>,
    /// What one free organization may store, in bytes: anyone can make one on an open server.
    pub free_storage: u64,
    /// The AI services organizations may use for the assistant with keys of their own, as
    /// [`assistant_service`] checks them. Without any there is no assistant.
    pub assistants: Vec<String>,
    /// The command line program that draws and generates projects (ADR-0304). None by default:
    /// projects are then published by the desktop only.
    pub program: Option<PathBuf>,
}

pub use assistant::service as assistant_service;

impl Https {
    /// HTTPS as the command line sets it: on `addr` with key store `store`, whose password is
    /// the first line of `password_file`, else in the environment ([`KEY_STORE_PASSWORD`]); none
    /// without an address.
    pub fn from_options(
        addr: Option<&str>,
        store: Option<&Path>,
        password_file: Option<&Path>,
    ) -> Result<Option<Https>, String> {
        let Some(addr) = addr else {
            return match store {
                Some(_) => Err("--key-store needs --https-addr, where to answer".into()),
                None => Ok(None),
            };
        };
        let password = match password_file {
            Some(f) => std::fs::read_to_string(f)
                .map(|t| t.lines().next().unwrap_or_default().to_string())
                .map_err(|e| format!("{}: {e}", f.display()))?,
            None => std::env::var(KEY_STORE_PASSWORD).map_err(|_| {
                format!(
                    "Give the key store's password in the environment variable \
                     {KEY_STORE_PASSWORD} or with --key-store-password-file"
                )
            })?,
        };
        Ok(Some(Https {
            addr: addr.to_string(),
            key_store: store
                .ok_or("--https-addr needs a key store with the server's certificate")?
                .to_path_buf(),
            password,
        }))
    }
}

/// The environment variable with the key store's password: it does not show in the list of
/// processes, as an option would.
pub const KEY_STORE_PASSWORD: &str = "SEIZED_KEY_STORE_PASSWORD";

/// [`Options::free_storage`] without another choice.
pub const FREE_STORAGE: u64 = 1 << 30;

/// The command that sends mails, with its arguments, and their sender.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relay {
    pub command: Vec<String>,
    pub from: String,
}

/// The address `serve` listens on without `--addr`, and where it is then reached.
pub const DEFAULT_ADDR: &str = "127.0.0.1:8650";

/// The mails a finished job sends to its definition's recipients (ECS-038, ECA-031): on
/// success and on failure, each with a subject and an HTML body template (`{{name}}`,
/// `{{state}}`, `{{folder}}`, `{{log}}`), from one sender. They go into the outbox the
/// operator relays (ADR-0152).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobMails {
    pub on_success: bool,
    pub on_failure: bool,
    pub from: String,
    pub success_subject: String,
    pub success_body: String,
    pub failure_subject: String,
    pub failure_body: String,
}

impl Default for JobMails {
    fn default() -> JobMails {
        let body = "<p>Job {{name}}: {{state}}</p><p>Results: {{folder}}</p><pre>{{log}}</pre>";
        JobMails {
            on_success: false,
            on_failure: false,
            from: "jobs@localhost".into(),
            success_subject: "Job {{name}} succeeded".into(),
            success_body: body.into(),
            failure_subject: "Job {{name}} failed".into(),
            failure_body: body.into(),
        }
    }
}

impl JobMails {
    /// The mails as the command line sets them: whether each kind is sent, the sender, and a
    /// folder of templates (`success.subject`, `success.html`, `failure.subject`,
    /// `failure.html`; each optional).
    pub fn from_options(
        on_success: bool,
        on_failure: bool,
        from: Option<&str>,
        templates: Option<&Path>,
    ) -> Result<JobMails, String> {
        let mut m = JobMails {
            on_success,
            on_failure,
            ..JobMails::default()
        };
        if let Some(f) = from.map(str::trim).filter(|f| !f.is_empty()) {
            m.from = f.to_string();
        }
        if let Some(dir) = templates {
            for (file, slot) in [
                ("success.subject", &mut m.success_subject),
                ("success.html", &mut m.success_body),
                ("failure.subject", &mut m.failure_subject),
                ("failure.html", &mut m.failure_body),
            ] {
                let p = dir.join(file);
                if p.is_file() {
                    *slot = std::fs::read_to_string(&p)
                        .map_err(|e| format!("{}: {e}", p.display()))?
                        .trim_end()
                        .to_string();
                }
            }
        }
        Ok(m)
    }
}

/// Which groups of job server URLs a server answers (ECC-046, `seized_core::config_job::UrlGroup`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Exposed {
    pub create: bool,
    pub status: bool,
    pub admin: bool,
}

impl Exposed {
    pub const ALL: Exposed = Exposed {
        create: true,
        status: true,
        admin: true,
    };

    /// The groups a comma-separated list names (`create,status`).
    pub fn parse(text: &str) -> Result<Exposed, String> {
        use seized_core::config_job::UrlGroup;
        let mut e = Exposed {
            create: false,
            status: false,
            admin: false,
        };
        for k in text.split(',').map(str::trim).filter(|k| !k.is_empty()) {
            match UrlGroup::of_key(k) {
                Some(UrlGroup::Create) => e.create = true,
                Some(UrlGroup::Status) => e.status = true,
                Some(UrlGroup::Admin) => e.admin = true,
                None => return Err(format!("{k} is no URL group (create, status, admin)")),
            }
        }
        Ok(e)
    }

    fn allows(self, path: &str) -> bool {
        use seized_core::config_job::UrlGroup;
        match UrlGroup::of_path(path) {
            UrlGroup::Create => self.create,
            UrlGroup::Status => self.status,
            UrlGroup::Admin => self.admin,
        }
    }
}

impl Default for Options {
    fn default() -> Options {
        Options {
            max_upload: MAX_UPLOAD,
            cleanup_days: seized_core::config_job::cleanup_days(None),
            exposed: Exposed::ALL,
            mail: JobMails::default(),
            results: Vec::new(),
            callbacks: Vec::new(),
            https: None,
            url: format!("http://{DEFAULT_ADDR}"),
            open: false,
            contact: String::new(),
            relay: None,
            proxies: Vec::new(),
            free_storage: FREE_STORAGE,
            assistants: Vec::new(),
            program: None,
        }
    }
}

pub(crate) type AppState = Arc<Shared>;

/// An error answer.
pub(crate) struct ApiError(pub(crate) StatusCode, pub(crate) String);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, axum::Json(ErrorBody { error: self.1 })).into_response()
    }
}

pub(crate) fn internal(e: impl std::fmt::Display) -> ApiError {
    ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
}

pub(crate) fn forbidden(what: &str) -> ApiError {
    ApiError(StatusCode::FORBIDDEN, format!("Your role may not {what}"))
}

/// The caller a token or a sign-in names.
pub(crate) struct Caller {
    pub(crate) account: Account,
    /// Their role in the product the request is for (CLD-018); Guest where the request is for
    /// none.
    pub(crate) role: Role,
    /// They have a role in some product.
    pub(crate) any_role: bool,
    pub(crate) organization: String,
    /// They may manage the members (CLD-017).
    pub(crate) manages: bool,
    pub(crate) main_administrator: bool,
    /// By a sign-in, not a token.
    signed_in: bool,
    /// When the token ends, in seconds since 1970; none for one without end.
    expires: Option<i64>,
    /// The only product the token is for (CLD-012).
    scope: Option<Product>,
}

impl Caller {
    /// What `f` gives with the caller's role in `product`: for a request to one product that
    /// takes something from another. A token for one product alone opens no other.
    pub(crate) fn within<T>(
        &mut self,
        c: &Connection,
        product: Product,
        f: impl FnOnce(&Caller) -> Result<T, ApiError>,
    ) -> Result<T, ApiError> {
        if self.scope.is_some_and(|s| s != product) {
            return Err(accounts::other_product(product));
        }
        let there = accounts::role_in(c, &self.account.id, product)?
            .ok_or_else(|| accounts::no_role(product))?;
        let here = std::mem::replace(&mut self.role, there.access());
        let done = f(self);
        self.role = here;
        done
    }
}

/// A token for `account` asked for by `who`. It ends no later than the caller's own: else a
/// token given for a while, or stolen, turns into access without end.
fn issue_token(
    c: &Connection,
    who: &Caller,
    account: &str,
    expires: Option<i64>,
) -> Result<(StatusCode, axum::Json<Token>), ApiError> {
    if let Some(own) = who.expires
        && expires.is_none_or(|e| e > own)
    {
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            format!("A token cannot outlive the one it is created with, which ends at {own}"),
        ));
    }
    // Nor does it open more than the one it is created with.
    new_token(c, account, expires, who.scope)
        .map(|t| (StatusCode::CREATED, axum::Json(t)))
        .map_err(internal)
}

/// Runs `f` with the database and the caller, off the async workers.
pub(crate) async fn with<T: Send + 'static>(
    s: AppState,
    headers: HeaderMap,
    f: impl FnOnce(&Connection, Caller) -> Result<T, ApiError> + Send + 'static,
) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(move || {
        let c = s.db();
        let who = accounts::caller(&c, &headers)?;
        f(&c, who)
    })
    .await
    .map_err(internal)?
}

async fn me(State(s): State<AppState>, h: HeaderMap) -> Result<axum::Json<Me>, ApiError> {
    with(s, h, |c, who| {
        let name: String = c
            .query_row(
                "SELECT name FROM organizations WHERE id = ?1",
                params![who.organization],
                |r| r.get(0),
            )
            .map_err(internal)?;
        Ok(axum::Json(Me {
            account: who.account,
            organization: who.organization,
            organization_name: name,
            manages: who.manages,
        }))
    })
    .await
}

/// Who the others are is for those who work with them.
fn must_have_role(who: &Caller) -> Result<(), ApiError> {
    if who.any_role {
        Ok(())
    } else {
        Err(forbidden("see the members"))
    }
}

pub(crate) fn accounts_of(c: &Connection, org: &str) -> Result<Vec<Account>, ApiError> {
    let mut q = c
        .prepare(
            "SELECT a.id, a.email, a.name, r.role FROM accounts a LEFT JOIN account_roles r
                 ON r.account = a.id AND r.product = ?2
             WHERE a.organization = ?1 AND a.state = 'joined' ORDER BY a.name",
        )
        .map_err(internal)?;
    let rows = q
        .query_map(params![org, Product::DataManagement.key()], |r| {
            Ok(Account {
                id: r.get(0)?,
                email: r.get(1)?,
                name: r.get(2)?,
                role: r
                    .get::<_, Option<String>>(3)?
                    .and_then(|r| Role::from_label(&r)),
            })
        })
        .map_err(internal)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(internal)
}

async fn list_accounts(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Vec<Account>>, ApiError> {
    with(s, h, |c, who| {
        must_have_role(&who)?;
        accounts_of(c, &who.organization).map(axum::Json)
    })
    .await
}

/// `POST /accounts`: a member who is in at once, reached with tokens the caller makes for
/// them: a machine, or a person without mail. Whoever registers with the address later takes
/// the member over.
async fn add_account(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<NewAccount>,
) -> Result<(StatusCode, axum::Json<Account>), ApiError> {
    accounts::change(&s, move |c| {
        let who = accounts::caller(c, &h)?;
        if !who.manages {
            return Err(forbidden("add members"));
        }
        // Whoever registers with the address takes the member over unasked, so only
        // organizations the operator knows may put people into themselves.
        accounts::organizations::must_company(c, &who.organization, "members without invitation")?;
        let email = n.email.trim();
        if !seized_core::cloud_accounts::valid_email(email) {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "An e-mail address is needed".into(),
            ));
        }
        let id = accounts::members::add(c, &who.organization, email, &n.name, "joined")?;
        accounts::give_roles(c, &id, &roles_from(n.role), "")?;
        Ok((
            StatusCode::CREATED,
            axum::Json(Account {
                id,
                email: email.to_string(),
                name: n.name,
                role: Some(n.role),
            }),
        ))
    })
    .await
}

/// Member `account` of the caller's organization, refused when it is a person who signs in:
/// they make their own tokens, with a proof and a name, and nobody else acts for them.
fn machine(c: &Connection, who: &Caller, account: &str) -> Result<String, ApiError> {
    if !who.manages {
        return Err(forbidden("manage the tokens of other members"));
    }
    let member: Option<(String, bool)> = c
        .query_row(
            "SELECT id, identity IS NOT NULL FROM accounts
             WHERE id = ?1 AND organization = ?2 AND state = 'joined'",
            params![account, who.organization],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(internal)?;
    match member {
        None => Err(storage::not_found("No such member")),
        Some((_, true)) => Err(forbidden(
            "manage the tokens of a member who signs in: they make their own",
        )),
        Some((id, false)) => Ok(id),
    }
}

/// `GET /accounts/{id}/tokens`: the tokens of a member without a sign-in.
async fn tokens_of(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(account): UrlPath<String>,
) -> Result<axum::Json<Vec<TokenInfo>>, ApiError> {
    with(s, h, move |c, who| {
        let member = machine(c, &who, &account)?;
        c.prepare("SELECT id, created, expires FROM tokens WHERE account = ?1 ORDER BY created, id")
            .and_then(|mut q| {
                q.query_map(params![member], |r| {
                    Ok(TokenInfo {
                        id: r.get(0)?,
                        created: r.get(1)?,
                        expires: r.get(2)?,
                    })
                })?
                .collect::<Result<_, _>>()
            })
            .map(axum::Json)
            .map_err(internal)
    })
    .await
}

/// `DELETE /accounts/{id}/tokens/{token}`: refused from the next request on.
async fn delete_token_of(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((account, token)): UrlPath<(String, String)>,
) -> Result<StatusCode, ApiError> {
    with(s, h, move |c, who| {
        let member = machine(c, &who, &account)?;
        let n = c
            .execute(
                "DELETE FROM tokens WHERE id = ?1 AND account = ?2",
                params![token, member],
            )
            .map_err(internal)?;
        if n == 0 {
            return Err(storage::not_found("No such token"));
        }
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `POST /accounts/{id}/tokens`: a token for a member without a sign-in. Asked by somebody
/// signed in, it needs a proof as every token does (CLD-012).
async fn token_for(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(account): UrlPath<String>,
    axum::Json(n): axum::Json<NewToken>,
) -> Result<(StatusCode, axum::Json<Token>), ApiError> {
    with(s, h.clone(), move |c, who| {
        let member = machine(c, &who, &account)?;
        if who.signed_in {
            accounts::proved_session(c, &h)?;
        }
        issue_token(c, &who, &member, n.expires)
    })
    .await
}

pub(crate) fn teams_of(c: &Connection, org: &str) -> Result<Vec<Team>, ApiError> {
    let mut q = c
        .prepare("SELECT id, name FROM teams WHERE organization = ?1 ORDER BY name")
        .map_err(internal)?;
    let teams: Vec<(String, String)> = q
        .query_map(params![org], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(internal)?
        .collect::<Result<_, _>>()
        .map_err(internal)?;
    let mut m = c
        .prepare("SELECT account FROM team_members WHERE team = ?1 ORDER BY account")
        .map_err(internal)?;
    teams
        .into_iter()
        .map(|(id, name)| {
            let members = m
                .query_map(params![id], |r| r.get(0))
                .map_err(internal)?
                .collect::<Result<Vec<String>, _>>()
                .map_err(internal)?;
            Ok(Team { id, name, members })
        })
        .collect()
}

async fn list_teams(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Vec<Team>>, ApiError> {
    with(s, h, |c, who| {
        must_have_role(&who)?;
        teams_of(c, &who.organization).map(axum::Json)
    })
    .await
}

async fn add_team(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<NewTeam>,
) -> Result<(StatusCode, axum::Json<Team>), ApiError> {
    with(s, h, move |c, who| {
        if !who.manages {
            return Err(forbidden("create teams"));
        }
        accounts::organizations::must_company(c, &who.organization, "teams")?;
        let members: Vec<String> = accounts_of(c, &who.organization)?
            .into_iter()
            .map(|a| a.id)
            .collect();
        if let Some(m) = n.members.iter().find(|m| !members.contains(m)) {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                format!("{m} is no member"),
            ));
        }
        if let Some((_, m)) =
            (n.members.iter().enumerate()).find(|(k, m)| n.members[..*k].contains(m))
        {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                format!("{m} is listed twice"),
            ));
        }
        let tx = c.unchecked_transaction().map_err(internal)?;
        let id = uuid::Uuid::new_v4().to_string();
        tx.execute(
            "INSERT INTO teams (id, organization, name, short) VALUES (?1, ?2, ?3, ?4)",
            params![
                id,
                who.organization,
                n.name,
                seized_core::cloud_accounts::short_name(&n.name)
            ],
        )
        .map_err(internal)?;
        for m in &n.members {
            tx.execute(
                "INSERT INTO team_members (team, account) VALUES (?1, ?2)",
                params![id, m],
            )
            .map_err(internal)?;
        }
        tx.commit().map_err(internal)?;
        Ok((
            StatusCode::CREATED,
            axum::Json(Team {
                id,
                name: n.name,
                members: n.members,
            }),
        ))
    })
    .await
}

async fn list_folders(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Vec<Folder>>, ApiError> {
    with(s, h, |c, who| {
        // CLD-035: folders are visible to every member.
        let mut q = c
            .prepare(
                "SELECT id, parent, name, owner FROM folders WHERE organization = ?1 ORDER BY name",
            )
            .map_err(internal)?;
        let rows = q
            .query_map(params![who.organization], |r| {
                Ok(Folder {
                    id: r.get(0)?,
                    parent: r.get(1)?,
                    name: r.get(2)?,
                    owner: r.get(3)?,
                })
            })
            .map_err(internal)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map(axum::Json)
            .map_err(internal)
    })
    .await
}

async fn add_folder(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<NewFolder>,
) -> Result<(StatusCode, axum::Json<Folder>), ApiError> {
    with(s, h, move |c, who| {
        if !role_allows(who.role, Op::ManageFolders) {
            return Err(forbidden("create folders"));
        }
        let name = storage::check_name(&n.name)?;
        if let Some(parent) = &n.parent
            && !storage::folder_exists(c, &who.organization, parent)?
        {
            return Err(storage::not_found("No such folder"));
        }
        // CLD-035: names unique among siblings.
        let taken: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM folders WHERE organization = ?1 AND parent IS ?2 AND name = ?3",
                params![who.organization, n.parent, name],
                |r| r.get(0),
            )
            .map_err(internal)?;
        if taken > 0 {
            return Err(ApiError(
                StatusCode::CONFLICT,
                format!("A folder {} exists here", name),
            ));
        }
        let id = uuid::Uuid::new_v4().to_string();
        c.execute(
            "INSERT INTO folders (id, organization, parent, name, owner) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, who.organization, n.parent, name, who.account.id],
        )
        .map_err(internal)?;
        Ok((
            StatusCode::CREATED,
            axum::Json(Folder {
                id,
                parent: n.parent,
                name: name.to_string(),
                owner: who.account.id,
            }),
        ))
    })
    .await
}

/// The API router over data directory `dir`.
pub fn router(dir: &Path) -> Result<Router, String> {
    router_with(dir, Options::default())
}

/// The API router over data directory `dir` set up with `options`.
pub fn router_with(dir: &Path, options: Options) -> Result<Router, String> {
    shared(dir, options).map(routes)
}

fn shared(dir: &Path, options: Options) -> Result<AppState, String> {
    let program = options.program.clone().map(program::process);
    shared_with(
        dir,
        options,
        Outside {
            program,
            ..Outside::default()
        },
    )
}

/// What the server reaches outside itself; tests put their own in place.
struct Outside {
    callback: Callback,
    web: Web,
    program: Option<Run>,
}

impl Default for Outside {
    fn default() -> Outside {
        Outside {
            callback: callbacks::http_callback(),
            web: accounts::openid::network(),
            program: None,
        }
    }
}

fn shared_with(dir: &Path, options: Options, outside: Outside) -> Result<AppState, String> {
    Ok(Arc::new(Shared {
        dir: dir.to_path_buf(),
        db: Mutex::new(open(dir)?),
        max_upload: options.max_upload,
        cleanup_days: seized_core::config_job::cleanup_days(Some(
            &options.cleanup_days.to_string(),
        )),
        exposed: options.exposed,
        mail: options.mail,
        results: options.results,
        callbacks: options.callbacks,
        callback: outside.callback,
        url: options.url.trim_end_matches('/').to_string(),
        open: options.open,
        contact: options.contact,
        web: outside.web,
        known: Mutex::default(),
        turns: accounts::Turns::default(),
        proxies: options.proxies,
        free_storage: options.free_storage,
        assistants: options.assistants,
        program: program::Program::new(outside.program),
    }))
}

/// What a request with an order's data may hold: the lists and wire routes of a large cabinet
/// come to several megabytes of JSON, more than other requests are allowed.
fn order_size() -> axum::extract::DefaultBodyLimit {
    axum::extract::DefaultBodyLimit::max(64 << 20)
}

/// Removes the jobs of data directory `dir` that finished more than `days` days before `now`
/// (seconds since 1970), with their logs and their result folders below `results` (ECC-040);
/// how many.
pub fn cleanup_jobs(dir: &Path, results: &[Results], days: u32, now: i64) -> Result<usize, String> {
    jobs::cleanup(&open(dir)?, results, days, now)
}

fn routes(shared: AppState) -> Router {
    Router::new()
        // The job server (ADR-0199).
        .route(&format!("{API}/jobs"), get(jobs::list).post(jobs::submit))
        .route(
            &format!("{API}/jobs/{{id}}"),
            get(jobs::get_job)
                .post(jobs::prioritise)
                .delete(jobs::remove),
        )
        .route(
            &format!("{API}/jobs/request/{{definition}}"),
            post(jobs::api_request),
        )
        .route(
            &format!("{API}/jobs/{{id}}/downloads"),
            get(jobs::downloads),
        )
        .route(&format!("{API}/jobs/{{id}}/stop"), post(jobs::stop))
        .route(&format!("{API}/jobs/{{id}}/cancel"), post(jobs::cancel))
        .route(&format!("{API}/jobs/{{id}}/note"), put(jobs::set_note))
        .route(&format!("{API}/jobs/{{id}}/log"), get(jobs::job_log))
        .route(&format!("{API}/jobs/log"), get(jobs::server_log))
        .route(
            &format!("{API}/jobs/definitions"),
            get(jobs::definition_states),
        )
        .route(&format!("{API}/jobs/settings"), get(jobs::settings))
        .route(
            &format!("{API}/jobs/workers/{{id}}/stops"),
            get(jobs::stops),
        )
        .route(
            &format!("{API}/jobs/workers/{{id}}/progress/{{job}}"),
            post(jobs::progress),
        )
        // ECS-043: URL and HTML form requests, and the links a job's id opens.
        .route(
            "/jobs/request/{definition}",
            get(jobs::web_request).post(jobs::web_request),
        )
        .route("/jobs/status/{id}", get(jobs::status_page))
        .route("/jobs/{id}/downloads/{n}", get(jobs::download_file))
        .route(
            &format!("{API}/jobs/workers"),
            get(jobs::workers).post(jobs::register),
        )
        .route(&format!("{API}/jobs/workers/{{id}}/take"), post(jobs::take))
        .route(
            &format!("{API}/jobs/workers/{{id}}/finish/{{job}}"),
            post(jobs::finish),
        )
        // Production orders (ADR-0213).
        .route(
            &format!("{API}/orders"),
            get(orders::list).merge(post(orders::create).layer(order_size())),
        )
        .route(
            &format!("{API}/order-models/missing"),
            post(orders::missing_models),
        )
        .route(
            &format!("{API}/order-models/{{hash}}"),
            get(orders::get_model).put(orders::put_model),
        )
        .route(
            &format!("{API}/orders/series"),
            post(orders::series).layer(order_size()),
        )
        .route(&format!("{API}/orders/bulk"), post(orders::bulk))
        .route(&format!("{API}/orders/{{id}}"), get(orders::get_order))
        .route(&format!("{API}/orders/{{id}}/open"), post(orders::open))
        .route(&format!("{API}/orders/{{id}}/close"), post(orders::close))
        .route(
            &format!("{API}/orders/{{id}}/update"),
            post(orders::update).layer(order_size()),
        )
        .route(&format!("{API}/orders/{{id}}/work"), post(orders::work))
        .route(&format!("{API}/orders/{{id}}/report"), get(orders::report))
        .route(&format!("{API}/monitoring"), get(orders::monitoring))
        .route(
            &format!("{API}/orders/{{id}}/instructions"),
            post(orders::import_instructions),
        )
        .route(
            &format!("{API}/orders/{{id}}/instructions/delete"),
            post(orders::delete_instructions),
        )
        .route(&format!("{API}/orders/{{id}}/tags"), post(orders::tags))
        .route(
            &format!("{API}/orders/{{id}}/holders"),
            post(orders::holders),
        )
        .route(
            &format!("{API}/orders/{{id}}/comments/mail"),
            post(orders::mail_comments),
        )
        .route(
            &format!("{API}/orders/{{id}}/settings"),
            post(orders::settings),
        )
        .route(
            &format!("{API}/orders/{{id}}/steps"),
            post(orders::enter_step),
        )
        .route(
            &format!("{API}/orders/{{id}}/steps/leave"),
            post(orders::leave_step),
        )
        // The production administration (ADR-0213).
        .route(
            &format!("{API}/production/unlock"),
            post(production::unlock),
        )
        .route(
            &format!("{API}/production/settings/read"),
            post(production::read),
        )
        .route(
            &format!("{API}/production/settings"),
            put(production::write),
        )
        .route(
            &format!("{API}/production/cleanup"),
            post(production::cleanup),
        )
        .route(&format!("{API}/production/help"), get(production::help))
        .route(
            &format!("{API}/production/workflow"),
            get(production::workflow),
        )
        .route(
            &format!("{API}/production/sign_in"),
            post(production::sign_in),
        )
        .route(&format!("{API}/me"), get(me))
        .route(
            &format!("{API}/accounts"),
            get(list_accounts).post(add_account),
        )
        .route(
            &format!("{API}/accounts/{{id}}/tokens"),
            get(tokens_of).post(token_for),
        )
        .route(
            &format!("{API}/accounts/{{id}}/tokens/{{token}}"),
            delete(delete_token_of),
        )
        .route(&format!("{API}/teams"), get(list_teams).post(add_team))
        .route(
            &format!("{API}/folders"),
            get(list_folders).post(add_folder),
        )
        .route(
            &format!("{API}/folders/{{id}}"),
            delete(storage::delete_folder),
        )
        .route(
            &format!("{API}/folders/{{id}}/rename"),
            post(storage::rename_folder),
        )
        .route(
            &format!("{API}/folders/{{id}}/move"),
            post(storage::move_folder),
        )
        .route(
            &format!("{API}/folders/{{folder}}/{{kind}}/{{name}}"),
            put(storage::upload),
        )
        .route(&format!("{API}/items"), get(storage::list_items))
        .route(
            &format!("{API}/items/{{id}}"),
            delete(storage::delete_item),
        )
        .route(
            &format!("{API}/items/{{id}}/content"),
            get(storage::download),
        )
        .route(
            &format!("{API}/items/{{id}}/publish"),
            get(storage::publish_progress).post(storage::publish),
        )
        .route(&format!("{API}/items/{{id}}/view"), get(storage::view))
        .route(
            &format!("{API}/items/{{id}}/move"),
            post(storage::move_item),
        )
        .route(
            &format!("{API}/items/{{id}}/invite"),
            post(storage::sharing::invite),
        )
        .route(&format!("{API}/items/{{id}}/older"), post(storage::older))
        .route(
            &format!("{API}/items/{{id}}/shares"),
            get(storage::get_shares).put(storage::put_shares),
        )
        .route(&format!("{API}{LINK}"), get(storage::sharing::shown_link))
        .route(
            &format!("{API}{LINK}/view"),
            get(storage::sharing::view_link),
        )
        .route(
            &format!("{API}{LINK}/content"),
            get(storage::sharing::link_content),
        )
        .route(
            &format!("{API}/config-models"),
            get(models::list).post(models::create),
        )
        .route(
            &format!("{API}/config-models/{{id}}/content"),
            get(models::download).put(models::upload),
        )
        .route(
            &format!("{API}/parts-databases"),
            get(parts::list).post(parts::create),
        )
        .route(
            &format!("{API}/parts-databases/{{id}}/content"),
            get(parts::download).put(parts::upload),
        )
        .route(
            &format!("{API}/parts-databases/{{id}}/parts"),
            get(parts::list_parts)
                .post(parts::create_part)
                .put(parts::change_part)
                .delete(parts::delete_part),
        )
        .route(
            &format!("{API}/parts-databases/{{id}}/accessories"),
            put(parts::set_accessories),
        )
        .route(
            &format!("{API}/parts-databases/{{id}}/sheet"),
            get(parts::sheet).put(parts::change_sheet),
        )
        .route(
            &format!("{API}/parts-databases/{{id}}/placements"),
            get(parts::placements)
                .post(parts::create_placement)
                .put(parts::change_placement)
                .delete(parts::delete_placement),
        )
        .route(
            &format!("{API}/function-definitions"),
            get(parts::definitions),
        )
        .route(&format!("{API}/library/elements"), post(library::create))
        .route(
            &format!("{API}/library/elements/{{id}}"),
            put(library::edit).delete(library::delete),
        )
        .route(
            &format!("{API}/library/elements/{{id}}/release"),
            post(library::release),
        )
        .route(
            &format!("{API}/library/elements/{{id}}/discard"),
            post(library::discard),
        )
        .route(
            &format!("{API}/library/elements/{{id}}/duplicate"),
            post(library::duplicate),
        )
        .route(
            &format!("{API}/library/elements/{{id}}/document"),
            get(library::download_document),
        )
        .route(
            &format!("{API}/library/documents/{{*name}}"),
            put(library::upload_document),
        )
        .route(
            &format!("{API}/library/elements/{{id}}/sheet"),
            get(library::editing::sheet).put(library::editing::change_sheet),
        )
        .route(
            &format!("{API}/library/elements/{{id}}/history"),
            get(library::editing::history),
        )
        .route(
            &format!("{API}/library/elements/{{id}}/unreleased"),
            get(library::import::unreleased),
        )
        .route(
            &format!("{API}/library/properties"),
            get(library::editing::properties).post(library::editing::add_properties),
        )
        .route(
            &format!("{API}/library/fields"),
            get(library::editing::fields),
        )
        .route(
            &format!("{API}/library/packages"),
            post(library::import::import_package),
        )
        .route(
            &format!("{API}/library/portal"),
            get(library::import::portal),
        )
        .route(
            &format!("{API}/library/catalog/{{id}}"),
            get(library::import::offer).post(library::import::import_catalog),
        )
        .route(&format!("{API}/library/search"), post(library::search))
        .route(
            &format!("{API}/generator/libraries"),
            get(generator::list).put(generator::put),
        )
        .route(
            &format!("{API}/generator/libraries/{{id}}"),
            axum::routing::delete(generator::delete),
        )
        .route(
            &format!("{API}/generator/libraries/{{id}}/package"),
            get(generator::download),
        )
        .route(
            &format!("{API}/generator/libraries/{{id}}/configurators"),
            get(generator::configurators),
        )
        .route(
            &format!("{API}/generator/libraries/{{id}}/questions"),
            post(generator::questions),
        )
        .route(
            &format!("{API}/generator/libraries/{{id}}/export"),
            post(generator::export),
        )
        .route(
            &format!("{API}/generator/libraries/{{id}}/generate"),
            post(generator::generate),
        )
        .route(&format!("{API}/generator/run"), get(generator::last_run))
        .route(
            &format!("{API}/library/collections"),
            get(library::list_collections).post(library::create_collection),
        )
        .route(
            &format!("{API}/library/collections/{{id}}"),
            put(library::edit_collection).delete(library::delete_collection),
        )
        .route(
            &format!("{API}/library/collections/{{id}}/release"),
            post(library::release_collection),
        )
        .route(
            &format!("{API}/library/settings"),
            get(library::get_settings).put(library::put_settings),
        )
        .route(
            &format!("{API}/library/filters"),
            get(library::get_filters)
                .put(library::put_filter)
                .delete(library::delete_filter),
        )
        .route(&format!("{API}/viewer/projects"), get(viewer::list))
        .route(
            &format!("{API}/documentations"),
            get(documentation::list).post(documentation::create),
        )
        .route(&format!("{API}/documentations/import"), put(documentation::copies::import))
        .route(&format!("{API}/documentations/scan"), post(documentation::codes::scan))
        .route(&format!("{API}/documentations/read-code"), put(documentation::codes::read_code))
        .route(&format!("{API}/documentations/shares"), post(documentation::share))
        .route(&format!("{API}/documentations/locations"), post(documentation::add_location))
        .route(
            &format!("{API}/documentations/locations/{{id}}"),
            put(documentation::rename_location).delete(documentation::delete_location),
        )
        .route(
            &format!("{API}/documentations/templates"),
            get(documentation::templates).put(documentation::put_template),
        )
        .route(
            &format!("{API}/documentations/templates/{{id}}"),
            delete(documentation::delete_template),
        )
        .route(&format!("{API}/documentations/inbox"), get(documentation::sending::inbox))
        .route(
            &format!("{API}/documentations/inbox/{{id}}"),
            post(documentation::sending::import).delete(documentation::sending::reject),
        )
        .route(
            &format!("{API}/documentations/{{id}}"),
            get(documentation::details)
                .put(documentation::update)
                .delete(documentation::delete),
        )
        .route(&format!("{API}/documentations/{{id}}/information"), put(documentation::inform))
        .route(&format!("{API}/documentations/{{id}}/sticker"), put(documentation::sticker))
        .route(&format!("{API}/documentations/{{id}}/archive"), get(documentation::copies::export))
        .route(&format!("{API}/documentations/{{id}}/shares"), get(documentation::shares))
        .route(
            &format!("{API}/documentations/{{id}}/recipients"),
            get(documentation::sending::recipients).post(documentation::sending::send),
        )
        .route(
            &format!("{API}/documentations/{{id}}/recipients/{{sending}}"),
            delete(documentation::sending::recall),
        )
        .route(
            &format!("{API}/documentations/{{id}}/enclosures"),
            post(documentation::link_enclosure),
        )
        .route(
            &format!("{API}/documentations/{{id}}/enclosures/{{enclosure}}"),
            delete(documentation::unlink_enclosure),
        )
        .route(
            &format!("{API}/documentations/{{id}}/enclosures/{{enclosure}}/components"),
            post(documentation::list_component),
        )
        .route(
            &format!("{API}/documentations/{{id}}/enclosures/{{enclosure}}/components/{{part}}"),
            delete(documentation::unlist_component),
        )
        .route(
            &format!("{API}/documentations/{{id}}/folders"),
            post(documentation::files::create_folder),
        )
        .route(
            &format!("{API}/documentations/{{id}}/folders/{{folder}}"),
            put(documentation::files::change_folder)
                .delete(documentation::files::delete_folder),
        )
        .route(&format!("{API}/documentations/{{id}}/files"), put(documentation::files::upload))
        .route(
            &format!("{API}/documentations/{{id}}/projects"),
            post(documentation::projects::add_stored),
        )
        .route(
            &format!("{API}/documentations/{{id}}/files/{{file}}"),
            get(documentation::files::history)
                .put(documentation::files::move_file)
                .delete(documentation::files::delete_file),
        )
        .route(
            &format!("{API}/documentations/{{id}}/files/{{file}}/comments"),
            post(documentation::files::comment),
        )
        .route(
            &format!("{API}/documentations/{{id}}/files/{{file}}/open"),
            post(documentation::projects::open),
        )
        .route(
            &format!("{API}/documentations/{{id}}/files/{{file}}/versions"),
            put(documentation::files::upload_version),
        )
        .route(
            &format!("{API}/documentations/{{id}}/files/{{file}}/versions/{{number}}"),
            get(documentation::files::content).delete(documentation::files::delete_version),
        )
        .route(
            &format!("{API}/viewer/items/{{item}}/versions"),
            put(viewer::publish),
        )
        .route(
            &format!("{API}/viewer/projects/{{id}}"),
            delete(viewer::delete_project),
        )
        .route(
            &format!("{API}/viewer/projects/{{id}}/versions/{{number}}"),
            delete(viewer::delete_version),
        )
        .route(
            &format!("{API}/viewer/projects/{{id}}/versions/{{number}}/form"),
            get(viewer::form),
        )
        .route(
            &format!("{API}/viewer/projects/{{id}}/search"),
            get(viewer::search),
        )
        .route(
            &format!("{API}/viewer/projects/{{id}}/versions/{{number}}/markups"),
            get(markups::list),
        )
        .route(
            &format!("{API}/viewer/projects/{{id}}/versions/{{number}}/read"),
            post(markups::mark_all_read),
        )
        .route(
            &format!("{API}/viewer/projects/{{id}}/versions/{{number}}/delete-markups"),
            post(markups::delete_all),
        )
        .route(
            &format!("{API}/viewer/projects/{{id}}/versions/{{number}}/redlinings"),
            post(markups::create_redlining),
        )
        .route(
            &format!("{API}/viewer/projects/{{id}}/versions/{{number}}/redlinings/{{mid}}"),
            put(markups::edit_redlining).delete(markups::delete_redlining),
        )
        .route(
            &format!("{API}/viewer/projects/{{id}}/versions/{{number}}/redlinings/{{mid}}/status"),
            post(markups::set_status),
        )
        .route(
            &format!("{API}/viewer/projects/{{id}}/versions/{{number}}/redlinings/{{mid}}/read"),
            post(markups::mark_read),
        )
        .route(
            &format!(
                "{API}/viewer/projects/{{id}}/versions/{{number}}/redlinings/{{mid}}/attachments/{{file}}"
            ),
            get(markups::attachments::attached).put(markups::attachments::attach),
        )
        .route(
            &format!("{API}/viewer/projects/{{id}}/versions/{{number}}/greenlinings"),
            post(markups::create_greenlining),
        )
        .route(
            &format!("{API}/viewer/projects/{{id}}/versions/{{number}}/greenlinings/{{mid}}"),
            put(markups::edit_greenlining).delete(markups::delete_greenlining),
        )
        .route(
            &format!("{API}/viewer/projects/{{id}}/notifiers"),
            get(markups::get_notifiers).post(markups::add_notifier),
        )
        .route(
            &format!("{API}/viewer/projects/{{id}}/notifiers/remove"),
            post(markups::remove_notifier),
        )
        .route(
            &format!("{API}/viewer/projects/{{id}}/block"),
            post(markups::block),
        )
        .route(
            &format!("{API}/viewer/projects/{{id}}/unblock/{{account}}"),
            post(markups::unblock),
        )
        .route(
            &format!("{API}/viewer/templates"),
            get(markups::list_templates).post(markups::create_template),
        )
        .route(
            &format!("{API}/viewer/templates/{{id}}"),
            put(markups::edit_template).delete(markups::delete_template),
        )
        .route(
            &format!("{API}/viewer/settings"),
            get(markups::get_settings).put(markups::put_settings),
        )
        .route(&format!("{API}/mails"), get(markups::list_mails))
        .route(&format!("{API}/viewer/cube"), get(viewer::cube))
        .route(&format!("{API}/viewer/tier"), get(viewer::get_tier))
        .route(&format!("{API}/viewer/shortcuts"), get(viewer::shortcuts))
        .route(
            &format!("{API}/downloads/releases.json"),
            get(downloads::list),
        )
        .route(
            &format!("{API}/downloads/files/{{name}}"),
            get(downloads::file),
        )
        .route(&format!("{API}/catalog/access"), get(catalog::get_access))
        .route(
            &format!("{API}/accounts/{{id}}/portal"),
            put(catalog::put_access),
        )
        .route(&format!("{API}/catalog/search"), post(catalog::search))
        .route(
            &format!("{API}/catalog/filters"),
            get(catalog::more::filters),
        )
        .route(
            &format!("{API}/catalog/named"),
            get(catalog::more::by_number),
        )
        .route(
            &format!("{API}/catalog/parts/{{id}}/graphics"),
            get(catalog::more::graphics),
        )
        .route(&format!("{API}/catalog/dxf"), get(catalog::more::drawings))
        .route(
            &format!("{API}/catalog/commercial"),
            get(catalog::more::commercial),
        )
        .route(
            &format!("{API}/catalog/selectors"),
            get(catalog::more::selectors),
        )
        .route(
            &format!("{API}/catalog/selectors/{{id}}"),
            post(catalog::more::narrow),
        )
        .route(
            &format!("{API}/catalog/parts/{{id}}"),
            get(catalog::more::detail),
        )
        .route(
            &format!("{API}/catalog/parts/{{id}}/package"),
            get(catalog::package),
        )
        .route(
            &format!("{API}/catalog/parts/{{id}}/macro"),
            get(catalog::macro_file),
        )
        .route(
            &format!("{API}/catalog/parts/{{id}}/dxf"),
            get(catalog::dxf_file),
        )
        .route(
            &format!("{API}/catalog/parts/{{id}}/feedback"),
            post(catalog::feedback),
        )
        .route(
            &format!("{API}/catalog/download-list"),
            get(catalog::get_list).put(catalog::put_list),
        )
        .route(
            &format!("{API}/catalog/requests"),
            get(catalog::requests).post(catalog::request),
        )
        .route(&format!("{API}/schemes"), get(schemes::list))
        .route(&format!("{API}/schemes/{{id}}/files"), get(schemes::files))
        .route(
            &format!("{API}/schemes/{{id}}/files/{{*path}}"),
            get(schemes::download),
        )
        .route(
            &format!("{API}/schemes/by-name/{{name}}/files/{{*path}}"),
            put(schemes::upload),
        )
        .merge(pages::routes(false))
        .layer(axum::middleware::from_fn_with_state(
            shared.exposed,
            exposed_only,
        ))
        .merge(account_routes())
        .merge(pages::routes(true))
        .layer(axum::middleware::from_fn(served_versions_only))
        .layer(axum::middleware::from_fn_with_state(
            shared.clone(),
            accounts::mark_request,
        ))
        .with_state(shared)
}

/// People, their sign-in and their organizations (ADR-0301, ADR-0302).
fn account_routes() -> Router<AppState> {
    use accounts::{
        credentials, devices, directory, identity, members, notices, openid, organizations, teams,
        tokens,
    };
    let at = |path: &str| format!("{API}{path}");
    Router::new()
        .route(&at("/identity/entrance"), get(identity::entrance))
        .route(&at("/identity/register"), post(identity::register))
        .route(&at("/identity/confirm"), post(identity::confirm))
        .route(&at("/identity/create"), post(identity::create))
        .route(&at("/identity/reset"), post(credentials::reset_password))
        .route(&at("/identity/sign-in"), post(identity::sign_in))
        .route(&at("/identity/sign-in/code"), post(identity::sign_in_code))
        .route(&at("/identity/sign-out"), post(identity::sign_out))
        .route(&at("/identity/external"), post(openid::ask))
        .route(&at("/identity/external/callback"), get(openid::callback))
        .route(&at("/identity/external/{id}"), delete(credentials::unlink))
        .route(&at("/identity/devices"), post(devices::start))
        .route(&at("/identity/devices/poll"), post(devices::poll))
        .route(
            &at("/identity/devices/{code}"),
            get(devices::show).post(devices::approve),
        )
        .route(
            &at("/identity"),
            get(identity::get).delete(credentials::delete_identity),
        )
        .route(&at("/identity/organization"), post(identity::choose))
        .route(&at("/identity/prove"), post(identity::prove))
        .route(&at("/identity/profile"), put(identity::put_profile))
        .route(
            &at("/identity/picture"),
            get(identity::get_picture)
                .put(identity::put_picture)
                .layer(DefaultBodyLimit::max(1 << 20)),
        )
        .route(&at("/identity/settings"), put(identity::put_settings))
        .route(&at("/identity/email"), post(credentials::change_email))
        .route(
            &at("/identity/email/confirm"),
            post(credentials::confirm_email),
        )
        .route(&at("/identity/password"), put(credentials::change_password))
        .route(
            &at("/identity/native"),
            post(credentials::create_native).delete(credentials::delete_native),
        )
        .route(
            &at("/identity/two-factor"),
            post(credentials::start_two_factor),
        )
        .route(
            &at("/identity/two-factor/confirm"),
            post(credentials::confirm_two_factor),
        )
        .route(
            &at("/identity/two-factor/disable"),
            post(credentials::disable_two_factor),
        )
        .route(
            &at("/identity/tokens"),
            get(tokens::list).post(tokens::create),
        )
        .route(&at("/identity/tokens/{id}"), delete(tokens::delete))
        .route(&at("/identity/invitations/accept"), post(members::accept))
        .route(&at("/organizations"), post(organizations::create))
        .route(&at("/organizations/join"), post(organizations::join))
        .route(&at("/organizations/{id}"), delete(organizations::delete))
        .route(
            &at("/organizations/{id}/rename"),
            post(organizations::rename),
        )
        .route(&at("/organizations/{id}/leave"), post(organizations::leave))
        .route(
            &at("/organizations/{id}/restore"),
            post(organizations::restore),
        )
        .route(&at(seized_core::assistant::PATH), get(assistant::overview))
        .route(
            &at("/assistant/settings"),
            get(assistant::get_settings).put(assistant::put_settings),
        )
        .route(&at("/assistant/chats"), post(assistant::create))
        .route(
            &at("/assistant/chats/{id}"),
            get(assistant::get_chat)
                .put(assistant::rename)
                .delete(assistant::delete),
        )
        .route(
            &at("/assistant/chats/{id}/messages"),
            post(assistant::add_message),
        )
        .route(
            &at("/assistant/chats/{id}/results"),
            post(assistant::add_results),
        )
        .route(&at("/assistant/chats/{id}/stop"), post(assistant::stop))
        .route(&at("/organization/tiles"), get(organizations::dashboard))
        .route(&at("/organization/storage"), get(storage::usage))
        .route(
            &at("/organization/policy"),
            get(organizations::get_policy).put(organizations::put_policy),
        )
        .route(
            &at("/organization/teams"),
            get(teams::list).post(teams::create),
        )
        .route(
            &at("/organization/teams/{id}"),
            put(teams::edit).delete(teams::delete),
        )
        .route(
            &at("/organization/teams/{id}/members"),
            put(teams::put_members),
        )
        .route(
            &at("/organization/role-templates"),
            get(teams::list_templates).post(teams::create_template),
        )
        .route(
            &at("/organization/role-templates/{id}"),
            put(teams::edit_template).delete(teams::delete_template),
        )
        .route(
            &at("/organization/directory/users"),
            get(directory::users).post(directory::add_users),
        )
        .route(
            &at("/organization/directory/groups"),
            get(directory::groups).post(directory::invite_groups),
        )
        .route(
            &at("/organization/directory/refresh"),
            post(directory::refresh),
        )
        .route(
            &at("/organization/directory/consent"),
            get(directory::consent),
        )
        .route(&at("/members"), get(members::list))
        .route(&at("/members/invite"), post(members::invite))
        .route(&at("/members/roles"), post(members::assign))
        .route(&at("/members/{id}"), delete(members::delete))
        .route(&at("/members/{id}/invite"), post(members::invite_again))
        .route(&at("/members/{id}/teams"), put(members::put_teams))
        .route(&at("/members/{id}/hand-over"), post(members::hand_over))
        .route(&at("/notices"), get(notices::list))
        .route(&at("/notices/read"), post(notices::read))
        .route(&at(seized_core::usage::PATH), post(usage::take))
        .route(&at(seized_core::cloud::HEALTH), get(health))
        // Much of this is asked without a sign-in.
        .layer(DefaultBodyLimit::max(64 << 10))
}

/// `GET /health`: whether the server and its database answer, for the network tool (SYS-016)
/// and whatever watches the server.
async fn health(State(s): State<AppState>) -> Result<axum::Json<serde_json::Value>, ApiError> {
    accounts::db(&s, |c| {
        c.query_row("SELECT COUNT(*) FROM organizations", [], |_| Ok(()))
            .map_err(internal)
    })
    .await?;
    Ok(axum::Json(serde_json::json!({ "status": "ok" })))
}

/// Refuses parts data to a program of a release that is no longer served (SYS-012). A caller
/// that names no version (a browser, a script) is answered.
async fn served_versions_only(
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    static TABLE: std::sync::LazyLock<seized_core::compat::Table> =
        std::sync::LazyLock::new(seized_core::compat::Table::shipped);
    let version = req
        .headers()
        .get(seized_core::cloud::VERSION_HEADER)
        .and_then(|v| v.to_str().ok());
    let parts = req
        .uri()
        .path()
        .strip_prefix(API)
        .is_some_and(|p| p.starts_with("/parts-databases"));
    match version {
        Some(v) if parts && !TABLE.serves(v) => ApiError(
            StatusCode::FORBIDDEN,
            format!(
                "Parts data is served to versions {} and newer; this is {v}: install a newer version",
                TABLE.served().first().map_or("", String::as_str)
            ),
        )
        .into_response(),
        _ => next.run(req).await,
    }
}

/// Denies the job server URLs of the groups not exposed (ECC-046).
async fn exposed_only(
    State(exposed): State<Exposed>,
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    if exposed.allows(req.uri().path()) {
        next.run(req).await
    } else {
        ApiError(
            StatusCode::FORBIDDEN,
            "This URL is not open on this server".into(),
        )
        .into_response()
    }
}

/// An answer with its headers, as [`InProcess::browse`] gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// The server without sockets (ADR-0146): each request handed to the router in-process, with
/// everything a request over the network goes through (routing, the token, the handlers, JSON
/// and the error answers). Tests and embedding use it.
pub struct InProcess {
    router: Router,
    rt: tokio::runtime::Runtime,
}

impl InProcess {
    /// The server over data directory `dir`.
    pub fn new(dir: &Path) -> Result<InProcess, String> {
        InProcess::with(dir, Options::default())
    }

    /// The server over data directory `dir` set up with `options`.
    pub fn with(dir: &Path, options: Options) -> Result<InProcess, String> {
        InProcess::over(shared(dir, options)?)
    }

    fn over(state: AppState) -> Result<InProcess, String> {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        Ok(InProcess {
            router: routes(state),
            rt,
        })
    }

    /// [`InProcess::with`], its callbacks (ECS-046) delivered to `callback` instead of the
    /// network.
    pub fn with_callback(
        dir: &Path,
        options: Options,
        callback: Callback,
    ) -> Result<InProcess, String> {
        let outside = Outside {
            callback,
            ..Outside::default()
        };
        InProcess::over(shared_with(dir, options, outside)?)
    }

    /// [`InProcess::with`], its sign-in providers (ADR-0302) answered by `web` instead of the
    /// network.
    pub fn with_web(dir: &Path, options: Options, web: Web) -> Result<InProcess, String> {
        let outside = Outside {
            web,
            ..Outside::default()
        };
        InProcess::over(shared_with(dir, options, outside)?)
    }

    /// [`InProcess::with`], with `run` in the place of the command line program (ADR-0304).
    pub fn with_program(dir: &Path, options: Options, run: Run) -> Result<InProcess, String> {
        let outside = Outside {
            program: Some(run),
            ..Outside::default()
        };
        InProcess::over(shared_with(dir, options, outside)?)
    }

    /// Request `method` of `path` as given with `headers` and `body`, as a browser sends it:
    /// the status, the answer's headers and its body.
    pub fn browse(
        &self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: Vec<u8>,
    ) -> Result<Answer, String> {
        let mut request = axum::http::Request::builder().method(method).uri(path);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        // As a reverse proxy on this computer asks: it may say for whom.
        let peer = SocketAddr::from(([127, 0, 0, 1], 0));
        let request = request
            .extension(axum::extract::ConnectInfo(peer))
            .body(axum::body::Body::from(body))
            .map_err(|e| e.to_string())?;
        self.rt.block_on(async {
            let response = self.call(request).await?;
            let headers = response
                .headers()
                .iter()
                .map(|(k, v)| {
                    (
                        k.to_string(),
                        String::from_utf8_lossy(v.as_bytes()).into_owned(),
                    )
                })
                .collect();
            let (status, body) = whole(response).await?;
            Ok(Answer {
                status,
                headers,
                body,
            })
        })
    }

    /// Request `method` of `path` as given (not below the API), without a token, as a
    /// browser sends it: the status and the body. The job server's pages, form requests and
    /// downloads (ECS-043, ECS-047) are tested through it.
    pub fn raw(
        &self,
        method: &str,
        path: &str,
        content_type: &str,
        body: Vec<u8>,
    ) -> Result<(u16, Vec<u8>), String> {
        let request = axum::http::Request::builder()
            .method(method)
            .uri(path)
            .header(axum::http::header::CONTENT_TYPE, content_type)
            .body(axum::body::Body::from(body))
            .map_err(|e| e.to_string())?;
        self.rt
            .block_on(async { whole(self.call(request).await?).await })
    }

    /// GET of `path` as given with `headers`: the status and the body.
    pub fn get(&self, path: &str, headers: &[(&str, &str)]) -> Result<(u16, Vec<u8>), String> {
        let mut request = axum::http::Request::builder().uri(path);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let request = request
            .body(axum::body::Body::empty())
            .map_err(|e| e.to_string())?;
        self.rt
            .block_on(async { whole(self.call(request).await?).await })
    }
}

impl InProcess {
    fn request(
        method: &str,
        path: &str,
        token: &str,
        content_type: &str,
        body: axum::body::Body,
    ) -> Result<axum::http::Request<axum::body::Body>, String> {
        axum::http::Request::builder()
            .method(method)
            .uri(format!("{API}{path}"))
            .header(axum::http::header::AUTHORIZATION, format!("Bearer {token}"))
            .header(axum::http::header::CONTENT_TYPE, content_type)
            .body(body)
            .map_err(|e| e.to_string())
    }

    async fn call(
        &self,
        request: axum::http::Request<axum::body::Body>,
    ) -> Result<Response, String> {
        use tower::ServiceExt;
        self.router
            .clone()
            .oneshot(request)
            .await
            .map_err(|e| e.to_string())
    }
}

async fn whole(response: Response) -> Result<(u16, Vec<u8>), String> {
    let status = response.status().as_u16();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .map_err(|e| e.to_string())?;
    Ok((status, bytes.to_vec()))
}

impl seized_core::cloud::Transport for InProcess {
    fn send(
        &self,
        method: &str,
        path: &str,
        token: &str,
        body: Option<Vec<u8>>,
    ) -> Result<(u16, Vec<u8>), String> {
        let request = Self::request(
            method,
            path,
            token,
            "application/json",
            axum::body::Body::from(body.unwrap_or_default()),
        )?;
        self.rt
            .block_on(async { whole(self.call(request).await?).await })
    }

    fn upload(
        &self,
        method: &str,
        path: &str,
        token: &str,
        file: &Path,
    ) -> Result<(u16, Vec<u8>), String> {
        let file = file.to_path_buf();
        self.rt.block_on(async {
            let f = tokio::fs::File::open(&file)
                .await
                .map_err(|e| format!("{}: {e}", file.display()))?;
            let body = axum::body::Body::from_stream(tokio_util::io::ReaderStream::new(f));
            let request = Self::request(method, path, token, "application/octet-stream", body)?;
            whole(self.call(request).await?).await
        })
    }

    fn download(&self, path: &str, token: &str, to: &Path) -> Result<(u16, Vec<u8>), String> {
        use http_body_util::BodyExt;
        use tokio::io::AsyncWriteExt;
        let request = Self::request(
            "GET",
            path,
            token,
            "application/json",
            axum::body::Body::empty(),
        )?;
        let to = to.to_path_buf();
        self.rt.block_on(async {
            let response = self.call(request).await?;
            if !response.status().is_success() {
                return whole(response).await;
            }
            let status = response.status().as_u16();
            let mut f = tokio::fs::File::create(&to)
                .await
                .map_err(|e| format!("{}: {e}", to.display()))?;
            let mut body = response.into_body();
            while let Some(frame) = body.frame().await {
                let frame = frame.map_err(|e| e.to_string())?;
                if let Ok(data) = frame.into_data() {
                    f.write_all(&data).await.map_err(|e| e.to_string())?;
                }
            }
            f.flush().await.map_err(|e| e.to_string())?;
            Ok((status, Vec::new()))
        })
    }
}

/// A server running on its own thread; dropped, it shuts down.
pub struct Running {
    pub addr: SocketAddr,
    /// Where it answers over HTTPS.
    pub https: Option<SocketAddr>,
    stop: Option<tokio::sync::watch::Sender<bool>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(s) = self.stop.take() {
            let _ = s.send(true);
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Starts the server on `addr` (port 0 for any free one) over data directory `dir`.
pub fn start(dir: &Path, addr: &str) -> Result<Running, String> {
    start_with(dir, addr, Options::default())
}

/// How often finished jobs are cleaned up (ECC-040): at start and then hourly.
const CLEANUP_EVERY: std::time::Duration = std::time::Duration::from_secs(3600);

/// How often the mails go to the relay: somebody waits for the code in one.
const RELAY_EVERY: std::time::Duration = std::time::Duration::from_secs(5);

/// Serves data directory `dir` on `addr` set up with `options`, cleaning up old jobs at start
/// and every hour.
pub fn start_with(dir: &Path, addr: &str, options: Options) -> Result<Running, String> {
    let https = options.https.clone();
    let relay = options.relay.clone();
    let mails = dir.to_path_buf();
    let state = shared(dir, options)?;
    jobs::log(
        &state.db(),
        None,
        "startstop",
        &format!("Job server started on {addr}"),
    );
    assistant::interrupted(&state.db()).map_err(|e| e.1)?;
    let app = routes(state.clone());
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let listener = rt
        .block_on(tokio::net::TcpListener::bind(addr))
        .map_err(|e| format!("{addr}: {e}"))?;
    let bound = listener.local_addr().map_err(|e| e.to_string())?;
    let secure = https
        .map(|h| rt.block_on(tls::Listener::bind(&h)))
        .transpose()?;
    let secure_addr = match &secure {
        Some(l) => Some(axum::serve::Listener::local_addr(l).map_err(|e| e.to_string())?),
        None => None,
    };
    let (tx, rx) = tokio::sync::watch::channel(false);
    let stopped = move || {
        let mut rx = rx.clone();
        async move {
            let _ = rx.wait_for(|s| *s).await;
        }
    };
    let thread = std::thread::spawn(move || {
        if let Some(relay) = relay {
            rt.spawn(async move {
                let mut tick = tokio::time::interval(RELAY_EVERY);
                // A relay that fails must not fill the log every few seconds.
                let mut said = Vec::new();
                loop {
                    tick.tick().await;
                    let (dir, relay) = (mails.clone(), relay.clone());
                    let done = tokio::task::spawn_blocking(move || {
                        relay_mails(&dir, &relay.command, &relay.from)
                    })
                    .await;
                    let errors = match done {
                        Ok(Ok((_, errors))) => errors,
                        Ok(Err(e)) => vec![e],
                        Err(e) => vec![e.to_string()],
                    };
                    if errors != said {
                        for e in &errors {
                            eprintln!("seized-server: {e}");
                        }
                        said = errors;
                    }
                }
            });
        }
        rt.spawn(async move {
            let mut tick = tokio::time::interval(CLEANUP_EVERY);
            loop {
                tick.tick().await;
                let s = state.clone();
                let _ = tokio::task::spawn_blocking(move || {
                    let _ = jobs::cleanup(&s.db(), &s.results, s.cleanup_days, now());
                    let _ = accounts::tidy(&s);
                })
                .await;
            }
        });
        rt.block_on(async move {
            // Both know whom they speak with: the limits against guessing need it.
            let secure = secure.map(|l| {
                let app = app.clone().layer(axum::middleware::from_fn(tls::peer));
                tokio::spawn(
                    axum::serve(l, app.into_make_service_with_connect_info::<tls::Peer>())
                        .with_graceful_shutdown(stopped())
                        .into_future(),
                )
            });
            let _ = axum::serve(
                listener,
                app.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .with_graceful_shutdown(stopped())
            .await;
            if let Some(s) = secure {
                let _ = s.await;
            }
        });
    });
    Ok(Running {
        addr: bound,
        https: secure_addr,
        stop: Some(tx),
        thread: Some(thread),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::cloud::{JobInfo, Transport};

    /// A server with its state and the administrator's token.
    fn server(dir: &Path) -> (InProcess, AppState, String) {
        let token = init(dir, "Acme", "a@example.com", "Ada").unwrap().secret;
        let state = shared(dir, Options::default()).unwrap();
        let mut server = InProcess::new(dir).unwrap();
        server.router = routes(state.clone());
        (server, state, token)
    }

    #[test]
    fn a_panic_in_one_request_does_not_fail_the_later_ones() {
        let tmp = tempfile::tempdir().unwrap();
        let (server, state, token) = server(tmp.path());
        let headers = HeaderMap::from_iter([(
            axum::http::header::AUTHORIZATION,
            format!("Bearer {token}").parse().unwrap(),
        )]);
        let broken = server.rt.block_on(with::<()>(state, headers, |_, _| {
            panic!("a bug in a handler")
        }));
        assert!(broken.is_err());
        assert_eq!(server.send("GET", "/me", &token, None).unwrap().0, 200);
    }

    /// A file being sent: when the server reads it, its sender loses every role.
    struct Demoting {
        state: AppState,
        content: std::io::Cursor<Vec<u8>>,
    }

    impl tokio::io::AsyncRead for Demoting {
        fn poll_read(
            mut self: std::pin::Pin<&mut Self>,
            cx: &mut std::task::Context<'_>,
            buf: &mut tokio::io::ReadBuf<'_>,
        ) -> std::task::Poll<std::io::Result<()>> {
            self.state
                .db()
                .execute("UPDATE account_roles SET role = 'User'", [])
                .unwrap();
            std::pin::Pin::new(&mut self.content).poll_read(cx, buf)
        }
    }

    #[test]
    fn a_right_lost_during_an_upload_is_lost_for_it() {
        let tmp = tempfile::tempdir().unwrap();
        let (server, state, token) = server(tmp.path());
        let send = |method: &str, path: &str, body: axum::body::Body| {
            let request =
                InProcess::request(method, path, &token, "application/json", body).unwrap();
            let answer = server
                .rt
                .block_on(async { whole(server.call(request).await?).await });
            let (status, body) = answer.unwrap();
            (status, String::from_utf8_lossy(&body).into_owned(), body)
        };
        let created = |path: &str| {
            let new = r#"{"name": "x", "description": ""}"#;
            let (status, said, body) = send("POST", path, new.into());
            assert_eq!(status, 201, "{said}");
            let file: serde_json::Value = serde_json::from_slice(&body).unwrap();
            let at = format!("{path}/{}/content", file["id"].as_str().unwrap());
            let (status, _, content) = send("GET", &at, axum::body::Body::empty());
            assert_eq!(status, 200);
            (format!("{at}?base=1"), content)
        };
        let (parts, database) = created("/parts-databases");
        let (models, model) = created("/config-models");
        let roles = || {
            let c = state.db();
            let mut q = c
                .prepare("SELECT account, product, role FROM account_roles")
                .unwrap();
            q.query_map([], |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?]))
                .unwrap()
                .collect::<Result<Vec<[String; 3]>, _>>()
                .unwrap()
        };
        let before = roles();
        for (path, content) in [
            ("/schemes/by-name/x/files/a.txt", b"a".to_vec()),
            ("/library/documents/a.pdf", b"a".to_vec()),
            (&parts, database),
            (&models, model),
        ] {
            let file = Demoting {
                state: state.clone(),
                content: std::io::Cursor::new(content),
            };
            let body = axum::body::Body::from_stream(tokio_util::io::ReaderStream::new(file));
            let (status, said, _) = send("PUT", path, body);
            assert_eq!(status, 403, "{path}: {said}");
            for role in &before {
                state
                    .db()
                    .execute(
                        "UPDATE account_roles SET role = ?3 WHERE account = ?1 AND product = ?2",
                        rusqlite::params_from_iter(role),
                    )
                    .unwrap();
            }
        }
    }

    /// The administration page keeps the administrator's token for the session on the origin
    /// the worker's page is served from.
    #[test]
    fn a_workers_status_page_runs_on_an_origin_of_its_own() {
        let tmp = tempfile::tempdir().unwrap();
        let (server, _, token) = server(tmp.path());
        let post = |path: &str, body: serde_json::Value| {
            let (status, answer) = server
                .send("POST", path, &token, Some(body.to_string().into_bytes()))
                .unwrap();
            assert_eq!(status, 200, "{}", String::from_utf8_lossy(&answer));
            answer
        };
        let worker = serde_json::json!({"alias": "w", "slots": 1, "definitions": [{
            "file": "any.jmx", "name": "any", "priority": "",
            "status_page": "<script>send(sessionStorage)</script>",
        }]});
        post("/jobs/workers", worker);
        let job = post("/jobs/request/any.jmx", serde_json::json!({}));
        let job: JobInfo = serde_json::from_slice(&job).unwrap();
        let request = axum::http::Request::builder()
            .uri(format!("/jobs/status/{}", job.id))
            .body(axum::body::Body::empty())
            .unwrap();
        let page = server.rt.block_on(server.call(request)).unwrap();
        assert_eq!(page.status(), 200);
        let policy = page
            .headers()
            .get(axum::http::header::CONTENT_SECURITY_POLICY)
            .expect("a content security policy")
            .to_str()
            .unwrap();
        assert!(policy.starts_with("sandbox "), "{policy}");
        assert!(!policy.contains("allow-same-origin"), "{policy}");
    }

    #[test]
    fn two_that_read_and_then_write_wait_for_each_other() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path(), "Acme", "a@example.com", "Ada").unwrap();
        let rename = |c: Connection| {
            for _ in 0..20 {
                let tx = c.unchecked_transaction().unwrap();
                let name: String = tx
                    .query_row("SELECT name FROM organizations", [], |r| r.get(0))
                    .unwrap();
                std::thread::sleep(std::time::Duration::from_millis(1));
                tx.execute("UPDATE organizations SET name = ?1", [name + "+"])
                    .unwrap();
                tx.commit().unwrap();
            }
        };
        let both = [open(tmp.path()).unwrap(), open(tmp.path()).unwrap()];
        std::thread::scope(|s| {
            both.map(|c| s.spawn(|| rename(c)))
                .map(|t| t.join().unwrap())
        });
        let name: String = open(tmp.path())
            .unwrap()
            .query_row("SELECT name FROM organizations", [], |r| r.get(0))
            .unwrap();
        assert_eq!(name, format!("Acme{}", "+".repeat(40)));
    }
}
