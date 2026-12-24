//! Markups of viewer versions on the server (T9.15, ADR-0152; spec CLD-078 … CLD-081):
//! red-linings and green-linings stored per version, read marks, the project's notification
//! targets and blocked members, organization-wide text templates, personal defaults, and the
//! mail outbox the operator relays. Every rule is `seized_core::markup`'s; this adds storage
//! and identity.

use std::collections::HashSet;
use std::path::Path;

use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderMap, StatusCode};
use rusqlite::{Connection, OptionalExtension, params};
use seized_core::cloud::Subject;
use seized_core::cloud_access::{self as access, Op, Role, allowed};
use seized_core::cloud_accounts::{Product, ProductRole};
use seized_core::markup::{
    self, DeleteAll, Event, Greenlining, GreenliningEdit, Markups, NewGreenlining, NewRedlining,
    Notifiers, OutboxMail, Redlining, RedliningEdit, Settings, Status, StatusChange, Template,
    TemplateText, Viewer,
};

use crate::accounts::mail;
use crate::storage::{bad, checked, collect, not_found, reach};
use crate::{ApiError, AppState, Caller, forbidden, internal, now, with};

pub(crate) mod attachments;

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS viewer_markups (
    id TEXT PRIMARY KEY, project TEXT NOT NULL, version INTEGER NOT NULL,
    kind TEXT NOT NULL, creator TEXT NOT NULL, body TEXT NOT NULL,
    FOREIGN KEY (project, version) REFERENCES viewer_versions(project, number) ON DELETE CASCADE);
CREATE TABLE IF NOT EXISTS viewer_markup_reads (
    markup TEXT NOT NULL REFERENCES viewer_markups(id) ON DELETE CASCADE,
    account TEXT NOT NULL, PRIMARY KEY (markup, account));
CREATE TABLE IF NOT EXISTS viewer_notifiers (
    project TEXT NOT NULL REFERENCES viewer_projects(id) ON DELETE CASCADE,
    account TEXT REFERENCES accounts(id), team TEXT REFERENCES teams(id));
CREATE TABLE IF NOT EXISTS viewer_blocked (
    project TEXT NOT NULL REFERENCES viewer_projects(id) ON DELETE CASCADE,
    account TEXT NOT NULL REFERENCES accounts(id), PRIMARY KEY (project, account));
CREATE TABLE IF NOT EXISTS markup_templates (
    id TEXT PRIMARY KEY, organization TEXT NOT NULL REFERENCES organizations(id),
    kind TEXT NOT NULL, text TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS markup_settings (
    account TEXT PRIMARY KEY REFERENCES accounts(id), body TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS mail_outbox (
    id INTEGER PRIMARY KEY AUTOINCREMENT, organization TEXT NOT NULL,
    recipient TEXT NOT NULL, subject TEXT NOT NULL, created INTEGER NOT NULL,
    sent INTEGER NOT NULL DEFAULT 0);
";

/// The columns the job mails added to the outbox (T11.57, ADR-0152 amendment): the sender
/// and the HTML body; an outbox of an older data directory gains them.
pub(crate) fn upgrade(c: &Connection) -> Result<(), String> {
    c.execute_batch(attachments::SCHEMA)
        .map_err(|e| e.to_string())?;
    crate::add_columns(
        c,
        "mail_outbox",
        &[
            ("sender", "TEXT NOT NULL DEFAULT ''"),
            ("body", "TEXT NOT NULL DEFAULT ''"),
            // How often the relay refused it, and when it is tried again.
            ("tries", "INTEGER NOT NULL DEFAULT 0"),
            ("later", "INTEGER NOT NULL DEFAULT 0"),
            // 'code' for one that is worth nothing when its code has run out.
            ("kind", "TEXT NOT NULL DEFAULT ''"),
        ],
    )
}

/// Puts a mail into the outbox (ADR-0152): recipients comma-separated.
pub(crate) fn queue_mail(
    c: &Connection,
    org: &str,
    from: &str,
    to: &str,
    subject: &str,
    body: &str,
) -> Result<(), String> {
    c.execute(
        "INSERT INTO mail_outbox (organization, recipient, subject, created, sender, body)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![org, to, subject, crate::now(), from, body],
    )
    .map(drop)
    .map_err(|e| e.to_string())
}

const RED: &str = "red";
const GREEN: &str = "green";

/// A viewer project as the markup routes need it: its item's owner and the caller's
/// permission on it.
struct Project {
    id: String,
    name: String,
    item: String,
    owner: String,
    permission: Option<seized_core::cloud_access::Permission>,
}

impl Project {
    fn viewer<'a>(&self, who: &'a Caller) -> Viewer<'a> {
        Viewer {
            account: &who.account.id,
            role: who.role,
            permission: self.permission,
        }
    }
}

