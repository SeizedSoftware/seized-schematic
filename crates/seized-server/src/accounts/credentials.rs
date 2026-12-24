//! Changing how one signs in (CLD-010, CLD-011): address, password, two factors, linked
//! accounts, and deleting the identity. Each needs a fresh proof of who is asking.

use std::sync::LazyLock;

use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use rusqlite::{Connection, OptionalExtension, params};
use seized_core::cloud_accounts::{
    Code, CodeSent, Confirm, Email, Enrollment, NewPassword, Proof, RecoveryCodes, valid_email,
};

use super::identity::{
    adopt, check_proof, check_ticket, count_mail, forbidden, language, send_code, take_code,
    take_ticket,
};
use super::{
    Session, change, db, mail, members, organizations, proved_session, session_cookie, slowly,
    two_factor,
};
use crate::storage::{bad, not_found};
use crate::{ApiError, AppState, internal};

/// The shortest password: long beats complicated.
const SHORTEST: usize = 10;

pub(crate) fn check_password(p: &str) -> Result<(), ApiError> {
    let n = p.chars().count();
    if (SHORTEST..=256).contains(&n) {
        Ok(())
    } else {
        Err(bad(format!("A password has {SHORTEST} to 256 characters")))
    }
}

/// The stored password of nobody, for an address that has none.
pub(crate) fn nobody() -> &'static str {
    static HASH: LazyLock<String> = LazyLock::new(|| {
        seized_core::config_auth::hash_password(&crate::secret()).unwrap_or_default()
    });
    &HASH
}

pub(crate) fn matches(stored: &str, password: &str) -> bool {
    !stored.is_empty() && seized_core::config_auth::password_matches(stored, password)
}

pub(crate) fn native_email(c: &Connection, identity: &str) -> Result<Option<String>, ApiError> {
    c.query_row(
        "SELECT email FROM native_accounts WHERE identity = ?1",
        params![identity],
        |r| r.get(0),
    )
    .optional()
    .map_err(internal)
}

fn must_native(c: &Connection, s: &Session) -> Result<String, ApiError> {
    native_email(c, &s.identity)?.ok_or_else(|| forbidden("You have no account with a password"))
}

/// Ends every sign-in of `identity` but `keep`.
fn end_others(c: &Connection, identity: &str, keep: &str) -> Result<(), ApiError> {
    c.execute(
        "DELETE FROM sessions WHERE identity = ?1 AND hash <> ?2",
        params![identity, keep],
    )
    .map(drop)
    .map_err(internal)
}

fn taken(c: &Connection, email: &str) -> Result<(), ApiError> {
    let n: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM native_accounts WHERE email = ?1",
            params![email],
            |r| r.get(0),
        )
        .map_err(internal)?;
    if n == 0 {
        Ok(())
    } else {
        Err(ApiError(
            StatusCode::CONFLICT,
            "This address has an account".into(),
        ))
    }
}

/// `POST /identity/email` (CLD-010): sends a code to the new address, which must be the
/// person's own: invitations go by it.
pub(crate) async fn change_email(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<Email>,
) -> Result<(StatusCode, axum::Json<CodeSent>), ApiError> {
    let email = n.email.trim().to_string();
    if !valid_email(&email) {
        return Err(bad("This is no e-mail address"));
    }
    db(&s, move |c| {
        let s = proved_session(c, &h)?;
        must_native(c, &s)?;
        count_mail(c, &h, &email)?;
        let sent = send_code(c, &format!("email:{}", s.identity), &email, &n.language)?;
        Ok((StatusCode::ACCEPTED, axum::Json(sent)))
    })
    .await
}

