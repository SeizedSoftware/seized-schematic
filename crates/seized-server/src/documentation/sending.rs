//! Sending copies of documentations to people outside the organization, and the inbox they come
//! into (CLD-056). A sending is there until it is imported, rejected, recalled or too old.

use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderMap, StatusCode};
use rusqlite::{Connection, OptionalExtension, params};
use seized_core::cloud_accounts::addresses;
use serde::{Deserialize, Serialize};

use super::copies::Copy;
use super::{
    Details, What, at_most, changed, collect_all, details_of, link, must_change, new_id, note,
    to_json,
};
use crate::accounts::{mail, members};
use crate::storage::sharing::count_mail_out;
use crate::storage::{bad, not_found, room};
use crate::{ApiError, AppState, Caller, forbidden, internal, now, with};

/// How long a copy waits in the inbox, in seconds.
const WAITS: i64 = 30 * 86_400;

/// The address whose inbox the caller reads: the one they proved is theirs. An access token
/// stands for one role in one product, not for what was sent to the person.
fn address(c: &Connection, who: &Caller) -> Result<String, ApiError> {
    if !who.signed_in {
        return Err(forbidden("read the inbox with an access token"));
    }
    c.query_row(
        "SELECT i.email FROM identities i JOIN accounts a ON a.identity = i.id WHERE a.id = ?1",
        params![who.account.id],
        |r| r.get(0),
    )
    .optional()
    .map_err(internal)?
    .ok_or_else(|| forbidden("read the inbox without a confirmed address"))
}

/// Whether a copy with code `code` waits in the caller's inbox.
pub(crate) fn holds(c: &Connection, who: &Caller, code: &str) -> Result<bool, ApiError> {
    let Ok(email) = address(c, who) else {
        return Ok(false);
    };
    c.query_row(
        "SELECT EXISTS (SELECT 1 FROM doc_sendings WHERE code = ?1 AND until >= ?2
             AND email = ?3 COLLATE NOCASE)",
        params![code, now(), email],
        |r| r.get(0),
    )
    .map_err(internal)
}

/// Forgets sending `id`: the hashes of the files that may have gone.
fn forget(c: &Connection, id: &str) -> Result<Vec<String>, ApiError> {
    let files = c
        .prepare("SELECT sha256 FROM doc_sent_files WHERE sending = ?1")
        .and_then(|mut q| q.query_map(params![id], |r| r.get(0))?.collect())
        .map_err(internal)?;
    c.execute("DELETE FROM doc_sendings WHERE id = ?1", params![id])
        .map_err(internal)?;
    Ok(files)
}

/// Forgets what waited too long.
pub(crate) fn tidy(c: &Connection, dir: &std::path::Path, t: i64) -> Result<(), ApiError> {
    let late: Vec<String> = c
        .prepare("SELECT id FROM doc_sendings WHERE until < ?1")
        .and_then(|mut q| q.query_map(params![t], |r| r.get(0))?.collect())
        .map_err(internal)?;
    for id in late {
        let gone = forget(c, &id)?;
        collect_all(c, dir, gone)?;
    }
    Ok(())
}

/// Somebody a copy waits for.
#[derive(Serialize)]
pub(crate) struct Recipient {
    id: String,
    email: String,
    sent: i64,
    until: i64,
    sticker: bool,
}

fn recipients_of(c: &Connection, id: &str) -> Result<Vec<Recipient>, ApiError> {
    c.prepare(
        "SELECT id, email, sent, until, code IS NOT NULL FROM doc_sendings
         WHERE documentation = ?1 AND until >= ?2 ORDER BY sent, id",
    )
    .and_then(|mut q| {
        q.query_map(params![id, now()], |r| {
            Ok(Recipient {
                id: r.get(0)?,
                email: r.get(1)?,
                sent: r.get(2)?,
                until: r.get(3)?,
                sticker: r.get(4)?,
            })
        })?
        .collect()
    })
    .map_err(internal)
}