/// Viewer project `id` after checking the caller may open it (CLD-071); `version` must exist
/// when given.
fn project(
    c: &Connection,
    who: &Caller,
    id: &str,
    version: Option<i64>,
) -> Result<Project, ApiError> {
    let (item, name): (String, String) = c
        .query_row(
            "SELECT item, name FROM viewer_projects WHERE id = ?1 AND organization = ?2",
            params![id, who.organization],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(internal)?
        .ok_or_else(|| not_found("No such viewer project"))?;
    let (it, _) = checked(c, who, &item, Op::OpenInViewer).map_err(|e| {
        if e.0 == StatusCode::NOT_FOUND {
            not_found("No such viewer project")
        } else {
            e
        }
    })?;
    if let Some(n) = version {
        let found: Option<i64> = c
            .query_row(
                "SELECT number FROM viewer_versions WHERE project = ?1 AND number = ?2",
                params![id, n],
                |r| r.get(0),
            )
            .optional()
            .map_err(internal)?;
        found.ok_or_else(|| not_found("No such version"))?;
        let newest: i64 = c
            .query_row(
                "SELECT MAX(number) FROM viewer_versions WHERE project = ?1",
                params![id],
                |r| r.get(0),
            )
            .map_err(internal)?;
        if n < newest && !crate::viewer::sees_older(c, who, &item) {
            return Err(not_found("No such version"));
        }
    }
    Ok(Project {
        id: id.to_string(),
        name,
        item,
        owner: it.owner,
        permission: it.permission,
    })
}

fn rows(c: &Connection, project: &str, version: i64, kind: &str) -> Result<Vec<String>, ApiError> {
    let mut q = c
        .prepare(
            "SELECT body FROM viewer_markups WHERE project = ?1 AND version = ?2 AND kind = ?3
             ORDER BY rowid",
        )
        .map_err(internal)?;
    q.query_map(params![project, version, kind], |r| r.get(0))
        .map_err(internal)?
        .collect::<Result<Vec<String>, _>>()
        .map_err(internal)
}

fn parse<T: serde::de::DeserializeOwned>(body: &str) -> Result<T, ApiError> {
    serde_json::from_str(body).map_err(internal)
}

fn redlining(c: &Connection, p: &Project, version: i64, id: &str) -> Result<Redlining, ApiError> {
    let body: String = c
        .query_row(
            "SELECT body FROM viewer_markups WHERE id = ?1 AND project = ?2 AND version = ?3
             AND kind = ?4",
            params![id, p.id, version, RED],
            |r| r.get(0),
        )
        .optional()
        .map_err(internal)?
        .ok_or_else(|| not_found("No such red-lining"))?;
    parse(&body)
}

fn greenlining(
    c: &Connection,
    p: &Project,
    version: i64,
    id: &str,
) -> Result<Greenlining, ApiError> {
    let body: String = c
        .query_row(
            "SELECT body FROM viewer_markups WHERE id = ?1 AND project = ?2 AND version = ?3
             AND kind = ?4",
            params![id, p.id, version, GREEN],
            |r| r.get(0),
        )
        .optional()
        .map_err(internal)?
        .ok_or_else(|| not_found("No such green-lining"))?;
    parse(&body)
}

fn save(c: &Connection, id: &str, body: &impl serde::Serialize) -> Result<(), ApiError> {
    c.execute(
        "UPDATE viewer_markups SET body = ?2 WHERE id = ?1",
        params![id, serde_json::to_string(body).map_err(internal)?],
    )
    .map_err(internal)?;
    Ok(())
}

fn insert(
    c: &Connection,
    p: &Project,
    version: i64,
    kind: &str,
    id: &str,
    creator: &str,
    body: &impl serde::Serialize,
) -> Result<(), ApiError> {
    c.execute(
        "INSERT INTO viewer_markups (id, project, version, kind, creator, body)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            id,
            p.id,
            version,
            kind,
            creator,
            serde_json::to_string(body).map_err(internal)?
        ],
    )
    .map_err(internal)?;
    Ok(())
}

/// The organization's account ids.
fn members(c: &Connection, org: &str) -> Result<HashSet<String>, ApiError> {
    let mut q = c
        .prepare("SELECT id FROM accounts WHERE organization = ?1")
        .map_err(internal)?;
    q.query_map(params![org], |r| r.get(0))
        .map_err(internal)?
        .collect::<Result<_, _>>()
        .map_err(internal)
}

fn readers(c: &Connection, markup: &str) -> Result<Vec<String>, ApiError> {
    let mut q = c
        .prepare("SELECT account FROM viewer_markup_reads WHERE markup = ?1 ORDER BY account")
        .map_err(internal)?;
    q.query_map(params![markup], |r| r.get(0))
        .map_err(internal)?
        .collect::<Result<_, _>>()
        .map_err(internal)
}

/// A red-lining as it is shown: its readers filled in, departed members' names dropped from
/// its history (CLD-078).
fn shown(c: &Connection, mut r: Redlining, alive: &HashSet<String>) -> Result<Redlining, ApiError> {
    r.read_by = readers(c, &r.id)?;
    for e in &mut r.history {
        if !alive.contains(&e.by) {
            e.by.clear();
        }
    }
    Ok(r)
}

/// Whether account `account` (of role `role`) has project item `item` (CLD-080: recipients
/// must already have the project shared).
fn has_project(
    c: &Connection,
    item: &str,
    owner: &str,
    account: &str,
    role: Role,
) -> Result<bool, ApiError> {
    let r = reach(c, item, owner, account)?;
    Ok(allowed(role, &r, Op::OpenInViewer, now()))
}

fn role_of(c: &Connection, org: &str, account: &str) -> Result<Role, ApiError> {
    let there: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM accounts
             WHERE id = ?1 AND organization = ?2 AND state = 'joined'",
            params![account, org],
            |r| r.get(0),
        )
        .map_err(internal)?;
    if there == 0 {
        return Err(bad(format!("There is no member {account}")));
    }
    crate::accounts::role_in(c, account, Product::Viewer)?
        .map(|r| r.access())
        .ok_or_else(|| bad(format!("Member {account} has no role in the web viewer")))
}

