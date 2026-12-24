//! The job server (T11.54, T11.55, ADR-0199; spec ECC-038, ECC-040, ECS-036, ECS-037,
//! ECS-042 to ECS-047, ECA-063): the queue of jobs and the registered workers, in
//! `server.db`. Workers connect out, register with the definitions they have, take jobs when
//! they have a free slot, report progress while a job runs and the job when it is finished;
//! the scheduling is `seized_core::config_job::next_job`. Jobs come from the API, from web
//! requests (REST, URL and HTML form) to definitions with a web service trigger, and their
//! results are offered for download and called back. Finished jobs are removed with their
//! result folders after the clean-up days. A worker is trusted with what it reports: its
//! token is an administrator's, and results count only below the folders the operator names
//! (ADR-0311).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use axum::extract::{Path as UrlPath, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use rusqlite::{Connection, OptionalExtension, params};
use seized_core::cloud::{
    API, CALLBACK_KEYS, Download, JobDefinitionInfo, JobFinished, JobInfo, JobOrder, JobProgress,
    JobState, NewJob, WorkerInfo, WorkerRegistration,
};
use seized_core::cloud_access::Role;
use seized_core::config_job::{self as cj, Priority, Queued, Running};

use crate::accounts::limit_client;
use crate::{ApiError, AppState, Caller, Origin, forbidden, internal, now, with};

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS job_workers (
    id TEXT PRIMARY KEY, organization TEXT NOT NULL REFERENCES organizations(id),
    alias TEXT NOT NULL, slots INTEGER NOT NULL, definitions TEXT NOT NULL,
    last_seen INTEGER NOT NULL, UNIQUE (organization, alias));
CREATE TABLE IF NOT EXISTS jobs (
    id TEXT PRIMARY KEY, organization TEXT NOT NULL REFERENCES organizations(id),
    seq INTEGER NOT NULL, definition TEXT NOT NULL, file TEXT, name TEXT NOT NULL,
    suffix TEXT NOT NULL, priority TEXT NOT NULL, worker_mutex TEXT, global_mutex TEXT,
    state TEXT NOT NULL, worker TEXT, submitted INTEGER NOT NULL, finished INTEGER,
    folder TEXT, log TEXT NOT NULL DEFAULT '',
    params TEXT NOT NULL DEFAULT '{}', json TEXT, callback TEXT,
    message TEXT NOT NULL DEFAULT '', result TEXT NOT NULL DEFAULT '{}',
    downloads TEXT NOT NULL DEFAULT '[]', started_ms INTEGER, finished_ms INTEGER,
    stop_requested INTEGER NOT NULL DEFAULT 0, cancelled INTEGER NOT NULL DEFAULT 0,
    queued_name TEXT NOT NULL DEFAULT '', note TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS job_log (
    id INTEGER PRIMARY KEY AUTOINCREMENT, organization TEXT, time INTEGER NOT NULL,
    severity TEXT NOT NULL, text TEXT NOT NULL);
";

/// The columns jobs gained later; the table of an older data directory gets them.
pub(crate) fn upgrade(c: &Connection) -> Result<(), String> {
    crate::add_columns(
        c,
        "jobs",
        &[
            ("cancelled", "INTEGER NOT NULL DEFAULT 0"),
            ("queued_name", "TEXT NOT NULL DEFAULT ''"),
            ("note", "TEXT NOT NULL DEFAULT ''"),
        ],
    )
}

/// Writes a line to the job server's log (ECC-045); `org` none for the whole server.
pub(crate) fn log(c: &Connection, org: Option<&str>, severity: &str, text: &str) {
    // The log is best effort: a line that cannot be written must not fail the request.
    let _ = c.execute(
        "INSERT INTO job_log (organization, time, severity, text) VALUES (?1, ?2, ?3, ?4)",
        params![org, now(), severity, text],
    );
}

/// Puts the jobs of workers no longer heard from back into the queue (ECC-042): they
/// start again from their first step on another worker, or this one when it is back.
fn requeue_lost(c: &Connection, org: &str) -> Result<(), ApiError> {
    let lost: Vec<(String, String)> = c
        .prepare(
            "SELECT j.id, w.alias FROM jobs j JOIN job_workers w ON w.id = j.worker
             WHERE j.organization = ?1 AND j.state = 'running' AND w.last_seen < ?2",
        )
        .map_err(internal)?
        .query_map(params![org, now() - cj::UNAVAILABLE_AFTER_SECS], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .map_err(internal)?
        .collect::<Result<_, _>>()
        .map_err(internal)?;
    for (id, alias) in lost {
        if cancelled(c, &id)? {
            // Asked to end while its worker went away: nothing is left to wait for.
            end_cancelled(c, &id)?;
            continue;
        }
        requeue(c, &id)?;
        log(
            c,
            Some(org),
            "warning",
            &format!("Worker {alias} is unavailable: job {id} is queued again"),
        );
    }
    Ok(())
}

/// Job `id` back in the queue, to start again from its first step (ECC-041).
fn requeue(c: &Connection, id: &str) -> Result<(), ApiError> {
    c.execute(
        "UPDATE jobs SET state = 'queued', worker = NULL, started_ms = NULL, stop_requested = 0,
         name = CASE queued_name WHEN '' THEN name ELSE queued_name END, message = '', result = '{}', downloads = '[]' WHERE id = ?1",
        params![id],
    )
    .map_err(internal)?;
    Ok(())
}

/// Whether a user cancelled job `id` while it ran.
fn cancelled(c: &Connection, id: &str) -> Result<bool, ApiError> {
    c.query_row(
        "SELECT cancelled FROM jobs WHERE id = ?1",
        params![id],
        |r| r.get(0),
    )
    .map_err(internal)
}

/// Ends job `id` as cancelled (ECC-044).
fn end_cancelled(c: &Connection, id: &str) -> Result<(), ApiError> {
    c.execute(
        "UPDATE jobs SET state = ?1, finished = ?2, finished_ms = ?3, cancelled = 1
         WHERE id = ?4",
        params![state_text(JobState::Cancelled), now(), now_ms(), id],
    )
    .map_err(internal)?;
    Ok(())
}

/// Seconds in a day.
const DAY: i64 = 86_400;

/// The query values moving a queued job (ECS-044, ECC-044): to the head of the queue, just
/// below the jobs of highest priority, and to its end.
const TO_HEAD: &str = "highestPriority";
const TO_NEXT_HIGHEST: &str = "nextHighest";
const TO_END: &str = "lowest";

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

fn state_text(s: JobState) -> &'static str {
    match s {
        JobState::Queued => "queued",
        JobState::Running => "running",
        JobState::Succeeded => "succeeded",
        JobState::Failed => "failed",
        JobState::Cancelled => "cancelled",
    }
}

fn state_of(s: &str) -> JobState {
    match s {
        "running" => JobState::Running,
        "succeeded" => JobState::Succeeded,
        "failed" => JobState::Failed,
        "cancelled" => JobState::Cancelled,
        _ => JobState::Queued,
    }
}

fn not_found(what: String) -> ApiError {
    ApiError(StatusCode::NOT_FOUND, what)
}

fn bad(what: impl Into<String>) -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, what.into())
}