/// `GET /documentations/{id}/recipients`: whom copies wait for.
pub(crate) async fn recipients(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<axum::Json<Vec<Recipient>>, ApiError> {
    with(s, h, move |c, who| {
        let d = changed(c, &who, &id)?;
        recipients_of(c, &d.id).map(axum::Json)
    })
    .await
}

#[derive(Deserialize)]
pub(crate) struct Sending {
    email: String,
    #[serde(default)]
    message: String,
    #[serde(default)]
    sticker: bool,
}

/// `POST /documentations/{id}/recipients`: sends a copy to somebody who is no member. With the
/// sticker it takes the documentation's code along, so that only one waits at a time.
pub(crate) async fn send(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(n): axum::Json<Sending>,
) -> Result<axum::Json<Vec<Recipient>>, ApiError> {
    let url = s.url.clone();
    with(s, h, move |c, who| {
        let tx = c.unchecked_transaction().map_err(internal)?;
        let d = changed(&tx, &who, &id)?;
        let (good, _) = addresses(&n.email);
        let [email] = good.as_slice() else {
            return Err(bad(format!("{:?} is no e-mail address", n.email)));
        };
        if n.message.chars().count() > 5000 {
            return Err(bad("The message is too long"));
        }
        let member: bool = tx
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM accounts WHERE organization = ?1
                     AND email = ?2 COLLATE NOCASE AND state = 'joined')",
                params![who.organization, email],
                |r| r.get(0),
            )
            .map_err(internal)?;
        if member {
            return Err(bad(format!(
                "{email} is a member: share the documentation instead"
            )));
        }
        let waiting = recipients_of(&tx, &d.id)?;
        if waiting.iter().any(|r| r.email.eq_ignore_ascii_case(email)) {
            return Err(bad(format!("A copy waits for {email} already")));
        }
        if n.sticker && waiting.iter().any(|r| r.sticker) {
            return Err(bad("The sticker goes to one recipient at a time"));
        }
        at_most(
            &tx,
            "SELECT COUNT(*) FROM doc_sendings WHERE organization = ?1",
            &who.organization,
            1000,
        )?;
        count_mail_out(&tx, &who, email)?;
        let copy = Copy::of(&tx, &d)?;
        let new = new_id();
        let t = now();
        tx.execute(
            "INSERT INTO doc_sendings (id, organization, documentation, sender, email, message,
             sent, until, code, copy) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                new,
                who.organization,
                d.id,
                who.account.id,
                email,
                n.message.trim(),
                t,
                t + WAITS,
                n.sticker.then_some(&d.code),
                to_json(&copy)?
            ],
        )
        .map_err(internal)?;
        for sha in copy.hashes() {
            tx.execute(
                "INSERT INTO doc_sent_files (sending, sha256) VALUES (?1, ?2)",
                params![new, sha],
            )
            .map_err(internal)?;
        }
        note(&tx, &who.account.id, &d.id, What::Sent, email)?;
        mail::send(
            &tx,
            email,
            &members::language_of(&tx, &who)?,
            &mail::Text::Documentation {
                person: &who.account.name,
                name: &d.name,
                message: n.message.trim(),
                link: &format!("{url}/documentation/#inbox"),
            },
        )?;
        let now = recipients_of(&tx, &d.id)?;
        tx.commit().map_err(internal)?;
        Ok(axum::Json(now))
    })
    .await
}

/// `DELETE /documentations/{id}/recipients/{sending}`: recalls a copy before it is imported.
pub(crate) async fn recall(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((id, sending)): UrlPath<(String, String)>,
) -> Result<axum::Json<Vec<Recipient>>, ApiError> {
    let dir = s.dir.clone();
    with(s, h, move |c, who| {
        let tx = c.unchecked_transaction().map_err(internal)?;
        let d = changed(&tx, &who, &id)?;
        let r = recipients_of(&tx, &d.id)?
            .into_iter()
            .find(|r| r.id == sending)
            .ok_or_else(|| not_found("Nothing waits for this recipient any more"))?;
        let gone = forget(&tx, &r.id)?;
        note(&tx, &who.account.id, &d.id, What::Recalled, &r.email)?;
        let now = recipients_of(&tx, &d.id)?;
        tx.commit().map_err(internal)?;
        collect_all(c, &dir, gone)?;
        Ok(axum::Json(now))
    })
    .await
}

/// A copy somebody sent to the caller.
#[derive(Serialize)]
pub(crate) struct Received {
    id: String,
    name: String,
    person: String,
    organization: String,
    message: String,
    sent: i64,
    until: i64,
    files: usize,
    /// What the sticker's code says, when it came along: it can be printed.
    link: Option<String>,
    qr: Option<String>,
}

struct Waiting {
    shown: Received,
    code: Option<String>,
    documentation: String,
    copy: Copy,
}

