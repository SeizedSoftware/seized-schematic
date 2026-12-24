//! Signing a program in through the browser (CLD-003): the program shows a code, the person
//! compares it on the page they are signed in on, and the program gets a sign-in of its own.

use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use rusqlite::{OptionalExtension, params};
use seized_core::cloud_accounts::{Device, DeviceName, NewDevice};

use super::{change, count_attempt, db, identity, session};
use crate::storage::{bad, not_found};
use crate::{ApiError, AppState, hash, internal, now, secret};

/// How long the program waits.
const WAIT: i64 = 600;
/// Programs that may wait at once: the request needs no sign-in, so it must not fill the disk.
const MOST: i64 = 1000;

/// `POST /identity/devices`: a program that wants to be signed in.
pub(crate) async fn start(
    State(s): State<AppState>,
    axum::Json(n): axum::Json<NewDevice>,
) -> Result<axum::Json<Device>, ApiError> {
    let name = n.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 100 || name.chars().any(char::is_control) {
        return Err(bad("The program needs a name"));
    }
    let url = s.url.clone();
    db(&s, move |c| {
        c.execute("DELETE FROM devices WHERE expires < ?1", params![now()])
            .map_err(internal)?;
        let waiting: i64 = c
            .query_row("SELECT COUNT(*) FROM devices", [], |r| r.get(0))
            .map_err(internal)?;
        if waiting >= MOST {
            return Err(ApiError(
                StatusCode::TOO_MANY_REQUESTS,
                "Too many programs are waiting: try again later".into(),
            ));
        }
        // Eight letters without a vowel make no word; 20^8 of them are not guessed in time.
        const LETTERS: &[u8; 20] = b"BCDFGHJKLMNPQRSTVWXZ";
        let code: String = secret()
            .as_bytes()
            .chunks(4)
            .filter_map(|c| u32::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok())
            .take(8)
            .map(|n| char::from(LETTERS[n as usize % LETTERS.len()]))
            .collect();
        let code = format!("{}-{}", &code[..4], &code[4..]);
        let secret = secret();
        let expires = now() + WAIT;
        c.execute(
            "INSERT INTO devices (hash, code, name, expires) VALUES (?1, ?2, ?3, ?4)",
            params![hash(&secret), code, name, expires],
        )
        .map_err(internal)?;
        Ok(axum::Json(Device {
            url: format!("{url}/account/#connect={code}"),
            secret,
            code,
            expires,
        }))
    })
    .await
}

/// `GET /identity/devices/{code}`: which program waits, for the page to ask about.
pub(crate) async fn show(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(code): UrlPath<String>,
) -> Result<axum::Json<DeviceName>, ApiError> {
    db(&s, move |c| {
        let s = session(c, &h)?;
        let key = format!("device:{}", s.identity);
        count_attempt(c, &key)?;
        let name: String = c
            .query_row(
                "SELECT name FROM devices WHERE code = ?1 AND expires >= ?2 AND session IS NULL",
                params![code.trim().to_uppercase(), now()],
                |r| r.get(0),
            )
            .optional()
            .map_err(internal)?
            .ok_or_else(|| not_found("No program waits with this code"))?;
        super::clear_attempts(c, &key)?;
        Ok(axum::Json(DeviceName { name }))
    })
    .await
}

/// `POST /identity/devices/{code}`: signs the program in as the person asking, in the same
/// way they are signed in themselves.
pub(crate) async fn approve(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(code): UrlPath<String>,
) -> Result<StatusCode, ApiError> {
    change(&s, move |c| {
        let s = session(c, &h)?;
        let (device, name): (String, String) = c
            .query_row(
                "SELECT hash, name FROM devices
                 WHERE code = ?1 AND expires >= ?2 AND session IS NULL",
                params![code.trim().to_uppercase(), now()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(internal)?
            .ok_or_else(|| not_found("No program waits with this code"))?;
        let secret = identity::begin(c, &s.identity, &s.provider, &s.tenant, Some(&name), false)?;
        // The organization the person works in here, when the program can work there.
        c.execute(
            "UPDATE sessions SET account = ?2 WHERE hash = ?1 AND EXISTS
                 (SELECT 1 FROM accounts a JOIN organizations o ON o.id = a.organization
                  WHERE a.id = ?2 AND o.kind = 'company')",
            params![hash(&secret), s.account],
        )
        .map_err(internal)?;
        // Kept in the clear until the program fetches it, a few seconds later.
        c.execute(
            "UPDATE devices SET session = ?2 WHERE hash = ?1",
            params![device, secret],
        )
        .map_err(internal)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `POST /identity/devices/poll`: 202 while nobody has answered, then the sign-in, once.
pub(crate) async fn poll(
    State(s): State<AppState>,
    axum::Json(n): axum::Json<Poll>,
) -> Result<Response, ApiError> {
    let got = change(&s, move |c| {
        let waiting: Option<Option<String>> = c
            .query_row(
                "SELECT session FROM devices WHERE hash = ?1 AND expires >= ?2",
                params![hash(&n.secret), now()],
                |r| r.get(0),
            )
            .optional()
            .map_err(internal)?;
        match waiting {
            None => Err(not_found("The sign-in took too long: start again")),
            Some(None) => Ok(None),
            Some(Some(secret)) => {
                c.execute(
                    "DELETE FROM devices WHERE hash = ?1",
                    params![hash(&n.secret)],
                )
                .map_err(internal)?;
                let info = identity::info_of(c, &secret)?;
                Ok(Some((secret, info)))
            }
        }
    })
    .await?;
    Ok(match got {
        None => StatusCode::ACCEPTED.into_response(),
        Some((secret, info)) => identity::answer(&s, secret, Some(""), info),
    })
}

/// The waiting program's secret.
#[derive(serde::Deserialize)]
pub(crate) struct Poll {
    secret: String,
}