/// Checks a red-lining's own recipients and assignee have the project (CLD-080).
fn check_recipients(
    c: &Connection,
    who: &Caller,
    p: &Project,
    accounts: impl IntoIterator<Item = String>,
) -> Result<(), ApiError> {
    for a in accounts {
        let role = role_of(c, &who.organization, &a)?;
        if !has_project(c, &p.item, &p.owner, &a, role)? {
            return Err(bad(format!(
                "Member {a} does not have the project: share it first"
            )));
        }
    }
    Ok(())
}

fn team_size(c: &Connection, team: &str) -> Result<usize, ApiError> {
    c.query_row(
        "SELECT COUNT(*) FROM team_members WHERE team = ?1",
        params![team],
        |r| r.get::<_, i64>(0),
    )
    .map(|n| usize::try_from(n).unwrap_or(usize::MAX))
    .map_err(internal)
}

fn notifiers(c: &Connection, project: &str) -> Result<Notifiers, ApiError> {
    let list = |sql: &str| -> Result<Vec<String>, ApiError> {
        let mut q = c.prepare(sql).map_err(internal)?;
        q.query_map(params![project], |r| r.get(0))
            .map_err(internal)?
            .collect::<Result<_, _>>()
            .map_err(internal)
    };
    Ok(Notifiers {
        accounts: list(
            "SELECT account FROM viewer_notifiers WHERE project = ?1 AND account IS NOT NULL
             ORDER BY account",
        )?,
        teams: list(
            "SELECT team FROM viewer_notifiers WHERE project = ?1 AND team IS NOT NULL
             ORDER BY team",
        )?,
        blocked: list("SELECT account FROM viewer_blocked WHERE project = ?1 ORDER BY account")?,
    })
}

/// The project-level recipients of a Review mail (CLD-080): the target members and the
/// members of target teams of at most 100, blocked members left out.
fn project_recipients(c: &Connection, project: &str) -> Result<Vec<String>, ApiError> {
    let n = notifiers(c, project)?;
    let mut out = n.accounts.clone();
    for team in &n.teams {
        if !markup::team_may_be_notified(team_size(c, team)?) {
            continue;
        }
        let mut q = c
            .prepare("SELECT account FROM team_members WHERE team = ?1 ORDER BY account")
            .map_err(internal)?;
        let ids: Vec<String> = q
            .query_map(params![team], |r| r.get(0))
            .map_err(internal)?
            .collect::<Result<_, _>>()
            .map_err(internal)?;
        out.extend(ids);
    }
    out.retain(|a| !n.blocked.contains(a));
    Ok(out)
}

