//! The self-hostable online services (T9.8, ADR-0146): an HTTP JSON API under `/api/v1/` with
//! its state in `server.db` (SQLite) in a data directory. Every request carries a personal
//! access token (`Authorization: Bearer …`); the token names the account, and the account its
//! organization and data-management role. Permissions follow `seized_core::cloud_access`.

mod callbacks;
mod catalog;
mod downloads;
mod jobs;
mod library;
mod mailer;
mod markups;
mod models;
mod orders;
mod parts;
mod production;
mod revisions;
mod schemes;
pub mod service;
mod storage;
mod viewer;

pub use callbacks::{Callback, Origin};
pub use catalog::{CatalogExtra, load_catalog};
pub use downloads::load_downloads;
pub use markups::{relay_mails, take_mails};
pub use storage::older_name;
pub use viewer::set_tier;

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use axum::Router;
use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use rusqlite::{Connection, OptionalExtension, params};
use seized_core::cloud::{
    API, Account, ErrorBody, Folder, LINKS, MAX_UPLOAD, Me, NewAccount, NewFolder, NewTeam,
    NewToken, Team, Token,
};
use seized_core::cloud_access::{Op, Role, role_allows};
use sha2::{Digest, Sha256};

/// The database file in a data directory.
pub const DATABASE: &str = "server.db";

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS organizations (id TEXT PRIMARY KEY, name TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS accounts (
    id TEXT PRIMARY KEY, organization TEXT NOT NULL REFERENCES organizations(id),
    email TEXT NOT NULL, name TEXT NOT NULL, role TEXT NOT NULL,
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

fn role_text(r: Role) -> &'static str {
    r.label()
}

pub(crate) fn now() -> i64 {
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
    let c = Connection::open(dir.join(DATABASE)).map_err(|e| e.to_string())?;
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
    c.execute_batch(catalog::SCHEMA)
        .map_err(|e| e.to_string())?;
    c.execute_batch(viewer::SCHEMA).map_err(|e| e.to_string())?;
    c.execute_batch(markups::SCHEMA)
        .map_err(|e| e.to_string())?;
    markups::upgrade(&c)?;
    c.execute_batch(jobs::SCHEMA).map_err(|e| e.to_string())?;
    c.execute_batch(orders::SCHEMA).map_err(|e| e.to_string())?;
    c.execute_batch(production::SCHEMA)
        .map_err(|e| e.to_string())?;
    Ok(c)
}

fn new_token(c: &Connection, account: &str, expires: Option<i64>) -> Result<Token, String> {
    let s = secret();
    c.execute(
        "INSERT INTO tokens (hash, account, expires) VALUES (?1, ?2, ?3)",
        params![hash(&s), account, expires],
    )
    .map_err(|e| e.to_string())?;
    Ok(Token { secret: s, expires })
}

/// Sets up data directory `dir` with organization `org` and its first administrator
/// (`seized-server init`); returns the administrator's token, shown this once.
pub fn init(dir: &Path, org: &str, email: &str, name: &str) -> Result<Token, String> {
    let c = open(dir)?;
    let org_id = uuid::Uuid::new_v4().to_string();
    let account = uuid::Uuid::new_v4().to_string();
    c.execute(
        "INSERT INTO organizations (id, name) VALUES (?1, ?2)",
        params![org_id, org],
    )
    .map_err(|e| e.to_string())?;
    c.execute(
        "INSERT INTO accounts (id, organization, email, name, role) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![account, org_id, email, name, role_text(Role::Admin)],
    )
    .map_err(|e| e.to_string())?;
    new_token(&c, &account, None)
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
    results: Vec<PathBuf>,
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
    pub results: Vec<PathBuf>,
    /// Where the callbacks of finished jobs may go (ADR-0294); a request naming another place
    /// is refused. Nowhere by default: the server reaches what its callers do not.
    pub callbacks: Vec<Origin>,
}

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

/// The caller a token names.
pub(crate) struct Caller {
    pub(crate) account: Account,
    pub(crate) organization: String,
    /// When the token ends, in seconds since 1970; none for one without end.
    expires: Option<i64>,
}

fn caller(c: &Connection, headers: &HeaderMap) -> Result<Caller, ApiError> {
    let unauthorized = || ApiError(StatusCode::UNAUTHORIZED, "A valid token is needed".into());
    let secret = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(unauthorized)?;
    let row = c
        .query_row(
            "SELECT a.id, a.email, a.name, a.role, a.organization, t.expires
             FROM tokens t JOIN accounts a ON a.id = t.account WHERE t.hash = ?1",
            params![hash(secret.trim())],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, Option<i64>>(5)?,
                ))
            },
        )
        .optional()
        .map_err(internal)?
        .ok_or_else(unauthorized)?;
    if row.5.is_some_and(|e| e < now()) {
        return Err(unauthorized());
    }
    Ok(Caller {
        account: Account {
            id: row.0,
            email: row.1,
            name: row.2,
            role: Role::from_label(&row.3).unwrap_or(Role::Guest),
        },
        organization: row.4,
        expires: row.5,
    })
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
    new_token(c, account, expires)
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
        let who = caller(&c, &headers)?;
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
        }))
    })
    .await
}

