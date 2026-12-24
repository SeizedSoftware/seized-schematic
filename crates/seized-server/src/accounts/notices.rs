//! The notification list in the header of the browser pages (CLD-007).

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use rusqlite::{Connection, params};
use seized_core::cloud_accounts::{Notice, NoticeKind};

use crate::{ApiError, AppState, internal, now, with};

/// The lines shown.
const SHOWN: i64 = 50;

/// Tells member `account` about `subject`.
pub(crate) fn tell(
    c: &Connection,
    account: &str,
    kind: NoticeKind,
    subject: &str,
) -> Result<(), ApiError> {
    c.execute(
        "INSERT INTO notices (account, created, kind, subject) VALUES (?1, ?2, ?3, ?4)",
        params![account, now(), kind.key(), subject],
    )
    .map(drop)
    .map_err(internal)
}

/// `GET /notices`: the caller's, newest first.
pub(crate) async fn list(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Vec<Notice>>, ApiError> {
    with(s, h, |c, who| {
        let mut q = c
            .prepare(
                "SELECT id, created, kind, subject, read FROM notices WHERE account = ?1
                 ORDER BY id DESC LIMIT ?2",
            )
            .map_err(internal)?;
        let rows = q
            .query_map(params![who.account.id, SHOWN], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get::<_, String>(2)?,
                    r.get(3)?,
                    r.get(4)?,
                ))
            })
            .map_err(internal)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(internal)?;
        Ok(axum::Json(
            rows.into_iter()
                .filter_map(|(id, created, kind, subject, read)| {
                    Some(Notice {
                        id,
                        created,
                        kind: NoticeKind::from_key(&kind)?,
                        subject,
                        read,
                    })
                })
                .collect(),
        ))
    })
    .await
}

/// `POST /notices/read`: all of the caller's.
pub(crate) async fn read(State(s): State<AppState>, h: HeaderMap) -> Result<StatusCode, ApiError> {
    with(s, h, |c, who| {
        c.execute(
            "UPDATE notices SET read = 1 WHERE account = ?1",
            params![who.account.id],
        )
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(internal)
    })
    .await
}