/// Guests look at the jobs; starting and stopping them is work.
fn may_work(who: &Caller) -> Result<(), ApiError> {
    if who.role >= Role::User {
        Ok(())
    } else {
        Err(forbidden("start or change jobs"))
    }
}

/// Runs `f` on the database without a caller: for the web requests a definition opens to
/// everyone and the links a job's id makes reachable (ADR-0199 amendment T11.55).
async fn anonymous<T: Send + 'static>(
    s: AppState,
    f: impl FnOnce(&Connection) -> Result<T, ApiError> + Send + 'static,
) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(move || {
        let c = s.db();
        f(&c)
    })
    .await
    .map_err(internal)?
}

/// A folder job results lie below (ADR-0311), and whose they are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Results {
    /// The company organization by its name. Without one the folder is the only company
    /// organization's; when there are several, it is nobody's.
    pub organization: Option<String>,
    pub folder: PathBuf,
}

impl From<PathBuf> for Results {
    fn from(folder: PathBuf) -> Results {
        Results {
            organization: None,
            folder,
        }
    }
}

impl Results {
    /// `DIR` or `ORGANIZATION=DIR`.
    pub fn parse(text: &str) -> Results {
        match text.split_once('=') {
            // A `=` further on belongs to the path.
            Some((name, dir)) if !name.contains(['/', '\\']) => Results {
                organization: Some(name.to_string()),
                folder: dir.into(),
            },
            _ => PathBuf::from(text).into(),
        }
    }
}

/// The result folder a worker of `org` reported, with links resolved: none unless it exists
/// below one of `results` that is this organization's. Those folders themselves hold every
/// job's results and are no job's own.
fn result_folder(
    c: &Connection,
    org: &str,
    results: &[Results],
    reported: &str,
) -> rusqlite::Result<Option<PathBuf>> {
    let Ok(folder) = Path::new(reported).canonicalize() else {
        return Ok(None);
    };
    let (name, only): (String, bool) = c.query_row(
        "SELECT name, NOT EXISTS (SELECT 1 FROM organizations o
             WHERE o.kind = 'company' AND o.id <> organizations.id)
         FROM organizations WHERE id = ?1",
        params![org],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    Ok(results
        .iter()
        .filter(|r| match &r.organization {
            Some(o) => *o == name,
            None => only,
        })
        .filter_map(|r| r.folder.canonicalize().ok())
        .any(|r| folder != r && folder.starts_with(r))
        .then_some(folder))
}

/// The definitions worker `id` of `org` reported.
fn definitions(c: &Connection, org: &str, id: &str) -> Result<Vec<JobDefinitionInfo>, ApiError> {
    let text: String = c
        .query_row(
            "SELECT definitions FROM job_workers WHERE id = ?1 AND organization = ?2",
            params![id, org],
            |r| r.get(0),
        )
        .optional()
        .map_err(internal)?
        .ok_or_else(|| not_found(format!("There is no worker {id}")))?;
    serde_json::from_str(&text).map_err(internal)
}

/// The organization and reported definition `file`: in `org`, or, for an anonymous web
/// request, wherever a worker reports it with a web service trigger (in one organization
/// only).
fn find_definition(
    c: &Connection,
    org: Option<&str>,
    file: &str,
) -> Result<(String, JobDefinitionInfo), ApiError> {
    let rows: Vec<(String, String)> = c
        .prepare("SELECT organization, definitions FROM job_workers")
        .map_err(internal)?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(internal)?
        .collect::<Result<_, _>>()
        .map_err(internal)?;
    let mut found: Vec<(String, JobDefinitionInfo)> = rows
        .into_iter()
        .filter(|(o, _)| org.is_none_or(|x| x == o))
        .flat_map(|(o, d)| {
            serde_json::from_str::<Vec<JobDefinitionInfo>>(&d)
                .unwrap_or_default()
                .into_iter()
                .map(move |i| (o.clone(), i))
        })
        .filter(|(_, d)| d.file == file && d.error.is_none() && (org.is_some() || d.web))
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found.dedup_by(|a, b| a.0 == b.0);
    match found.len() {
        0 => Err(not_found(format!(
            "No registered worker has the job definition {file}{}",
            if org.is_none() {
                " with a web service trigger"
            } else {
                ""
            }
        ))),
        1 => Ok(found.remove(0)),
        _ => Err(ApiError(
            StatusCode::CONFLICT,
            format!("The job definition {file} is ambiguous: request it with a token"),
        )),
    }
}

const JOB_COLUMNS: &str = "id, definition, name, state, priority, worker, submitted, finished, \
                           folder, log, params, callback, message, result, downloads, \
                           started_ms, finished_ms, note";

/// A download's entry (ECS-047): a URL as it is, a file by its link on this server.
fn download(id: &str, n: usize, entry: &str) -> Download {
    if entry.starts_with("http://") || entry.starts_with("https://") {
        Download {
            title: entry.rsplit('/').next().unwrap_or(entry).to_string(),
            href: entry.to_string(),
        }
    } else {
        Download {
            title: Path::new(entry)
                .file_name()
                .map_or_else(|| entry.to_string(), |n| n.to_string_lossy().into_owned()),
            href: format!("/jobs/{id}/downloads/{n}"),
        }
    }
}