pub(crate) fn accounts_of(c: &Connection, org: &str) -> Result<Vec<Account>, ApiError> {
    let mut q = c
        .prepare("SELECT id, email, name, role FROM accounts WHERE organization = ?1 ORDER BY name")
        .map_err(internal)?;
    let rows = q
        .query_map(params![org], |r| {
            Ok(Account {
                id: r.get(0)?,
                email: r.get(1)?,
                name: r.get(2)?,
                role: Role::from_label(&r.get::<_, String>(3)?).unwrap_or(Role::Guest),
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
        accounts_of(c, &who.organization).map(axum::Json)
    })
    .await
}

async fn add_account(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<NewAccount>,
) -> Result<(StatusCode, axum::Json<Account>), ApiError> {
    with(s, h, move |c, who| {
        if who.account.role != Role::Admin {
            return Err(forbidden("add members"));
        }
        if n.email.trim().is_empty() {
            return Err(ApiError(StatusCode::BAD_REQUEST, "An e-mail is needed".into()));
        }
        let id = uuid::Uuid::new_v4().to_string();
        c.execute(
            "INSERT INTO accounts (id, organization, email, name, role) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, who.organization, n.email.trim(), n.name, role_text(n.role)],
        )
        .map_err(|e| match e {
            rusqlite::Error::SqliteFailure(f, _)
                if f.code == rusqlite::ErrorCode::ConstraintViolation =>
            {
                ApiError(StatusCode::CONFLICT, format!("{} is already a member", n.email))
            }
            e => internal(e),
        })?;
        Ok((
            StatusCode::CREATED,
            axum::Json(Account {
                id,
                email: n.email.trim().to_string(),
                name: n.name,
                role: n.role,
            }),
        ))
    })
    .await
}

async fn own_token(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<NewToken>,
) -> Result<(StatusCode, axum::Json<Token>), ApiError> {
    with(s, h, move |c, who| {
        issue_token(c, &who, &who.account.id, n.expires)
    })
    .await
}

async fn token_for(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(account): UrlPath<String>,
    axum::Json(n): axum::Json<NewToken>,
) -> Result<(StatusCode, axum::Json<Token>), ApiError> {
    with(s, h, move |c, who| {
        if who.account.role != Role::Admin {
            return Err(forbidden("create tokens for other members"));
        }
        let member: Option<String> = c
            .query_row(
                "SELECT id FROM accounts WHERE id = ?1 AND organization = ?2",
                params![account, who.organization],
                |r| r.get(0),
            )
            .optional()
            .map_err(internal)?;
        let member =
            member.ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "No such member".into()))?;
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
        if who.account.role != Role::Admin {
            return Err(forbidden("create teams"));
        }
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
            "INSERT INTO teams (id, organization, name) VALUES (?1, ?2, ?3)",
            params![id, who.organization, n.name],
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
        if !role_allows(who.account.role, Op::ManageFolders) {
            return Err(forbidden("create folders"));
        }
        if n.name.trim().is_empty() {
            return Err(ApiError(StatusCode::BAD_REQUEST, "A name is needed".into()));
        }
        if let Some(parent) = &n.parent
            && !storage::folder_exists(c, &who.organization, parent)?
        {
            return Err(storage::not_found("No such folder"));
        }
        // CLD-035: names unique among siblings.
        let taken: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM folders WHERE organization = ?1 AND parent IS ?2 AND name = ?3",
                params![who.organization, n.parent, n.name.trim()],
                |r| r.get(0),
            )
            .map_err(internal)?;
        if taken > 0 {
            return Err(ApiError(
                StatusCode::CONFLICT,
                format!("A folder {} exists here", n.name.trim()),
            ));
        }
        let id = uuid::Uuid::new_v4().to_string();
        c.execute(
            "INSERT INTO folders (id, organization, parent, name, owner) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, who.organization, n.parent, n.name.trim(), who.account.id],
        )
        .map_err(internal)?;
        Ok((
            StatusCode::CREATED,
            axum::Json(Folder {
                id,
                parent: n.parent,
                name: n.name.trim().to_string(),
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
    shared_with(dir, options, callbacks::http_callback())
}

fn shared_with(dir: &Path, options: Options, callback: Callback) -> Result<AppState, String> {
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
        callback,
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
pub fn cleanup_jobs(dir: &Path, results: &[PathBuf], days: u32, now: i64) -> Result<usize, String> {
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
        .route("/jobs/admin", get(jobs::admin_page))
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
        .route(&format!("{API}/accounts/{{id}}/tokens"), post(token_for))
        .route(&format!("{API}/tokens"), post(own_token))
        .route(&format!("{API}/teams"), get(list_teams).post(add_team))
        .route(
            &format!("{API}/folders"),
            get(list_folders).post(add_folder),
        )
        .route(
            &format!("{API}/folders/{{id}}"),
            axum::routing::delete(storage::delete_folder),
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
            axum::routing::delete(storage::delete_item),
        )
        .route(
            &format!("{API}/items/{{id}}/content"),
            get(storage::download),
        )
        .route(
            &format!("{API}/items/{{id}}/publish"),
            post(storage::publish),
        )
        .route(&format!("{API}/items/{{id}}/older"), post(storage::older))
        .route(
            &format!("{API}/items/{{id}}/shares"),
            get(storage::get_shares).put(storage::put_shares),
        )
        .route(&format!("{API}{LINKS}/{{secret}}"), get(storage::link))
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
        .route(&format!("{API}/library/search"), post(library::search))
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
            get(library::get_filters).put(library::put_filter),
        )
        .route(&format!("{API}/viewer/projects"), get(viewer::list))
        .route(
            &format!("{API}/viewer/items/{{item}}/versions"),
            put(viewer::publish),
        )
        .route(
            &format!("{API}/viewer/projects/{{id}}"),
            axum::routing::delete(viewer::delete_project),
        )
        .route(
            &format!("{API}/viewer/projects/{{id}}/versions/{{number}}"),
            axum::routing::delete(viewer::delete_version),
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
        .route("/downloads", get(downloads::page))
        .route(
            &format!("{API}/downloads/releases.json"),
            get(downloads::list),
        )
        .route(
            &format!("{API}/downloads/files/{{name}}"),
            get(downloads::file),
        )
        .route("/viewer", get(viewer::app_redirect))
        .route("/viewer/", get(viewer::app))
        .route("/viewer/sw.js", get(viewer::service_worker))
        .route("/viewer/manifest.json", get(viewer::manifest))
        .route("/viewer/model3d.js", get(viewer::model3d_script))
        .route("/viewer/markup.js", get(viewer::markup_script))
        .route(&format!("{API}/catalog/access"), get(catalog::get_access))
        .route(
            &format!("{API}/accounts/{{id}}/portal"),
            put(catalog::put_access),
        )
        .route(&format!("{API}/catalog/search"), post(catalog::search))
        .route(&format!("{API}/catalog/parts/{{id}}"), get(catalog::detail))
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
        .layer(axum::middleware::from_fn_with_state(
            shared.exposed,
            exposed_only,
        ))
        .layer(axum::middleware::from_fn(served_versions_only))
        .with_state(shared)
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
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        Ok(InProcess {
            router: router_with(dir, options)?,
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
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        Ok(InProcess {
            router: shared_with(dir, options, callback).map(routes)?,
            rt,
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
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(s) = self.stop.take() {
            let _ = s.send(());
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

/// Serves data directory `dir` on `addr` set up with `options`, cleaning up old jobs at start
/// and every hour.
pub fn start_with(dir: &Path, addr: &str, options: Options) -> Result<Running, String> {
    let state = shared(dir, options)?;
    jobs::log(
        &state.db(),
        None,
        "startstop",
        &format!("Job server started on {addr}"),
    );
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
    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    let thread = std::thread::spawn(move || {
        rt.spawn(async move {
            let mut tick = tokio::time::interval(CLEANUP_EVERY);
            loop {
                tick.tick().await;
                let s = state.clone();
                let _ = tokio::task::spawn_blocking(move || {
                    jobs::cleanup(&s.db(), &s.results, s.cleanup_days, now())
                })
                .await;
            }
        });
        rt.block_on(async move {
            let _ = axum::serve(listener, app)
                .with_graceful_shutdown(async {
                    let _ = rx.await;
                })
                .await;
        });
    });
    Ok(Running {
        addr: bound,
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
}