/// What waits for the caller, in whichever of their organizations they are.
fn waiting(c: &Connection, who: &Caller, url: &str) -> Result<Vec<Waiting>, ApiError> {
    let email = address(c, who)?;
    type Row = (Received, Option<String>, String, String);
    let rows: Vec<Row> = c
        .prepare(
            "SELECT s.id, a.name, o.name, s.message, s.sent, s.until, s.code, s.documentation,
                    s.copy
             FROM doc_sendings s JOIN accounts a ON a.id = s.sender
             JOIN organizations o ON o.id = s.organization
             WHERE s.email = ?1 COLLATE NOCASE AND s.until >= ?2 AND o.deleted IS NULL
             ORDER BY s.sent DESC, s.id",
        )
        .and_then(|mut q| {
            q.query_map(params![email, now()], |r| {
                let shown = Received {
                    id: r.get(0)?,
                    name: String::new(),
                    person: r.get(1)?,
                    organization: r.get(2)?,
                    message: r.get(3)?,
                    sent: r.get(4)?,
                    until: r.get(5)?,
                    files: 0,
                    link: None,
                    qr: None,
                };
                Ok((shown, r.get(6)?, r.get(7)?, r.get(8)?))
            })?
            .collect()
        })
        .map_err(internal)?;
    rows.into_iter()
        .map(|(mut shown, code, documentation, copy)| {
            let copy: Copy = serde_json::from_str(&copy).map_err(internal)?;
            shown.name.clone_from(&copy.name);
            shown.files = copy.hashes().len();
            shown.link = code.as_deref().map(|code| link(url, code));
            shown.qr = shown.link.as_deref().map(super::codes::svg).transpose()?;
            Ok(Waiting {
                shown,
                code,
                documentation,
                copy,
            })
        })
        .collect()
}

fn one(c: &Connection, who: &Caller, url: &str, id: &str) -> Result<Waiting, ApiError> {
    waiting(c, who, url)?
        .into_iter()
        .find(|w| w.shown.id == id)
        .ok_or_else(|| not_found("This documentation does not wait any more"))
}

/// `GET /documentations/inbox`: what others sent to the caller.
pub(crate) async fn inbox(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Vec<Received>>, ApiError> {
    let url = s.url.clone();
    with(s, h, move |c, who| {
        let all = waiting(c, &who, &url)?;
        Ok(axum::Json(all.into_iter().map(|w| w.shown).collect()))
    })
    .await
}

/// Where a received documentation goes.
#[derive(Deserialize)]
pub(crate) struct Place {
    location: Option<String>,
}

/// `POST /documentations/inbox/{id}`: makes the copy a documentation of the caller's
/// organization, once. A sticker that came along leads to it from then on, and the one it was
/// copied from gets another code.
pub(crate) async fn import(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(p): axum::Json<Place>,
) -> Result<axum::Json<Details>, ApiError> {
    let (dir, url, state) = (s.dir.clone(), s.url.clone(), s.clone());
    with(s, h, move |c, who| {
        must_change(&who)?;
        let tx = c.unchecked_transaction().map_err(internal)?;
        let w = one(&tx, &who, &url, &id)?;
        room(&tx, &state, &who.organization, w.copy.size())?;
        if w.code.is_some() {
            let sender: Option<String> = tx
                .query_row(
                    "SELECT owner FROM documentations WHERE id = ?1",
                    params![w.documentation],
                    |r| r.get(0),
                )
                .optional()
                .map_err(internal)?;
            if let Some(owner) = sender {
                tx.execute(
                    "UPDATE documentations SET code = ?2 WHERE id = ?1",
                    params![w.documentation, new_id()],
                )
                .map_err(internal)?;
                note(&tx, &owner, &w.documentation, What::CodeReplaced, "")?;
            }
        }
        let mut gone = Vec::new();
        let new = w.copy.make(
            &tx,
            &who,
            p.location.as_deref(),
            w.code.as_deref(),
            &mut gone,
        )?;
        note(
            &tx,
            &who.account.id,
            &new,
            What::Received,
            &format!("{}, {}", w.shown.person, w.shown.organization),
        )?;
        gone.append(&mut forget(&tx, &id)?);
        let shown = details_of(&tx, &who, &new, &url)?;
        tx.commit().map_err(internal)?;
        collect_all(c, &dir, gone)?;
        Ok(axum::Json(shown))
    })
    .await
}

/// `DELETE /documentations/inbox/{id}`: rejects a copy, for good.
pub(crate) async fn reject(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<StatusCode, ApiError> {
    let (dir, url) = (s.dir.clone(), s.url.clone());
    with(s, h, move |c, who| {
        let w = one(c, &who, &url, &id)?;
        let gone = forget(c, &w.shown.id)?;
        collect_all(c, &dir, gone)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}