/// Puts `r`'s mails for entering `to` into the outbox (CLD-079, CLD-080; ADR-0152).
fn queue_mails(
    c: &Connection,
    who: &Caller,
    p: &Project,
    version: i64,
    r: &Redlining,
    to: Status,
    url: &str,
) -> Result<(), ApiError> {
    let notify = if to == Status::Review {
        project_recipients(c, &p.id)?
    } else {
        Vec::new()
    };
    let link = format!(
        "{url}/viewer/#item={}&version={version}&redlining={}",
        p.item, r.id
    );
    for account in markup::recipients(r, to, &who.account.id, &p.owner, &notify) {
        let member: Option<(String, Option<String>)> = c
            .query_row(
                "SELECT email, identity FROM accounts
                 WHERE id = ?1 AND organization = ?2 AND state = 'joined'",
                params![account, who.organization],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(internal)?;
        // A member who left gets no mail, nor one who may not see the red-lining: the project is
        // no longer shared with them, or only to view (CLD-078).
        let role = crate::accounts::role_in(c, account, Product::Viewer)?.map(|r| r.access());
        let (Some((email, identity)), Some(role)) = (member, role) else {
            continue;
        };
        let reach = reach(c, &p.item, &p.owner, account)?;
        let v = Viewer {
            account,
            role,
            permission: access::effective(role, &reach, now()),
        };
        if !allowed(role, &reach, Op::OpenInViewer, now()) || !markup::sees_redlining(&v, r) {
            continue;
        }
        let language = match identity {
            Some(i) => crate::accounts::identity::language(c, &i)?,
            None => String::new(),
        };
        let (subject, body) = mail::Text::Redlining {
            person: &who.account.name,
            project: &p.name,
            description: &r.description,
            status: to,
            comment: r.history.last().map_or("", |e| e.comment.as_str()),
            link: &link,
        }
        .compose(&language);
        queue_mail(c, &who.organization, "", &email, &subject, &body).map_err(internal)?;
    }
    Ok(())
}

fn settings_of(c: &Connection, account: &str) -> Result<Settings, ApiError> {
    c.query_row(
        "SELECT body FROM markup_settings WHERE account = ?1",
        params![account],
        |r| r.get::<_, String>(0),
    )
    .optional()
    .map_err(internal)?
    .map_or_else(|| Ok(Settings::default()), |b| parse(&b))
}

type Version = UrlPath<(String, i64)>;
type One = UrlPath<(String, i64, String)>;

/// `GET …/versions/{n}/markups`: the version's markups the caller sees (CLD-078, CLD-081).
pub(crate) async fn list(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((id, n)): Version,
) -> Result<axum::Json<Markups>, ApiError> {
    with(s, h, move |c, who| {
        let p = project(c, &who, &id, Some(n))?;
        let v = p.viewer(&who);
        let alive = members(c, &who.organization)?;
        let mut out = Markups::default();
        for b in rows(c, &p.id, n, RED)? {
            let r: Redlining = parse(&b)?;
            if markup::sees_redlining(&v, &r) {
                out.redlinings.push(shown(c, r, &alive)?);
            }
        }
        for b in rows(c, &p.id, n, GREEN)? {
            let g: Greenlining = parse(&b)?;
            if markup::sees_greenlining(&v, &g) {
                out.greenlinings.push(g);
            }
        }
        Ok(axum::Json(out))
    })
    .await
}

/// `POST …/versions/{n}/redlinings`: a new red-lining in Draft (CLD-078).
pub(crate) async fn create_redlining(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((id, n)): Version,
    axum::Json(new): axum::Json<NewRedlining>,
) -> Result<(StatusCode, axum::Json<Redlining>), ApiError> {
    with(s, h, move |c, who| {
        let p = project(c, &who, &id, Some(n))?;
        if let Some(problem) = markup::problems(&new.description, &new.elements) {
            return Err(bad(problem));
        }
        check_recipients(c, &who, &p, new.notify.iter().chain(&new.assignee).cloned())?;
        let me = who.account.id.clone();
        let r = Redlining {
            id: uuid::Uuid::new_v4().to_string(),
            creator: me.clone(),
            description: new.description,
            status: Status::Draft,
            elements: new.elements,
            history: vec![Event {
                at: now(),
                by: me.clone(),
                status: Status::Draft,
                comment: String::new(),
            }],
            read_by: Vec::new(),
            assignee: new.assignee,
            notify: new.notify,
        };
        attachments::check(c, &r)?;
        insert(c, &p, n, RED, &r.id, &me, &r)?;
        // The creator has read their own.
        c.execute(
            "INSERT OR IGNORE INTO viewer_markup_reads (markup, account) VALUES (?1, ?2)",
            params![r.id, me],
        )
        .map_err(internal)?;
        let alive = members(c, &who.organization)?;
        Ok((StatusCode::CREATED, axum::Json(shown(c, r, &alive)?)))
    })
    .await
}

/// `PUT …/redlinings/{mid}`: its description, elements, assignee or recipients; its creator,
/// in Draft (CLD-078, CLD-080).
pub(crate) async fn edit_redlining(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((id, n, mid)): One,
    axum::Json(e): axum::Json<RedliningEdit>,
) -> Result<axum::Json<Redlining>, ApiError> {
    let dir = s.dir.clone();
    with(s, h, move |c, who| {
        let p = project(c, &who, &id, Some(n))?;
        let mut r = redlining(c, &p, n, &mid)?;
        let v = p.viewer(&who);
        if !markup::sees_redlining(&v, &r) {
            return Err(not_found("No such red-lining"));
        }
        if !markup::may_edit(&v, &r) {
            return Err(forbidden(
                "change this red-lining: only its creator, in Draft",
            ));
        }
        if let Some(d) = e.description {
            r.description = d;
        }
        if let Some(el) = e.elements {
            r.elements = el;
        }
        if let Some(a) = e.assignee {
            r.assignee = a;
        }
        if let Some(list) = e.notify {
            r.notify = list;
        }
        if let Some(problem) = markup::problems(&r.description, &r.elements) {
            return Err(bad(problem));
        }
        check_recipients(c, &who, &p, r.notify.iter().chain(&r.assignee).cloned())?;
        attachments::check(c, &r)?;
        save(c, &r.id, &r)?;
        attachments::tidy(c, &dir, &r)?;
        let alive = members(c, &who.organization)?;
        Ok(axum::Json(shown(c, r, &alive)?))
    })
    .await
}

/// `POST …/redlinings/{mid}/status`: a new status with its comment, mails queued (CLD-079).
pub(crate) async fn set_status(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((id, n, mid)): One,
    axum::Json(change): axum::Json<StatusChange>,
) -> Result<axum::Json<Redlining>, ApiError> {
    let url = s.url.clone();
    with(s, h, move |c, who| {
        let p = project(c, &who, &id, Some(n))?;
        let mut r = redlining(c, &p, n, &mid)?;
        let v = p.viewer(&who);
        if !markup::may_set_status(&v, &r) {
            return Err(not_found("No such red-lining"));
        }
        if change.comment.chars().count() > markup::MAX_TEXT {
            return Err(bad("The comment is too long"));
        }
        if change.status == r.status {
            return Err(bad(format!("It is {} already", r.status.label())));
        }
        r.status = change.status;
        r.history.push(Event {
            at: now(),
            by: who.account.id.clone(),
            status: change.status,
            comment: change.comment,
        });
        save(c, &r.id, &r)?;
        queue_mails(c, &who, &p, n, &r, change.status, &url)?;
        let alive = members(c, &who.organization)?;
        Ok(axum::Json(shown(c, r, &alive)?))
    })
    .await
}

#[derive(Debug, serde::Deserialize)]
pub(crate) struct Read {
    read: bool,
}

/// `POST …/redlinings/{mid}/read`: marks it read or unread for the caller (CLD-078).
pub(crate) async fn mark_read(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((id, n, mid)): One,
    axum::Json(read): axum::Json<Read>,
) -> Result<StatusCode, ApiError> {
    with(s, h, move |c, who| {
        let p = project(c, &who, &id, Some(n))?;
        let r = redlining(c, &p, n, &mid)?;
        if !markup::sees_redlining(&p.viewer(&who), &r) {
            return Err(not_found("No such red-lining"));
        }
        let sql = if read.read {
            "INSERT OR IGNORE INTO viewer_markup_reads (markup, account) VALUES (?1, ?2)"
        } else {
            "DELETE FROM viewer_markup_reads WHERE markup = ?1 AND account = ?2"
        };
        c.execute(sql, params![mid, who.account.id])
            .map_err(internal)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `POST …/versions/{n}/read`: every red-lining the caller sees marked read (CLD-078).
pub(crate) async fn mark_all_read(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((id, n)): Version,
) -> Result<StatusCode, ApiError> {
    with(s, h, move |c, who| {
        let p = project(c, &who, &id, Some(n))?;
        let v = p.viewer(&who);
        for b in rows(c, &p.id, n, RED)? {
            let r: Redlining = parse(&b)?;
            if markup::sees_redlining(&v, &r) {
                c.execute(
                    "INSERT OR IGNORE INTO viewer_markup_reads (markup, account) VALUES (?1, ?2)",
                    params![r.id, who.account.id],
                )
                .map_err(internal)?;
            }
        }
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `DELETE …/redlinings/{mid}`: its creator, in Draft (CLD-078).
pub(crate) async fn delete_redlining(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((id, n, mid)): One,
) -> Result<StatusCode, ApiError> {
    let dir = s.dir.clone();
    with(s, h, move |c, who| {
        let p = project(c, &who, &id, Some(n))?;
        let r = redlining(c, &p, n, &mid)?;
        let v = p.viewer(&who);
        if !markup::sees_redlining(&v, &r) {
            return Err(not_found("No such red-lining"));
        }
        if !markup::may_delete_redlining(&v, &r) {
            return Err(forbidden(
                "delete this red-lining: only its creator, in Draft",
            ));
        }
        let files = attachments::files(c, "m.id = ?1", &[&mid])?;
        c.execute("DELETE FROM viewer_markups WHERE id = ?1", params![mid])
            .map_err(internal)?;
        files.iter().try_for_each(|sha| collect(c, &dir, sha))?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `POST …/versions/{n}/greenlinings`: a new green-lining (CLD-081), private by the creator's
/// default unless given.
pub(crate) async fn create_greenlining(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((id, n)): Version,
    axum::Json(new): axum::Json<NewGreenlining>,
) -> Result<(StatusCode, axum::Json<Greenlining>), ApiError> {
    with(s, h, move |c, who| {
        let p = project(c, &who, &id, Some(n))?;
        if let Some(problem) = markup::problems("", &new.elements) {
            return Err(bad(problem));
        }
        let me = who.account.id.clone();
        let private = match new.private {
            Some(p) => p,
            None => settings_of(c, &me)?.green_private,
        };
        let t = now();
        let g = Greenlining {
            id: uuid::Uuid::new_v4().to_string(),
            creator: me.clone(),
            created: t,
            editor: me.clone(),
            modified: t,
            private,
            elements: new.elements,
        };
        insert(c, &p, n, GREEN, &g.id, &me, &g)?;
        Ok((StatusCode::CREATED, axum::Json(g)))
    })
    .await
}

/// `PUT …/greenlinings/{mid}`: its visibility or elements (CLD-081).
pub(crate) async fn edit_greenlining(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((id, n, mid)): One,
    axum::Json(e): axum::Json<GreenliningEdit>,
) -> Result<axum::Json<Greenlining>, ApiError> {
    with(s, h, move |c, who| {
        let p = project(c, &who, &id, Some(n))?;
        let mut g = greenlining(c, &p, n, &mid)?;
        let v = p.viewer(&who);
        if !markup::sees_greenlining(&v, &g) {
            return Err(not_found("No such green-lining"));
        }
        if !markup::may_edit_greenlining(&v, &g) {
            return Err(forbidden("change this green-lining"));
        }
        // Only the creator turns it private or public.
        if let Some(private) = e.private {
            if g.creator != who.account.id && private != g.private {
                return Err(forbidden("change another member's green-lining visibility"));
            }
            g.private = private;
        }
        if let Some(el) = e.elements {
            g.elements = el;
        }
        if let Some(problem) = markup::problems("", &g.elements) {
            return Err(bad(problem));
        }
        g.editor = who.account.id.clone();
        g.modified = now();
        save(c, &g.id, &g)?;
        Ok(axum::Json(g))
    })
    .await
}

/// `DELETE …/greenlinings/{mid}`: its creator (CLD-081).
pub(crate) async fn delete_greenlining(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((id, n, mid)): One,
) -> Result<StatusCode, ApiError> {
    with(s, h, move |c, who| {
        let p = project(c, &who, &id, Some(n))?;
        let g = greenlining(c, &p, n, &mid)?;
        let v = p.viewer(&who);
        if !markup::sees_greenlining(&v, &g) {
            return Err(not_found("No such green-lining"));
        }
        if !markup::may_delete_greenlining(&v, &g) {
            return Err(forbidden("delete another member's green-lining"));
        }
        c.execute("DELETE FROM viewer_markups WHERE id = ?1", params![mid])
            .map_err(internal)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `POST …/versions/{n}/delete-markups`: every red-lining and/or green-lining of the version;
/// administrators (CLD-078, CLD-081). Answers how many went.
pub(crate) async fn delete_all(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((id, n)): Version,
    axum::Json(what): axum::Json<DeleteAll>,
) -> Result<axum::Json<usize>, ApiError> {
    let dir = s.dir.clone();
    with(s, h, move |c, who| {
        let p = project(c, &who, &id, Some(n))?;
        if !markup::may_delete_all(&p.viewer(&who)) {
            return Err(forbidden("delete all markups"));
        }
        let files = if what.redlinings {
            attachments::files(c, "m.project = ?1 AND m.version = ?2", &[&p.id, &n])?
        } else {
            Vec::new()
        };
        let mut gone = 0;
        for (on, kind) in [(what.redlinings, RED), (what.greenlinings, GREEN)] {
            if on {
                gone += c
                    .execute(
                        "DELETE FROM viewer_markups WHERE project = ?1 AND version = ?2
                         AND kind = ?3",
                        params![p.id, n, kind],
                    )
                    .map_err(internal)?;
            }
        }
        files.iter().try_for_each(|sha| collect(c, &dir, sha))?;
        Ok(axum::Json(gone))
    })
    .await
}

/// `GET /viewer/projects/{id}/notifiers` (CLD-080).
pub(crate) async fn get_notifiers(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<axum::Json<Notifiers>, ApiError> {
    with(s, h, move |c, who| {
        let p = project(c, &who, &id, None)?;
        notifiers(c, &p.id).map(axum::Json)
    })
    .await
}

/// `POST /viewer/projects/{id}/notifiers`: adds a member or team as a target (CLD-080). Needs
/// Share on the project; the target must have the project, a team at most 100 members.
pub(crate) async fn add_notifier(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(target): axum::Json<Subject>,
) -> Result<axum::Json<Notifiers>, ApiError> {
    with(s, h, move |c, who| {
        let p = project(c, &who, &id, None)?;
        checked(c, &who, &p.item, Op::Share)?;
        match &target {
            Subject::Account(a) => {
                check_recipients(c, &who, &p, [a.clone()])?;
                c.execute(
                    "INSERT INTO viewer_notifiers (project, account)
                     SELECT ?1, ?2 WHERE NOT EXISTS
                     (SELECT 1 FROM viewer_notifiers WHERE project = ?1 AND account = ?2)",
                    params![p.id, a],
                )
                .map_err(internal)?;
            }
            Subject::Team(t) => {
                let ours: Option<String> = c
                    .query_row(
                        "SELECT id FROM teams WHERE id = ?1 AND organization = ?2",
                        params![t, who.organization],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(internal)?;
                ours.ok_or_else(|| bad(format!("There is no team {t}")))?;
                if !markup::team_may_be_notified(team_size(c, t)?) {
                    return Err(bad(format!(
                        "A team of more than {} members cannot be notified",
                        markup::MAX_TEAM_TARGET
                    )));
                }
                let shared: bool = c
                    .query_row(
                        "SELECT EXISTS (SELECT 1 FROM grants WHERE item = ?1 AND team = ?2)",
                        params![p.item, t],
                        |r| r.get(0),
                    )
                    .map_err(internal)?;
                if !shared {
                    return Err(bad("The team does not have the project: share it first"));
                }
                c.execute(
                    "INSERT INTO viewer_notifiers (project, team)
                     SELECT ?1, ?2 WHERE NOT EXISTS
                     (SELECT 1 FROM viewer_notifiers WHERE project = ?1 AND team = ?2)",
                    params![p.id, t],
                )
                .map_err(internal)?;
            }
        }
        notifiers(c, &p.id).map(axum::Json)
    })
    .await
}

/// `POST /viewer/projects/{id}/notifiers/remove`: removes a target; needs Share.
pub(crate) async fn remove_notifier(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(target): axum::Json<Subject>,
) -> Result<axum::Json<Notifiers>, ApiError> {
    with(s, h, move |c, who| {
        let p = project(c, &who, &id, None)?;
        checked(c, &who, &p.item, Op::Share)?;
        let (sql, value) = match &target {
            Subject::Account(a) => (
                "DELETE FROM viewer_notifiers WHERE project = ?1 AND account = ?2",
                a,
            ),
            Subject::Team(t) => (
                "DELETE FROM viewer_notifiers WHERE project = ?1 AND team = ?2",
                t,
            ),
        };
        c.execute(sql, params![p.id, value]).map_err(internal)?;
        notifiers(c, &p.id).map(axum::Json)
    })
    .await
}

/// `POST /viewer/projects/{id}/block`: the caller blocks the project's notifications for
/// themselves (CLD-080).
pub(crate) async fn block(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<axum::Json<Notifiers>, ApiError> {
    with(s, h, move |c, who| {
        let p = project(c, &who, &id, None)?;
        if !markup::may_block(who.role) {
            return Err(forbidden("block notifications"));
        }
        c.execute(
            "INSERT OR IGNORE INTO viewer_blocked (project, account) VALUES (?1, ?2)",
            params![p.id, who.account.id],
        )
        .map_err(internal)?;
        notifiers(c, &p.id).map(axum::Json)
    })
    .await
}

/// `POST /viewer/projects/{id}/unblock/{account}`: the project's owner or an administrator
/// unblocks a member (CLD-080).
pub(crate) async fn unblock(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((id, account)): UrlPath<(String, String)>,
) -> Result<axum::Json<Notifiers>, ApiError> {
    with(s, h, move |c, who| {
        let p = project(c, &who, &id, None)?;
        if !markup::may_unblock(who.role, p.owner == who.account.id) {
            return Err(forbidden(
                "unblock members: only the project's owner or an administrator",
            ));
        }
        c.execute(
            "DELETE FROM viewer_blocked WHERE project = ?1 AND account = ?2",
            params![p.id, account],
        )
        .map_err(internal)?;
        notifiers(c, &p.id).map(axum::Json)
    })
    .await
}

fn kind_text(k: markup::TemplateKind) -> &'static str {
    match k {
        markup::TemplateKind::Description => "description",
        markup::TemplateKind::Comment => "comment",
    }
}

fn templates(c: &Connection, org: &str) -> Result<Vec<Template>, ApiError> {
    let mut q = c
        .prepare(
            "SELECT id, kind, text FROM markup_templates WHERE organization = ?1 ORDER BY text",
        )
        .map_err(internal)?;
    q.query_map(params![org], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
        ))
    })
    .map_err(internal)?
    .map(|row| {
        let (id, kind, text) = row.map_err(internal)?;
        let kind = if kind == "comment" {
            markup::TemplateKind::Comment
        } else {
            markup::TemplateKind::Description
        };
        Ok(Template { id, kind, text })
    })
    .collect()
}

fn check_template(who: &Caller, t: &TemplateText) -> Result<(), ApiError> {
    if who.role == Role::Guest {
        return Err(forbidden("edit text templates"));
    }
    let n = t.text.trim().chars().count();
    if n == 0 || n > markup::MAX_TEXT {
        return Err(bad("A template holds 1 to 4000 characters"));
    }
    Ok(())
}

/// `GET /viewer/templates`: the organization's text templates (CLD-080).
pub(crate) async fn list_templates(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Vec<Template>>, ApiError> {
    with(s, h, |c, who| {
        templates(c, &who.organization).map(axum::Json)
    })
    .await
}

/// `POST /viewer/templates` (CLD-080).
pub(crate) async fn create_template(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(t): axum::Json<TemplateText>,
) -> Result<(StatusCode, axum::Json<Template>), ApiError> {
    with(s, h, move |c, who| {
        check_template(&who, &t)?;
        let id = uuid::Uuid::new_v4().to_string();
        c.execute(
            "INSERT INTO markup_templates (id, organization, kind, text) VALUES (?1, ?2, ?3, ?4)",
            params![id, who.organization, kind_text(t.kind), t.text],
        )
        .map_err(internal)?;
        Ok((
            StatusCode::CREATED,
            axum::Json(Template {
                id,
                kind: t.kind,
                text: t.text,
            }),
        ))
    })
    .await
}

/// `PUT /viewer/templates/{id}` (CLD-080).
pub(crate) async fn edit_template(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(t): axum::Json<TemplateText>,
) -> Result<axum::Json<Template>, ApiError> {
    with(s, h, move |c, who| {
        check_template(&who, &t)?;
        let n = c
            .execute(
                "UPDATE markup_templates SET kind = ?3, text = ?4 WHERE id = ?1
                 AND organization = ?2",
                params![id, who.organization, kind_text(t.kind), t.text],
            )
            .map_err(internal)?;
        if n == 0 {
            return Err(not_found("No such template"));
        }
        Ok(axum::Json(Template {
            id,
            kind: t.kind,
            text: t.text,
        }))
    })
    .await
}

/// `DELETE /viewer/templates/{id}` (CLD-080).
pub(crate) async fn delete_template(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<StatusCode, ApiError> {
    with(s, h, move |c, who| {
        if who.role == Role::Guest {
            return Err(forbidden("edit text templates"));
        }
        let n = c
            .execute(
                "DELETE FROM markup_templates WHERE id = ?1 AND organization = ?2",
                params![id, who.organization],
            )
            .map_err(internal)?;
        if n == 0 {
            return Err(not_found("No such template"));
        }
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `GET /viewer/settings`: the caller's markup defaults (CLD-080, CLD-081).
pub(crate) async fn get_settings(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Settings>, ApiError> {
    with(s, h, |c, who| {
        settings_of(c, &who.account.id).map(axum::Json)
    })
    .await
}

/// `PUT /viewer/settings` (CLD-080, CLD-081).
pub(crate) async fn put_settings(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(set): axum::Json<Settings>,
) -> Result<axum::Json<Settings>, ApiError> {
    with(s, h, move |c, who| {
        c.execute(
            "INSERT INTO markup_settings (account, body) VALUES (?1, ?2)
             ON CONFLICT (account) DO UPDATE SET body = ?2",
            params![
                who.account.id,
                serde_json::to_string(&set).map_err(internal)?
            ],
        )
        .map_err(internal)?;
        Ok(axum::Json(set))
    })
    .await
}

/// Mails handled in one go; the next ones follow a few seconds later.
const AT_ONCE: i64 = 100;

/// The mails that wait: of `org`, or everyone's that are due now.
fn outbox(c: &Connection, org: Option<&str>) -> Result<Vec<OutboxMail>, ApiError> {
    let mut q = c
        .prepare(
            "SELECT id, recipient, subject, created, sender, body FROM mail_outbox
             WHERE sent = 0 AND (organization = ?1 OR (?1 IS NULL AND later <= ?2))
             ORDER BY id LIMIT ?3",
        )
        .map_err(internal)?;
    q.query_map(params![org, now(), AT_ONCE], |r| {
        Ok(OutboxMail {
            id: r.get(0)?,
            to: r.get(1)?,
            subject: r.get(2)?,
            created: r.get(3)?,
            from: r.get(4)?,
            body: r.get(5)?,
        })
    })
    .map_err(internal)?
    .collect::<Result<_, _>>()
    .map_err(internal)
}

/// `GET /mails`: the organization's mails waiting for the operator (ADR-0152);
/// administrators.
pub(crate) async fn list_mails(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Vec<OutboxMail>>, ApiError> {
    with(s, h, |c, who| {
        // Comments of orders are in it, which managing the members alone does not open.
        let role = crate::accounts::role_in(c, &who.account.id, Product::DataManagement)?;
        if !who.manages || role != Some(ProductRole::Admin) {
            return Err(forbidden("see the mail outbox"));
        }
        outbox(c, Some(&who.organization)).map(axum::Json)
    })
    .await
}

/// Refusals after which a mail is given up: about two days.
const GIVE_UP: i64 = 14;

/// Notes that the relay refused mail `id`: it is tried again later and later, so that the
/// mails nobody takes do not hold up the others.
fn refused(c: &Connection, id: i64) -> Result<(), String> {
    c.execute(
        "UPDATE mail_outbox SET tries = tries + 1, later = ?2 + min(30 << tries, 21600),
             sent = CASE WHEN tries + 1 >= ?3 THEN 2 ELSE 0 END WHERE id = ?1",
        params![id, now(), GIVE_UP],
    )
    .map(drop)
    .map_err(|e| e.to_string())
}

/// Hands each pending mail of data directory `dir` to the operator's relay `command` (its
/// program and arguments) as a MIME message on its standard input (ADR-0152 amendment
/// T11.57); a mail is marked sent only when the relay exits successfully. All are sent from
/// `from`: a sender an organization chose is where answers go, never who the operator's mail
/// server vouches for. How many were relayed, and why the others were not.
pub fn relay_mails(
    dir: &Path,
    command: &[String],
    from: &str,
) -> Result<(usize, Vec<String>), String> {
    use std::io::Write;
    let (program, args) = command.split_first().ok_or("The relay command is empty")?;
    let c = crate::open(dir)?;
    crate::accounts::mail::forget_late(&c)?;
    let mails = outbox(&c, None).map_err(|e| e.1)?;
    let mut sent = 0;
    let mut errors = Vec::new();
    for m in mails {
        let mail = seized_core::mail::Mail {
            from: from.to_string(),
            reply_to: if m.from == from {
                String::new()
            } else {
                m.from.clone()
            },
            to: seized_core::mail::recipients(&m.to),
            subject: m.subject.clone(),
            html: if m.body.is_empty() {
                m.subject.clone()
            } else {
                m.body.clone()
            },
            ..Default::default()
        };
        let date = seized_core::mail::rfc2822(m.created);
        let text = match mail.mime(&date, &format!("seized-{}", m.id)) {
            Ok(t) => t,
            Err(e) => {
                errors.push(format!("mail {}: {e}", m.id));
                refused(&c, m.id)?;
                continue;
            }
        };
        let outcome = std::process::Command::new(program)
            .args(args)
            .stdin(std::process::Stdio::piped())
            .spawn()
            .and_then(|mut child| {
                if let Some(mut input) = child.stdin.take() {
                    input.write_all(text.as_bytes())?;
                }
                child.wait()
            });
        match outcome {
            Ok(status) if status.success() => {
                c.execute(
                    "UPDATE mail_outbox SET sent = 1 WHERE id = ?1",
                    params![m.id],
                )
                .map_err(|e| e.to_string())?;
                sent += 1;
            }
            Ok(status) => {
                errors.push(format!("mail {}: the relay ended with {status}", m.id));
                refused(&c, m.id)?;
            }
            // The relay itself does not start: no mail's fault.
            Err(e) => errors.push(format!("mail {}: {program}: {e}", m.id)),
        }
    }
    crate::accounts::mail::forget_sent(&c)?;
    Ok((sent, errors))
}

/// The pending mails of data directory `dir`, marked sent: the operator's
/// `seized-server mails` (ADR-0152).
pub fn take_mails(dir: &Path) -> Result<Vec<OutboxMail>, String> {
    let c = crate::open(dir)?;
    crate::accounts::mail::forget_late(&c)?;
    let mut mails = Vec::new();
    loop {
        let more = outbox(&c, None).map_err(|e| e.1)?;
        if more.is_empty() {
            break;
        }
        for m in &more {
            c.execute(
                "UPDATE mail_outbox SET sent = 1 WHERE id = ?1",
                params![m.id],
            )
            .map_err(|e| e.to_string())?;
        }
        mails.extend(more);
    }
    crate::accounts::mail::forget_sent(&c)?;
    Ok(mails)
}