fn job_row(r: &rusqlite::Row) -> rusqlite::Result<JobInfo> {
    let id: String = r.get(0)?;
    let log: String = r.get(9)?;
    let json = |k: usize| -> rusqlite::Result<String> { r.get(k) };
    let downloads: Vec<String> = serde_json::from_str(&json(14)?).unwrap_or_default();
    let started: Option<i64> = r.get(15)?;
    let finished_ms: Option<i64> = r.get(16)?;
    Ok(JobInfo {
        definition: r.get(1)?,
        name: r.get(2)?,
        state: state_of(&r.get::<_, String>(3)?),
        priority: r.get(4)?,
        worker: r.get(5)?,
        submitted: r.get(6)?,
        finished: r.get(7)?,
        folder: r.get(8)?,
        log: log.lines().map(str::to_string).collect(),
        params: serde_json::from_str(&json(10)?).unwrap_or_default(),
        callback: r.get(11)?,
        message: r.get(12)?,
        result: serde_json::from_str(&json(13)?).unwrap_or_default(),
        duration_ms: started.zip(finished_ms).map(|(a, b)| b - a),
        downloads: downloads
            .iter()
            .enumerate()
            .map(|(n, e)| download(&id, n, e))
            .collect(),
        note: r.get(17)?,
        link: format!("{API}/jobs/{id}"),
        id,
    })
}

/// Job `id`, of `org` when given.
fn job(c: &Connection, org: Option<&str>, id: &str) -> Result<JobInfo, ApiError> {
    c.query_row(
        &format!(
            "SELECT {JOB_COLUMNS} FROM jobs WHERE id = ?1 AND (?2 IS NULL OR organization = ?2)"
        ),
        params![id, org],
        job_row,
    )
    .optional()
    .map_err(internal)?
    .ok_or_else(|| not_found(format!("There is no job {id}")))
}

/// `POST /jobs/workers`: registers a worker, or updates the one of that alias.
pub(crate) async fn register(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(w): axum::Json<WorkerRegistration>,
) -> Result<axum::Json<WorkerInfo>, ApiError> {
    with(s, h, move |c, who| {
        let alias = w.alias.trim();
        if alias.is_empty() {
            return Err(bad("A worker needs an alias"));
        }
        let slots = w.slots.clamp(1, 99);
        let defs = serde_json::to_string(&w.definitions).map_err(internal)?;
        let existing: Option<String> = c
            .query_row(
                "SELECT id FROM job_workers WHERE organization = ?1 AND alias = ?2",
                params![who.organization, alias],
                |r| r.get(0),
            )
            .optional()
            .map_err(internal)?;
        let id = existing.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        c.execute(
            "INSERT INTO job_workers (id, organization, alias, slots, definitions, last_seen)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (id) DO UPDATE SET slots = ?4, definitions = ?5, last_seen = ?6",
            params![id, who.organization, alias, slots, defs, now()],
        )
        .map_err(internal)?;
        // ECC-043: what does not read is an error, what does a detail.
        for d in &w.definitions {
            match &d.error {
                Some(e) => log(
                    c,
                    Some(&who.organization),
                    "error",
                    &format!("{alias}: {}: {e}", d.file),
                ),
                None => log(
                    c,
                    Some(&who.organization),
                    "detail",
                    &format!("{alias}: {} ({})", d.file, d.name),
                ),
            }
        }
        worker_info(c, &who.organization, &id).map(axum::Json)
    })
    .await
}

fn worker_info(c: &Connection, org: &str, id: &str) -> Result<WorkerInfo, ApiError> {
    let (alias, slots, last_seen): (String, u32, i64) = c
        .query_row(
            "SELECT alias, slots, last_seen FROM job_workers WHERE id = ?1 AND organization = ?2",
            params![id, org],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(internal)?;
    let running: u32 = c
        .query_row(
            "SELECT COUNT(*) FROM jobs WHERE worker = ?1 AND state = 'running'",
            params![id],
            |r| r.get(0),
        )
        .map_err(internal)?;
    Ok(WorkerInfo {
        id: id.to_string(),
        alias,
        slots,
        running,
        last_seen,
        definitions: definitions(c, org, id)?
            .into_iter()
            .map(|d| d.file)
            .collect(),
        status: cj::WorkerStatus::of(last_seen, now(), running, slots)
            .key()
            .to_string(),
    })
}

/// `GET /jobs/workers`.
pub(crate) async fn workers(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Vec<WorkerInfo>>, ApiError> {
    with(s, h, |c, who| {
        requeue_lost(c, &who.organization)?;
        let ids: Vec<String> = c
            .prepare("SELECT id FROM job_workers WHERE organization = ?1 ORDER BY alias")
            .map_err(internal)?
            .query_map(params![who.organization], |r| r.get(0))
            .map_err(internal)?
            .collect::<Result<_, _>>()
            .map_err(internal)?;
        ids.iter()
            .map(|id| worker_info(c, &who.organization, id))
            .collect::<Result<Vec<_>, _>>()
            .map(axum::Json)
    })
    .await
}

/// What a request gives a job besides its definition.
#[derive(Default)]
struct Input {
    file: Option<String>,
    params: BTreeMap<String, String>,
    json: Option<String>,
    callback: Option<String>,
}

/// Queues a job of definition `info` in `org` (ECS-036: a new id and name suffix).
fn queue(
    c: &Connection,
    org: &str,
    info: &JobDefinitionInfo,
    input: Input,
) -> Result<JobInfo, ApiError> {
    let id = uuid::Uuid::new_v4().to_string();
    // ECC-044: what the job came by, until a worker has its name.
    let queued_name = input
        .file
        .as_deref()
        // The worker's path, perhaps of another system.
        .and_then(|f| f.rsplit(['/', '\\']).next())
        .or_else(|| input.params.get(cj::QUEUED_NAME).map(|n| n.trim()))
        .filter(|n| !n.is_empty())
        .unwrap_or(&info.name);
    let seq: i64 = c
        .query_row("SELECT COALESCE(MAX(seq), 0) + 1 FROM jobs", [], |r| {
            r.get(0)
        })
        .map_err(internal)?;
    c.execute(
        "INSERT INTO jobs (id, organization, seq, definition, file, name, suffix, priority,
         worker_mutex, global_mutex, state, submitted, params, json, callback, queued_name)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 'queued', ?11, ?12, ?13, ?14, ?6)",
        params![
            id,
            org,
            seq,
            info.file,
            input.file,
            queued_name,
            cj::name_suffix_now(),
            Priority::of(Some(&info.priority)).key(),
            info.worker_mutex,
            info.global_mutex,
            now(),
            serde_json::to_string(&input.params).map_err(internal)?,
            input.json,
            input.callback,
        ],
    )
    .map_err(internal)?;
    job(c, Some(org), &id)
}

