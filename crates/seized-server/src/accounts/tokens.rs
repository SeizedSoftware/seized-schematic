//! Personal access tokens of a person (CLD-012): for one organization and one product.

use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderMap, StatusCode};
use rusqlite::{Connection, params};
use seized_core::cloud::Token;
use seized_core::cloud_accounts::{AccessToken, NewAccessToken, Product};

use super::identity::{forbidden, language};
use super::{change, db, mail, organizations, proved_session, role_in, session};
use crate::storage::{bad, not_found};
use crate::{ApiError, AppState, hash, internal, now, secret};

const DAY: i64 = 86_400;
/// The longest a token is valid.
const LONGEST: u32 = 730;
/// How long before its end the mail goes out.
const REMIND: i64 = 7 * DAY;

/// `GET /identity/tokens`.
pub(crate) async fn list(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Vec<AccessToken>>, ApiError> {
    db(&s, move |c| {
        let s = session(c, &h)?;
        let mut q = c
            .prepare(
                "SELECT t.id, t.name, a.organization, t.product, coalesce(t.created, 0), t.expires
                 FROM tokens t JOIN accounts a ON a.id = t.account
                 WHERE a.identity = ?1 AND t.id IS NOT NULL ORDER BY t.name",
            )
            .map_err(internal)?;
        q.query_map(params![s.identity], |r| {
            Ok(AccessToken {
                id: r.get(0)?,
                name: r.get(1)?,
                organization: r.get(2)?,
                product: r
                    .get::<_, Option<String>>(3)?
                    .and_then(|p| Product::from_key(&p)),
                created: r.get(4)?,
                expires: r.get(5)?,
            })
        })
        .map_err(internal)?
        .collect::<Result<_, _>>()
        .map(axum::Json)
        .map_err(internal)
    })
    .await
}

/// `POST /identity/tokens`: the secret is shown this once.
pub(crate) async fn create(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<NewAccessToken>,
) -> Result<(StatusCode, axum::Json<Token>), ApiError> {
    let name = n.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 100 {
        return Err(bad("A token's name has 1 to 100 characters"));
    }
    if !(1..=LONGEST).contains(&n.days) {
        return Err(bad(format!("A token is valid for 1 to {LONGEST} days")));
    }
    change(&s, move |c| {
        let s = proved_session(c, &h)?;
        let m = organizations::memberships(c, &s.identity)?
            .into_iter()
            .find(|m| m.organization == n.organization && m.deleted.is_none())
            .ok_or_else(|| not_found("You are not in this organization"))?;
        // The policy holds for the credentials made under it too (CLD-022).
        if super::step_for(c, &s, &m.organization)? != seized_core::cloud_accounts::Step::Ready {
            return Err(forbidden(
                "Sign in as this organization asks before you create a token for it",
            ));
        }
        let manages = n.product == Product::UserManagement && m.manages;
        if !manages && role_in(c, &m.account, n.product)?.is_none() {
            return Err(forbidden(format!(
                "You have no role in {}",
                n.product.label()
            )));
        }
        let taken: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM tokens t JOIN accounts a ON a.id = t.account
                 WHERE a.identity = ?1 AND t.name = ?2",
                params![s.identity, name],
                |r| r.get(0),
            )
            .map_err(internal)?;
        if taken > 0 {
            return Err(ApiError(
                StatusCode::CONFLICT,
                format!("You have a token {name}"),
            ));
        }
        let secret = secret();
        let t = now();
        let expires = t + i64::from(n.days) * DAY;
        c.execute(
            "INSERT INTO tokens (hash, account, expires, id, name, product, created)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                hash(&secret),
                m.account,
                expires,
                uuid::Uuid::new_v4().to_string(),
                name,
                n.product.key(),
                t
            ],
        )
        .map_err(internal)?;
        Ok((
            StatusCode::CREATED,
            axum::Json(Token {
                secret,
                expires: Some(expires),
            }),
        ))
    })
    .await
}

/// `DELETE /identity/tokens/{id}`: refused from the next request on.
pub(crate) async fn delete(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<StatusCode, ApiError> {
    db(&s, move |c| {
        let s = session(c, &h)?;
        let n = c
            .execute(
                "DELETE FROM tokens WHERE id = ?1
                 AND account IN (SELECT id FROM accounts WHERE identity = ?2)",
                params![id, s.identity],
            )
            .map_err(internal)?;
        if n == 0 {
            return Err(not_found("No such token"));
        }
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// Mails the owners of the tokens that end within a week, once each.
pub(crate) fn remind(c: &Connection, t: i64) -> Result<(), ApiError> {
    let ending: Vec<(String, String, i64, String, String)> = c
        .prepare(
            "SELECT t.id, t.name, t.expires, i.id, i.email FROM tokens t
             JOIN accounts a ON a.id = t.account JOIN identities i ON i.id = a.identity
             WHERE t.id IS NOT NULL AND t.reminded = 0 AND t.expires BETWEEN ?1 AND ?2",
        )
        .and_then(|mut q| {
            q.query_map(params![t, t + REMIND], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })?
            .collect::<Result<_, _>>()
        })
        .map_err(internal)?;
    for (id, name, expires, identity, email) in ending {
        let date = seized_core::mail::rfc2822(expires);
        mail::send(
            c,
            &email,
            &language(c, &identity)?,
            &mail::Text::TokenEnds {
                name: &name,
                date: &date,
            },
        )?;
        c.execute("UPDATE tokens SET reminded = 1 WHERE id = ?1", params![id])
            .map_err(internal)?;
    }
    Ok(())
}