/// `POST /identity/email/confirm`.
pub(crate) async fn confirm_email(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<Confirm>,
) -> Result<StatusCode, ApiError> {
    db(&s, move |c| {
        let s = proved_session(c, &h)?;
        let old = must_native(c, &s)?;
        let new = n.email.trim();
        take_code(c, &h, &format!("email:{}", s.identity), &n)?;
        taken(c, new)?;
        let tx = c.unchecked_transaction().map_err(internal)?;
        for sql in [
            "UPDATE native_accounts SET email = ?2 WHERE identity = ?1",
            "UPDATE identities SET email = ?2, confirmed = 1 WHERE id = ?1",
            // An organization that has the new address already keeps the old one here.
            "UPDATE OR IGNORE accounts SET email = ?2 WHERE identity = ?1 AND directory IS NULL",
        ] {
            tx.execute(sql, params![s.identity, new])
                .map_err(internal)?;
        }
        mail::send(
            &tx,
            &old,
            &language(&tx, &s.identity)?,
            &mail::Text::EmailChanged(new),
        )?;
        tx.commit().map_err(internal)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

fn set_password(c: &Connection, identity: &str, stored: &str) -> Result<(), ApiError> {
    c.execute(
        "UPDATE native_accounts SET password = ?2 WHERE identity = ?1",
        params![identity, stored],
    )
    .map_err(internal)?;
    if let Some(email) = native_email(c, identity)? {
        mail::send(
            c,
            &email,
            &language(c, identity)?,
            &mail::Text::PasswordChanged,
        )?;
    }
    Ok(())
}

/// `password` as it is stored.
pub(crate) async fn hashed(s: &AppState, password: String) -> Result<String, ApiError> {
    check_password(&password)?;
    slowly(&s.turns.hashing, move || {
        seized_core::config_auth::hash_password(&password)
    })
    .await?
    .map_err(internal)
}

/// `PUT /identity/password` (CLD-010): ends the other sign-ins.
pub(crate) async fn change_password(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<NewPassword>,
) -> Result<StatusCode, ApiError> {
    // Checked first, so that nobody makes the server hash without being signed in.
    let h2 = h.clone();
    db(&s, move |c| proved_session(c, &h2).map(drop)).await?;
    let stored = hashed(&s, n.password).await?;
    change(&s, move |c| {
        let s = proved_session(c, &h)?;
        must_native(c, &s)?;
        set_password(c, &s.identity, &stored)?;
        end_others(c, &s.identity, &s.hash)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `POST /identity/reset`: a new password for the confirmed address of a forgotten one. Two
/// factors stay on.
pub(crate) async fn reset_password(
    State(s): State<AppState>,
    axum::Json(n): axum::Json<NewPassword>,
) -> Result<StatusCode, ApiError> {
    let ticket = n.ticket.clone();
    db(&s, move |c| check_ticket(c, &ticket)).await?;
    let stored = hashed(&s, n.password).await?;
    change(&s, move |c| {
        let email = take_ticket(c, &n.ticket)?;
        let identity: String = c
            .query_row(
                "SELECT identity FROM native_accounts WHERE email = ?1",
                params![email],
                |r| r.get(0),
            )
            .optional()
            .map_err(internal)?
            .ok_or_else(|| not_found("This address has no account"))?;
        set_password(c, &identity, &stored)?;
        end_others(c, &identity, "")?;
        // The waits of every client: whoever has the mail is the person.
        c.execute(
            "DELETE FROM attempts WHERE key = 'sign-ins:' || lower(?1)
                 OR (key LIKE 'sign-in:%' AND substr(key, -length(?1) - 1) = ':' || lower(?1))",
            params![email],
        )
        .map_err(internal)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `POST /identity/native` (CLD-010): a native account beside the linked ones, with the
/// ticket of its confirmed address.
pub(crate) async fn create_native(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<NewPassword>,
) -> Result<StatusCode, ApiError> {
    let h2 = h.clone();
    db(&s, move |c| proved_session(c, &h2).map(drop)).await?;
    let stored = hashed(&s, n.password).await?;
    change(&s, move |c| {
        let s = proved_session(c, &h)?;
        if native_email(c, &s.identity)?.is_some() {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "You have an account with a password already".into(),
            ));
        }
        let email = take_ticket(c, &n.ticket)?;
        taken(c, &email)?;
        c.execute(
            "INSERT INTO native_accounts (identity, email, password) VALUES (?1, ?2, ?3)",
            params![s.identity, email, stored],
        )
        .map_err(internal)?;
        c.execute(
            "UPDATE identities SET email = ?2, confirmed = 1 WHERE id = ?1",
            params![s.identity, email],
        )
        .map_err(internal)?;
        adopt(c, &s.identity, &email)?;
        Ok(StatusCode::CREATED)
    })
    .await
}

/// `DELETE /identity/native` (CLD-010): only while signed in with a linked account.
pub(crate) async fn delete_native(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<StatusCode, ApiError> {
    change(&s, move |c| {
        let s = proved_session(c, &h)?;
        must_native(c, &s)?;
        if s.provider.is_empty() {
            return Err(forbidden("Sign in with a linked account first"));
        }
        // Else deleting and making it again would switch them off without a code.
        if two_factor::enabled(c, &s.identity)? {
            return Err(forbidden("Switch off two factors first"));
        }
        c.execute(
            "DELETE FROM native_accounts WHERE identity = ?1",
            params![s.identity],
        )
        .map_err(internal)?;
        c.execute(
            "DELETE FROM sessions WHERE identity = ?1 AND provider = ''",
            params![s.identity],
        )
        .map_err(internal)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `DELETE /identity/external/{id}` (CLD-010): only with a native account to sign in with.
pub(crate) async fn unlink(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<StatusCode, ApiError> {
    change(&s, move |c| {
        let s = proved_session(c, &h)?;
        must_native(c, &s).map_err(|_| forbidden("Create an account with a password first"))?;
        let provider: String = c
            .query_row(
                "DELETE FROM external_accounts WHERE id = ?1 AND identity = ?2 RETURNING provider",
                params![id, s.identity],
                |r| r.get(0),
            )
            .optional()
            .map_err(internal)?
            .ok_or_else(|| not_found("There is no such linked account"))?;
        // What was signed in with it ends; this sign-in too, when it is one of them.
        c.execute(
            "DELETE FROM sessions WHERE identity = ?1 AND provider = ?2",
            params![s.identity, provider],
        )
        .map_err(internal)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `POST /identity/two-factor` (CLD-011): what the authenticator app scans.
pub(crate) async fn start_two_factor(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Enrollment>, ApiError> {
    db(&s, move |c| {
        let s = proved_session(c, &h)?;
        let email = must_native(c, &s)?;
        if two_factor::enabled(c, &s.identity)? {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "Two factors are on already".into(),
            ));
        }
        two_factor::start(c, &s.identity, &email).map(axum::Json)
    })
    .await
}

/// `POST /identity/two-factor/confirm`: on, with the recovery codes shown once.
pub(crate) async fn confirm_two_factor(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<Code>,
) -> Result<axum::Json<RecoveryCodes>, ApiError> {
    change(&s, move |c| {
        let s = proved_session(c, &h)?;
        let email = must_native(c, &s)?;
        let codes = two_factor::confirm(c, &s.identity, &n.code)?;
        end_others(c, &s.identity, &s.hash)?;
        mail::send(
            c,
            &email,
            &language(c, &s.identity)?,
            &mail::Text::TwoFactor(true),
        )?;
        Ok(axum::Json(RecoveryCodes { codes }))
    })
    .await
}

/// `POST /identity/two-factor/disable`, with the password and a code or a recovery code: a
/// proof given before, perhaps with a linked account, is not enough.
pub(crate) async fn disable_two_factor(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<Proof>,
) -> Result<StatusCode, ApiError> {
    let session = check_proof(&s, h, n).await?;
    change(&s, move |c| {
        let email = must_native(c, &session)?;
        two_factor::disable(c, &session.identity)?;
        mail::send(
            c,
            &email,
            &language(c, &session.identity)?,
            &mail::Text::TwoFactor(false),
        )?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `DELETE /identity` (CLD-010): the person and every way to sign in go; the work they left
/// in organizations stays there without their name.
pub(crate) async fn delete_identity(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<Response, ApiError> {
    change(&s, move |c| {
        let s = proved_session(c, &h)?;
        let memberships = organizations::memberships(c, &s.identity)?;
        if let Some(m) = memberships
            .iter()
            .find(|m| m.main_administrator && m.deleted.is_none())
        {
            return Err(ApiError(
                StatusCode::CONFLICT,
                format!("Hand over the main administrator of {} first", m.name),
            ));
        }
        let accounts: Vec<String> = c
            .prepare("SELECT id FROM accounts WHERE identity = ?1")
            .and_then(|mut q| {
                q.query_map(params![s.identity], |r| r.get(0))?
                    .collect::<Result<_, _>>()
            })
            .map_err(internal)?;
        for a in accounts {
            members::remove(c, &a)?;
            c.execute(
                "UPDATE accounts SET identity = NULL, email = 'deleted:' || id,
                     name = 'Deleted user' WHERE id = ?1",
                params![a],
            )
            .map_err(internal)?;
        }
        c.execute("DELETE FROM identities WHERE id = ?1", params![s.identity])
            .map_err(internal)?;
        Ok(())
    })
    .await?;
    Ok((
        StatusCode::NO_CONTENT,
        [(header::SET_COOKIE, session_cookie(&s, "", 0))],
    )
        .into_response())
}