/// `POST /jobs`: queues a job of a definition some worker has.
pub(crate) async fn submit(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(j): axum::Json<NewJob>,
) -> Result<axum::Json<JobInfo>, ApiError> {
    with(s, h, move |c, who| {
        may_work(&who)?;
        let (org, info) = find_definition(c, Some(&who.organization), &j.definition)?;
        queue(
            c,
            &org,
            &info,
            Input {
                file: j.file,
                ..Input::default()
            },
        )
        .map(axum::Json)
    })
    .await
}

/// A REST request's input (ECS-042, ECS-044): `params` (texts), the JSON under the
/// definition's alias, and a callback under one of [`CALLBACK_KEYS`] to one of `callbacks`.
fn rest_input(
    body: &serde_json::Value,
    info: &JobDefinitionInfo,
    callbacks: &[Origin],
) -> Result<Input, ApiError> {
    let params = match body.get("params") {
        None | Some(serde_json::Value::Null) => BTreeMap::new(),
        Some(serde_json::Value::Object(o)) => o
            .iter()
            .map(|(k, v)| {
                let text = match v {
                    serde_json::Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                (k.clone(), text)
            })
            .collect(),
        Some(_) => return Err(bad("params is an object of names and values")),
    };
    let alias = info
        .json_alias
        .clone()
        .unwrap_or_else(|| cj::DEFAULT_JSON_KEY.to_string());
    let callback = CALLBACK_KEYS
        .iter()
        .find_map(|k| body.get(*k))
        .map(|c| {
            let href = c.get("href").and_then(serde_json::Value::as_str);
            let (href, origin) = href
                .and_then(|h| Some((h, Origin::of_href(h)?)))
                .ok_or_else(|| bad("A callback is {\"href\": \"http(s)://…\"}"))?;
            if callbacks.contains(&origin) {
                Ok(href.to_string())
            } else {
                Err(ApiError(
                    StatusCode::FORBIDDEN,
                    "This server sends no callbacks to that address (--callback)".into(),
                ))
            }
        })
        .transpose()?;
    Ok(Input {
        file: None,
        params,
        json: body.get(&alias).map(serde_json::Value::to_string),
        callback,
    })
}

/// `POST /api/v1/jobs/request/{definition}` (ECS-044): queues a job of a definition with its
/// parameters, JSON and callback, for a caller with a token.
pub(crate) async fn api_request(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(definition): UrlPath<String>,
    axum::Json(body): axum::Json<serde_json::Value>,
) -> Result<axum::Json<JobInfo>, ApiError> {
    let callbacks = s.callbacks.clone();
    with(s, h, move |c, who| {
        may_work(&who)?;
        let (org, info) = find_definition(c, Some(&who.organization), &definition)?;
        let input = rest_input(&body, &info, &callbacks)?;
        queue(c, &org, &info, input).map(axum::Json)
    })
    .await
}

/// Name/value pairs with repeated names merged, their values separated by tabs (ECS-043).
fn merged(pairs: Vec<(String, String)>) -> BTreeMap<String, String> {
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    for (k, v) in pairs {
        out.entry(k)
            .and_modify(|x| {
                x.push('\t');
                x.push_str(&v);
            })
            .or_insert(v);
    }
    out
}

/// The jobs one client starts in an hour without a sign-in.
const CLIENT_JOBS: i64 = 300;

/// `GET /jobs/request/{definition}?k=v…` and an HTML form's `POST` to it (ECS-043): queues a
/// job of a definition with a web service trigger, its parameters from the query or the
/// form, and answers with its progress page. A JSON body is a REST request without a token.
pub(crate) async fn web_request(
    State(s): State<AppState>,
    UrlPath(definition): UrlPath<String>,
    Query(query): Query<Vec<(String, String)>>,
    h: HeaderMap,
    body: axum::body::Bytes,
) -> Result<Response, ApiError> {
    let json_body = h
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|t| t.starts_with("application/json"));
    let form: Vec<(String, String)> = if json_body || body.is_empty() {
        Vec::new()
    } else {
        serde_urlencoded::from_bytes(&body).map_err(|e| bad(e.to_string()))?
    };
    let json: Option<serde_json::Value> = if json_body {
        Some(serde_json::from_slice(&body).map_err(|e| bad(e.to_string()))?)
    } else {
        None
    };
    let callbacks = s.callbacks.clone();
    let j = anonymous(s, move |c| {
        limit_client(c, &h, "job", CLIENT_JOBS)?;
        let (org, info) = find_definition(c, None, &definition)?;
        let input = match &json {
            Some(b) => rest_input(b, &info, &callbacks)?,
            None => Input {
                // URL parameters count for a GET; a POST takes its form (ECS-043, ECS-044).
                params: merged(if form.is_empty() { query } else { form }),
                ..Input::default()
            },
        };
        queue(c, &org, &info, input)
    })
    .await?;
    Ok(if json_body {
        axum::Json(j).into_response()
    } else {
        status_html(&j).into_response()
    })
}

/// The HTML escape of `s`.
fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// A job's progress page (ECS-043): its name, state and message, its downloads once
/// finished; it reloads itself while the job is not finished.
fn status_html(j: &JobInfo) -> Html<String> {
    let done = j.state.is_over();
    let refresh = if done {
        String::new()
    } else {
        format!(
            "<meta http-equiv=\"refresh\" content=\"2; url=/jobs/status/{}\">",
            esc(&j.id)
        )
    };
    let downloads: String = j
        .downloads
        .iter()
        .map(|d| {
            format!(
                "<li><a href=\"{}\">{}</a></li>",
                esc(&d.href),
                esc(&d.title)
            )
        })
        .collect();
    Html(format!(
        "<!doctype html><html><head><meta charset=\"utf-8\">{refresh}<title>{name}</title></head>\
         <body><h1>{name}</h1><p>Job {id}: <strong>{state}</strong></p><p>{message}</p>\
         <ul>{downloads}</ul></body></html>",
        name = esc(&j.name),
        id = esc(&j.id),
        state = state_text(j.state),
        message = esc(&j.message),
    ))
}

/// Gives a definition's own status page an origin of its own: its scripts run, but cannot read
/// the token the administration page keeps for the session on the server's (ADR-0311).
const CUSTOM_PAGE_POLICY: &str = "sandbox allow-scripts allow-forms allow-popups \
                                  allow-popups-to-escape-sandbox allow-modals allow-downloads";

/// `GET /jobs/status/{id}`: the progress page; the job's id is the key to it.
pub(crate) async fn status_page(
    State(s): State<AppState>,
    UrlPath(id): UrlPath<String>,
) -> Result<Response, ApiError> {
    anonymous(s, move |c| {
        let j = job(c, None, &id)?;
        let org: String = c
            .query_row(
                "SELECT organization FROM jobs WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .map_err(internal)?;
        // ECS-049: the definition's own page, where a worker reports one.
        let template = find_definition(c, Some(&org), &j.definition)
            .ok()
            .and_then(|(_, d)| d.status_page);
        Ok(match template {
            Some(t) => (
                [(header::CONTENT_SECURITY_POLICY, CUSTOM_PAGE_POLICY)],
                custom_status_html(&t, &j),
            )
                .into_response(),
            None => status_html(&j).into_response(),
        })
    })
    .await
}

/// A definition's custom status page (ECS-049) filled in for job `j`: `{{id}}`, `{{name}}`,
/// `{{state}}`, `{{message}}`, `{{downloads}}` (a list of links) and `{{result}}` (JSON),
/// each escaped for HTML.
fn custom_status_html(template: &str, j: &JobInfo) -> Html<String> {
    let downloads: String = j
        .downloads
        .iter()
        .map(|d| {
            format!(
                "<li><a href=\"{}\">{}</a></li>",
                esc(&d.href),
                esc(&d.title)
            )
        })
        .collect();
    let result = serde_json::to_string(&j.result).unwrap_or_default();
    Html(
        template
            .replace("{{id}}", &esc(&j.id))
            .replace("{{name}}", &esc(&j.name))
            .replace("{{state}}", state_text(j.state))
            .replace("{{message}}", &esc(&j.message))
            .replace("{{downloads}}", &format!("<ul>{downloads}</ul>"))
            .replace("{{result}}", &esc(&result)),
    )
}

/// `GET /jobs`: the job list, newest first.
pub(crate) async fn list(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Vec<JobInfo>>, ApiError> {
    with(s, h, |c, who| {
        requeue_lost(c, &who.organization)?;
        c.prepare(&format!(
            "SELECT {JOB_COLUMNS} FROM jobs WHERE organization = ?1 ORDER BY seq DESC"
        ))
        .map_err(internal)?
        .query_map(params![who.organization], job_row)
        .map_err(internal)?
        .map(|j| j.map(|j| shown(&who, j)))
        .collect::<Result<Vec<_>, _>>()
        .map(axum::Json)
        .map_err(internal)
    })
    .await
}

/// Job `j` as `who` sees it. Guests look at the jobs, but the address a result goes to can
/// hold a key of whoever waits for it.
fn shown(who: &Caller, j: JobInfo) -> JobInfo {
    JobInfo {
        callback: j.callback.filter(|_| may_work(who).is_ok()),
        ..j
    }
}

/// `GET /jobs/{id}`: the job's status (ECS-045).
pub(crate) async fn get_job(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<axum::Json<JobInfo>, ApiError> {
    with(s, h, move |c, who| {
        job(c, Some(&who.organization), &id).map(|j| axum::Json(shown(&who, j)))
    })
    .await
}

/// `POST /jobs/{id}?to=highestPriority` (ECS-044): a queued job to the head of the queue.
pub(crate) async fn prioritise(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    Query(q): Query<BTreeMap<String, String>>,
) -> Result<axum::Json<JobInfo>, ApiError> {
    with(s, h, move |c, who| {
        may_work(&who)?;
        let (priority, seq) = match q.get("to").map(String::as_str) {
            Some(TO_HEAD) => (Priority::Highest, "(SELECT MIN(seq) - 1 FROM jobs)"),
            // After every job queued so far, so below the highest ones already there.
            Some(TO_NEXT_HIGHEST) => (Priority::Highest, "(SELECT MAX(seq) + 1 FROM jobs)"),
            Some(TO_END) => (Priority::Low, "(SELECT MAX(seq) + 1 FROM jobs)"),
            _ => {
                return Err(bad(format!(
                    "Give ?to={TO_HEAD}, ?to={TO_NEXT_HIGHEST} or ?to={TO_END}"
                )));
            }
        };
        let j = job(c, Some(&who.organization), &id)?;
        if j.state != JobState::Queued {
            return Err(ApiError(
                StatusCode::CONFLICT,
                format!("Job {id} is no longer queued"),
            ));
        }
        c.execute(
            &format!("UPDATE jobs SET priority = ?1, seq = {seq} WHERE id = ?2"),
            params![priority.key(), id],
        )
        .map_err(internal)?;
        job(c, Some(&who.organization), &id).map(axum::Json)
    })
    .await
}

/// `DELETE /jobs/{id}` (ECS-044): removes a queued job; a running one stays.
pub(crate) async fn remove(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<StatusCode, ApiError> {
    with(s, h, move |c, who| {
        may_work(&who)?;
        let j = job(c, Some(&who.organization), &id)?;
        if j.state == JobState::Running {
            return Err(ApiError(
                StatusCode::CONFLICT,
                format!("Job {id} is running and cannot be removed"),
            ));
        }
        c.execute("DELETE FROM jobs WHERE id = ?1", params![id])
            .map_err(internal)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `GET /jobs/{id}/downloads` (ECS-047).
pub(crate) async fn downloads(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<axum::Json<Vec<Download>>, ApiError> {
    with(s, h, move |c, who| {
        job(c, Some(&who.organization), &id).map(|j| axum::Json(j.downloads))
    })
    .await
}

/// `GET /jobs/{id}/downloads/{n}` (ECS-047): the file, from the job's folder; the job's id is
/// the key to it, so the links work in a browser.
pub(crate) async fn download_file(
    State(s): State<AppState>,
    UrlPath((id, n)): UrlPath<(String, usize)>,
) -> Result<Response, ApiError> {
    let results = s.results.clone();
    let (path, name) = anonymous(s, move |c| {
        let (org, folder, downloads): (String, Option<String>, String) = c
            .query_row(
                "SELECT organization, folder, downloads FROM jobs WHERE id = ?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(internal)?
            .ok_or_else(|| not_found(format!("There is no job {id}")))?;
        let list: Vec<String> = serde_json::from_str(&downloads).map_err(internal)?;
        let entry = list
            .get(n)
            .ok_or_else(|| not_found(format!("Job {id} has no download {n}")))?;
        let folder = folder.ok_or_else(|| not_found("The job kept no folder".into()))?;
        // The entry may name another place as well, by itself or through a link.
        let path = result_folder(c, &org, &results, &folder)
            .map_err(internal)?
            .and_then(|f| Some((f.join(entry).canonicalize().ok()?, f)))
            .filter(|(p, f)| p.starts_with(f) && p.is_file())
            .map(|(p, _)| p)
            .ok_or_else(|| not_found(format!("Job {id} has no file for download {n}")))?;
        let name = path
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_default();
        Ok((path, name))
    })
    .await?;
    let file = std::fs::File::open(&path).map_err(internal)?;
    let size = file.metadata().map_err(internal)?.len();
    Ok(crate::storage::send_blob(file, size, &name, false))
}

/// `POST /jobs/workers/{id}/take`: the worker's next job (ECS-037), or null when it has no
/// free slot or nothing it may run is queued. The request is also the worker's sign of life.
pub(crate) async fn take(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(worker): UrlPath<String>,
) -> Result<axum::Json<Option<JobOrder>>, ApiError> {
    with(s, h, move |c, who| {
        let org = who.organization;
        requeue_lost(c, &org)?;
        let defs: Vec<JobDefinitionInfo> = definitions(c, &org, &worker)?
            .into_iter()
            .filter(|d| d.error.is_none())
            .collect();
        let files: Vec<String> = defs.iter().map(|d| d.file.clone()).collect();
        c.execute(
            "UPDATE job_workers SET last_seen = ?1 WHERE id = ?2",
            params![now(), worker],
        )
        .map_err(internal)?;
        let info = worker_info(c, &org, &worker)?;
        if info.running >= info.slots {
            return Ok(axum::Json(None));
        }
        let queue: Vec<Queued> = c
            .prepare(
                "SELECT id, definition, priority, seq, worker_mutex, global_mutex FROM jobs
                 WHERE organization = ?1 AND state = 'queued'",
            )
            .map_err(internal)?
            .query_map(params![org], |r| {
                Ok(Queued {
                    id: r.get(0)?,
                    definition: r.get(1)?,
                    priority: Priority::of(Some(&r.get::<_, String>(2)?)),
                    seq: r.get(3)?,
                    worker_mutex: r.get(4)?,
                    global_mutex: r.get(5)?,
                })
            })
            .map_err(internal)?
            .collect::<Result<_, _>>()
            .map_err(internal)?;
        let running: Vec<Running> = c
            .prepare(
                "SELECT worker, worker_mutex, global_mutex FROM jobs
                 WHERE organization = ?1 AND state = 'running'",
            )
            .map_err(internal)?
            .query_map(params![org], |r| {
                Ok(Running {
                    worker: r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                    worker_mutex: r.get(1)?,
                    global_mutex: r.get(2)?,
                })
            })
            .map_err(internal)?
            .collect::<Result<_, _>>()
            .map_err(internal)?;
        let Some(next) = cj::next_job(&queue, &running, &worker, &files) else {
            return Ok(axum::Json(None));
        };
        // The worker reports the evaluated name with the result; until then a name that is a
        // formula says nothing, and the file's does.
        let name = defs.iter().find(|d| d.file == next.definition).map(|d| {
            if d.name.starts_with('=') {
                &d.file
            } else {
                &d.name
            }
        });
        c.execute(
            "UPDATE jobs SET state = 'running', worker = ?1, started_ms = ?2,
             name = COALESCE(?4 || suffix, name) WHERE id = ?3",
            params![worker, now_ms(), next.id, name],
        )
        .map_err(internal)?;
        let (definition, file, suffix, params_text, json): (
            String,
            Option<String>,
            String,
            String,
            Option<String>,
        ) = c
            .query_row(
                "SELECT definition, file, suffix, params, json FROM jobs WHERE id = ?1",
                params![next.id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .map_err(internal)?;
        Ok(axum::Json(Some(JobOrder {
            id: next.id.clone(),
            definition,
            file,
            suffix,
            params: serde_json::from_str(&params_text).unwrap_or_default(),
            json,
        })))
    })
    .await
}

/// The job `id` that worker `worker` of `org` runs; a conflict otherwise.
fn running_on(c: &Connection, org: &str, worker: &str, id: &str) -> Result<JobInfo, ApiError> {
    let current = job(c, Some(org), id)?;
    if current.state != JobState::Running || current.worker.as_deref() != Some(worker) {
        return Err(ApiError(
            StatusCode::CONFLICT,
            format!("Job {id} is not running on worker {worker}"),
        ));
    }
    Ok(current)
}

fn store_progress(c: &Connection, id: &str, p: &JobProgress) -> Result<(), ApiError> {
    c.execute(
        "UPDATE jobs SET message = ?1, result = ?2, downloads = ?3 WHERE id = ?4",
        params![
            p.message,
            serde_json::to_string(&p.result).map_err(internal)?,
            serde_json::to_string(&p.downloads).map_err(internal)?,
            id
        ],
    )
    .map_err(internal)?;
    Ok(())
}

/// `POST /jobs/workers/{id}/progress/{job}` (ECU-086): a running job's message, result data
/// and downloads so far.
pub(crate) async fn progress(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((worker, id)): UrlPath<(String, String)>,
    axum::Json(p): axum::Json<JobProgress>,
) -> Result<StatusCode, ApiError> {
    with(s, h, move |c, who| {
        running_on(c, &who.organization, &worker, &id)?;
        store_progress(c, &id, &p)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `POST /jobs/workers/{id}/finish/{job}`: the worker's report of a job it ran. The log ends
/// with how long the results are kept (ECA-063); a callback the request gave is called with
/// the job's status (ECS-046).
pub(crate) async fn finish(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((worker, id)): UrlPath<(String, String)>,
    axum::Json(f): axum::Json<JobFinished>,
) -> Result<axum::Json<JobInfo>, ApiError> {
    let days = s.cleanup_days;
    let callback = std::sync::Arc::clone(&s.callback);
    let callbacks = s.callbacks.clone();
    let mails = s.mail.clone();
    let results = s.results.clone();
    let j = with(s, h, move |c, who| {
        let current = running_on(c, &who.organization, &worker, &id)?;
        // ECC-041: a job stopped while it ran starts again from its first step.
        let stopped: bool = c
            .query_row(
                "SELECT stop_requested FROM jobs WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .map_err(internal)?;
        let cancelled = cancelled(c, &id)?;
        if stopped && !cancelled {
            requeue(c, &id)?;
            log(
                c,
                Some(&who.organization),
                "warning",
                &format!("Job {} was stopped and is queued again", current.name),
            );
            return job(c, Some(&who.organization), &id).map(|j| (j, false));
        }
        // One that was done before it could be stopped is done.
        let state = if f.ok {
            JobState::Succeeded
        } else if cancelled {
            JobState::Cancelled
        } else {
            JobState::Failed
        };
        log(
            c,
            Some(&who.organization),
            match state {
                JobState::Succeeded => "info",
                JobState::Cancelled => "warning",
                _ => "error",
            },
            &format!("Job {} {}", f.name, state_text(state)),
        );
        if let Some(folder) = &f.folder
            && result_folder(c, &who.organization, &results, folder)
                .map_err(internal)?
                .is_none()
        {
            self::log(
                c,
                Some(&who.organization),
                "warning",
                &format!(
                    "{folder} is outside the organization's result folders (--results): job {} offers no downloads and its results are not cleaned up",
                    f.name
                ),
            );
        }
        let mut log = f.log;
        log.push(format!("Results are kept for {days} day(s)"));
        // ECS-038, ECA-031: the definition's recipients get the template of the outcome.
        let recipients = find_definition(c, Some(&who.organization), &current.definition)
            .map(|(_, d)| if f.ok { d.success_mail } else { d.failed_mail })
            .unwrap_or_default();
        let wanted = match state {
            JobState::Succeeded => mails.on_success,
            // Who cancelled it knows.
            JobState::Cancelled => false,
            _ => mails.on_failure,
        };
        if wanted && !recipients.is_empty() {
            let (subject, body) = if f.ok {
                (&mails.success_subject, &mails.success_body)
            } else {
                (&mails.failure_subject, &mails.failure_body)
            };
            let state = state_text(state);
            let folder = f.folder.clone().unwrap_or_default();
            let text = log.join("\n");
            crate::markups::queue_mail(
                c,
                &who.organization,
                &mails.from,
                &recipients.join(", "),
                &seized_core::mail::fill(subject, &f.name, state, &folder, &text, false),
                &seized_core::mail::fill(body, &f.name, state, &folder, &text, true),
            )
            .map_err(internal)?;
        }
        store_progress(c, &id, &f.progress)?;
        c.execute(
            "UPDATE jobs SET state = ?1, name = ?2, folder = ?3, log = ?4, finished = ?5,
             finished_ms = ?6 WHERE id = ?7",
            params![
                state_text(state),
                f.name,
                f.folder,
                log.join("\n"),
                now(),
                now_ms(),
                id
            ],
        )
        .map_err(internal)?;
        job(c, Some(&who.organization), &id).map(|j| (j, true))
    })
    .await?;
    let (j, finished) = j;
    // Checked again: the job may have been queued when the server was started with others.
    if finished
        && let Some(href) = j.callback.clone()
        && Origin::of_href(&href).is_some_and(|o| callbacks.contains(&o))
    {
        let body = serde_json::to_vec(&j).map_err(internal)?;
        (callback)(&href, body);
    }
    Ok(axum::Json(j))
}

/// Removes the jobs that finished more than `days` days before `now` (ECC-040): their rows,
/// with their logs, and their result folders below `results`. How many.
pub(crate) fn cleanup(
    c: &Connection,
    results: &[Results],
    days: u32,
    now: i64,
) -> Result<usize, String> {
    let limit = now - i64::from(days) * DAY;
    let old: Vec<(String, String, Option<String>)> = c
        .prepare("SELECT id, organization, folder FROM jobs WHERE finished IS NOT NULL AND finished < ?1")
        .map_err(|e| e.to_string())?
        .query_map(params![limit], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(|e| e.to_string())?
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    for (id, org, folder) in &old {
        let own = match folder {
            Some(f) => result_folder(c, org, results, f).map_err(|e| e.to_string())?,
            None => None,
        };
        if let Some(f) = own
            && f.is_dir()
        {
            std::fs::remove_dir_all(&f).map_err(|e| format!("{}: {e}", f.display()))?;
        }
        c.execute("DELETE FROM jobs WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
    }
    Ok(old.len())
}

/// `POST /jobs/{id}/stop` (ECC-041): a running job is stopped at its next safe point (between
/// two actions) and queued again, to start from its first step.
pub(crate) async fn stop(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<axum::Json<JobInfo>, ApiError> {
    with(s, h, move |c, who| {
        may_work(&who)?;
        let j = job(c, Some(&who.organization), &id)?;
        if j.state != JobState::Running {
            return Err(ApiError(
                StatusCode::CONFLICT,
                format!("Job {id} is not running"),
            ));
        }
        c.execute(
            "UPDATE jobs SET stop_requested = 1 WHERE id = ?1",
            params![id],
        )
        .map_err(internal)?;
        job(c, Some(&who.organization), &id).map(axum::Json)
    })
    .await
}

/// `POST /jobs/{id}/cancel` (ECC-044): ends a queued job at once and a running one at its next
/// safe point; it is not queued again.
pub(crate) async fn cancel(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<axum::Json<JobInfo>, ApiError> {
    with(s, h, move |c, who| {
        may_work(&who)?;
        let j = job(c, Some(&who.organization), &id)?;
        match j.state {
            JobState::Queued => {
                end_cancelled(c, &id)?;
                log(
                    c,
                    Some(&who.organization),
                    "warning",
                    &format!("Job {} cancelled", j.name),
                );
            }
            JobState::Running => {
                c.execute(
                    "UPDATE jobs SET stop_requested = 1, cancelled = 1 WHERE id = ?1",
                    params![id],
                )
                .map_err(internal)?;
            }
            _ => {
                return Err(ApiError(
                    StatusCode::CONFLICT,
                    format!("Job {id} is already over"),
                ));
            }
        }
        job(c, Some(&who.organization), &id).map(axum::Json)
    })
    .await
}

/// The longest free text of a job, in characters.
const MAX_NOTE: usize = 2000;

/// `PUT /jobs/{id}/note` (ECC-044): the free text kept with a job, a JSON string.
pub(crate) async fn set_note(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(note): axum::Json<String>,
) -> Result<axum::Json<JobInfo>, ApiError> {
    with(s, h, move |c, who| {
        may_work(&who)?;
        job(c, Some(&who.organization), &id)?;
        if note.chars().count() > MAX_NOTE {
            return Err(bad(format!("A note has at most {MAX_NOTE} characters")));
        }
        c.execute("UPDATE jobs SET note = ?1 WHERE id = ?2", params![note, id])
            .map_err(internal)?;
        job(c, Some(&who.organization), &id).map(axum::Json)
    })
    .await
}

/// `GET /jobs/{id}/log` (ECC-045): the job's log with the severity of each line.
pub(crate) async fn job_log(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<axum::Json<Vec<seized_core::cloud::JobLogLine>>, ApiError> {
    with(s, h, move |c, who| {
        let j = job(c, Some(&who.organization), &id)?;
        Ok(axum::Json(
            j.log
                .into_iter()
                .map(|text| seized_core::cloud::JobLogLine {
                    severity: cj::line_severity(&text).to_string(),
                    text,
                })
                .collect(),
        ))
    })
    .await
}

/// `GET /jobs/workers/{id}/stops`: the jobs of the worker to stop (ECC-041).
pub(crate) async fn stops(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(worker): UrlPath<String>,
) -> Result<axum::Json<Vec<String>>, ApiError> {
    with(s, h, move |c, who| {
        c.prepare(
            "SELECT id FROM jobs WHERE organization = ?1 AND worker = ?2 AND state = 'running'
             AND stop_requested = 1",
        )
        .map_err(internal)?
        .query_map(params![who.organization, worker], |r| r.get(0))
        .map_err(internal)?
        .collect::<Result<Vec<String>, _>>()
        .map(axum::Json)
        .map_err(internal)
    })
    .await
}

/// `GET /jobs/log`: the job server's log, newest first (ECC-045).
pub(crate) async fn server_log(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Vec<seized_core::cloud::LogLine>>, ApiError> {
    with(s, h, |c, who| {
        c.prepare(
            "SELECT time, severity, text FROM job_log
             WHERE organization IS NULL OR organization = ?1 ORDER BY id DESC LIMIT 5000",
        )
        .map_err(internal)?
        .query_map(params![who.organization], |r| {
            Ok(seized_core::cloud::LogLine {
                time: r.get(0)?,
                severity: r.get(1)?,
                text: r.get(2)?,
            })
        })
        .map_err(internal)?
        .collect::<Result<Vec<_>, _>>()
        .map(axum::Json)
        .map_err(internal)
    })
    .await
}

/// `GET /jobs/definitions`: every worker's definitions with their consistency (ECC-043).
pub(crate) async fn definition_states(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Vec<seized_core::cloud::DefinitionState>>, ApiError> {
    with(s, h, |c, who| {
        let rows: Vec<(String, String, String)> = c
            .prepare(
                "SELECT id, alias, definitions FROM job_workers WHERE organization = ?1
                 ORDER BY alias",
            )
            .map_err(internal)?
            .query_map(params![who.organization], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .map_err(internal)?
            .collect::<Result<_, _>>()
            .map_err(internal)?;
        let mut defs = Vec::new();
        for (id, alias, text) in rows {
            for d in serde_json::from_str::<Vec<JobDefinitionInfo>>(&text).unwrap_or_default() {
                defs.push((id.clone(), alias.clone(), d));
            }
        }
        let reports: Vec<(String, String, Result<String, String>)> = defs
            .iter()
            .map(|(_, alias, d)| {
                (
                    alias.clone(),
                    d.file.clone(),
                    d.error.clone().map_or_else(|| Ok(d.digest.clone()), Err),
                )
            })
            .collect();
        let details: BTreeMap<(String, String), BTreeMap<String, String>> = defs
            .iter()
            .map(|(_, alias, d)| ((alias.clone(), d.file.clone()), d.details.clone()))
            .collect();
        Ok(axum::Json(
            cj::consistency(&reports)
                .into_iter()
                .zip(defs)
                .map(|((_, _, c), (id, alias, d))| {
                    let expected = match &c {
                        cj::Consistency::Differs { reference_worker } => details
                            .get(&(reference_worker.clone(), d.file.clone()))
                            .map(|r| cj::expected(r, &d.details))
                            .unwrap_or_default(),
                        _ => BTreeMap::new(),
                    };
                    let (marker, text) = match c {
                        cj::Consistency::Same => ("same", String::new()),
                        cj::Consistency::Differs { reference_worker } => {
                            ("differs", format!("differs from {reference_worker}"))
                        }
                        cj::Consistency::Error(e) => ("error", e),
                    };
                    seized_core::cloud::DefinitionState {
                        worker: id,
                        alias,
                        file: d.file,
                        marker: marker.to_string(),
                        text,
                        expected,
                        links: d
                            .details
                            .iter()
                            .filter_map(|(k, v)| Some((k.clone(), cj::network_link(v)?)))
                            .collect(),
                        details: d.details,
                    }
                })
                .collect(),
        ))
    })
    .await
}

/// `GET /jobs/settings`: what the job server's pages show of its settings.
pub(crate) async fn settings(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<seized_core::cloud::JobServerSettings>, ApiError> {
    let days = s.cleanup_days;
    with(s, h, move |_, _| {
        Ok(axum::Json(seized_core::cloud::JobServerSettings {
            cleanup_days: days,
        }))
    })
    .await
}
