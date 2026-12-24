//! Registering, signing in and the person's own data (CLD-002, CLD-003, CLD-009, CLD-013).

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use rusqlite::{Connection, OptionalExtension, params};
use seized_core::cloud_accounts::{
    Choose, Code, Confirm, Confirmed, Email, Entrance, External, Identity, OrganizationKind,
    Profile, Proof, Provider, ProviderKind, Register, Session as SessionInfo, Settings, SignIn,
    SignedIn, Start, Step, valid_email,
};

use super::{
    Session, any_session, change, clear_attempts, count_attempt, credentials, db, mail,
    organizations, secret_of, session, session_cookie, slowly, step_for, two_factor,
};
use crate::storage::{bad, not_found};
use crate::{ApiError, AppState, hash, internal, now, secret};

/// How long a browser stays signed in, and a program (CLD-003).
pub(crate) const BROWSER: i64 = 12 * 3600;
const PROGRAM: i64 = 30 * 86_400;
/// How long a code sent by mail holds, and the ticket it becomes.
const CODE: i64 = 900;
/// Wrong codes taken for one mail.
const TRIES: i64 = 5;

pub(crate) fn forbidden(what: impl Into<String>) -> ApiError {
    ApiError(StatusCode::FORBIDDEN, what.into())
}

/// Sends a code to `email` that confirms it for `purpose`.
pub(crate) fn send_code(
    c: &Connection,
    purpose: &str,
    email: &str,
    language: &str,
) -> Result<(), ApiError> {
    let code = two_factor::six_digits()?;
    c.execute(
        "INSERT INTO confirmations (purpose, email, code, expires) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (purpose, email) DO UPDATE SET code = ?3, expires = ?4, tries = 0",
        params![purpose, email, hash(&code), now() + CODE],
    )
    .map_err(internal)?;
    mail::send(c, email, language, &mail::Text::Code(&code)).map(drop)
}

/// Checks and uses up the code sent to `email` for `purpose`. Not in a transaction: a wrong
/// try has to count.
pub(crate) fn take_code(
    c: &Connection,
    purpose: &str,
    email: &str,
    code: &str,
) -> Result<(), ApiError> {
    let wrong = || forbidden("The code is wrong or has expired");
    c.execute(
        "UPDATE confirmations SET tries = tries + 1 WHERE purpose = ?1 AND email = ?2",
        params![purpose, email],
    )
    .map_err(internal)?;
    let (sent, tries): (String, i64) = c
        .query_row(
            "SELECT code, tries FROM confirmations
             WHERE purpose = ?1 AND email = ?2 AND expires >= ?3",
            params![purpose, email, now()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(internal)?
        .ok_or_else(wrong)?;
    if tries > TRIES || !two_factor::same(&sent, &hash(code.trim())) {
        return Err(wrong());
    }
    c.execute(
        "DELETE FROM confirmations WHERE purpose = ?1 AND email = ?2",
        params![purpose, email],
    )
    .map(drop)
    .map_err(internal)
}

/// The address ticket `ticket` confirmed; the ticket is used up.
pub(crate) fn take_ticket(c: &Connection, ticket: &str) -> Result<String, ApiError> {
    c.query_row(
        "DELETE FROM tickets WHERE hash = ?1 AND expires >= ?2 RETURNING email",
        params![hash(ticket), now()],
        |r| r.get(0),
    )
    .optional()
    .map_err(internal)?
    .ok_or_else(|| forbidden("Confirm your address again"))
}

fn native_of(c: &Connection, email: &str) -> Result<Option<String>, ApiError> {
    c.query_row(
        "SELECT identity FROM native_accounts WHERE email = ?1",
        params![email],
        |r| r.get(0),
    )
    .optional()
    .map_err(internal)
}

/// `GET /identity/entrance`: what the sign-in page offers.
pub(crate) async fn entrance(State(s): State<AppState>) -> Result<axum::Json<Entrance>, ApiError> {
    let (open, contact) = (s.open, s.contact.clone());
    db(&s, move |c| {
        let providers = c
            .prepare("SELECT key, name, kind FROM providers ORDER BY name")
            .and_then(|mut q| {
                q.query_map([], |r| {
                    Ok(Provider {
                        key: r.get(0)?,
                        name: r.get(1)?,
                        kind: ProviderKind::from_key(&r.get::<_, String>(2)?)
                            .unwrap_or(ProviderKind::OpenId),
                    })
                })?
                .collect::<Result<_, _>>()
            })
            .map_err(internal)?;
        Ok(axum::Json(Entrance {
            providers,
            open,
            contact,
        }))
    })
    .await
}

/// `POST /identity/register`: sends the six digits (CLD-002). The answer is the same whether
/// the address is known, so that nobody finds out who has an account.
pub(crate) async fn register(
    State(s): State<AppState>,
    axum::Json(e): axum::Json<Email>,
) -> Result<StatusCode, ApiError> {
    let email = e.email.trim().to_string();
    if !valid_email(&email) {
        return Err(bad("This is no e-mail address"));
    }
    db(&s, move |c| {
        count_attempt(c, &format!("mail:{email}"))?;
        send_code(c, "register", &email, &e.language)?;
        Ok(StatusCode::ACCEPTED)
    })
    .await
}

/// `POST /identity/confirm`: the digits for a ticket (CLD-002).
pub(crate) async fn confirm(
    State(s): State<AppState>,
    axum::Json(n): axum::Json<Confirm>,
) -> Result<axum::Json<Confirmed>, ApiError> {
    db(&s, move |c| {
        let email = n.email.trim();
        take_code(c, "register", email, &n.code)?;
        clear_attempts(c, &format!("mail:{email}"))?;
        let ticket = secret();
        c.execute(
            "INSERT INTO tickets (hash, email, expires) VALUES (?1, ?2, ?3)",
            params![hash(&ticket), email, now() + CODE],
        )
        .map_err(internal)?;
        Ok(axum::Json(Confirmed {
            ticket,
            known: native_of(c, email)?.is_some(),
        }))
    })
    .await
}

/// Makes an identity.
pub(crate) fn new_identity(
    c: &Connection,
    email: &str,
    name: &str,
    profile: &Profile,
) -> Result<String, ApiError> {
    let id = uuid::Uuid::new_v4().to_string();
    c.execute(
        "INSERT INTO identities (id, email, name, profile, created) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            id,
            email,
            name,
            serde_json::to_string(profile).map_err(internal)?,
            now()
        ],
    )
    .map_err(internal)?;
    Ok(id)
}

/// Whether somebody added or invited `email` to an organization.
pub(crate) fn expected(c: &Connection, email: &str) -> Result<bool, ApiError> {
    c.query_row(
        "SELECT COUNT(*) FROM accounts a JOIN organizations o ON o.id = a.organization
         WHERE a.email = ?1 COLLATE NOCASE AND a.identity IS NULL AND a.state <> 'left'
           AND o.deleted IS NULL",
        params![email],
        |r| r.get::<_, i64>(0),
    )
    .map(|n| n > 0)
    .map_err(internal)
}

/// Makes the members an administrator added under the confirmed `email` this identity's.
pub(crate) fn adopt(c: &Connection, identity: &str, email: &str) -> Result<(), ApiError> {
    c.execute(
        "UPDATE accounts SET identity = ?1
         WHERE email = ?2 COLLATE NOCASE AND identity IS NULL AND state = 'joined'
           AND directory IS NULL
           AND organization NOT IN
               (SELECT organization FROM accounts WHERE identity = ?1 AND state = 'joined')",
        params![identity, email],
    )
    .map(drop)
    .map_err(internal)
}

fn check_profile(p: &Profile) -> Result<(), ApiError> {
    if p.fields()
        .iter()
        .any(|f| f.chars().count() > 200 || f.chars().any(char::is_control))
    {
        return Err(bad("A field of the profile is too long"));
    }
    Ok(())
}

/// `POST /identity/create` (CLD-002): the native account of a confirmed address, signed in.
pub(crate) async fn create(
    State(s): State<AppState>,
    axum::Json(n): axum::Json<Register>,
) -> Result<Response, ApiError> {
    credentials::check_password(&n.password)?;
    check_profile(&n.profile)?;
    let password = n.password.clone();
    let stored = slowly(&s, move || {
        seized_core::config_auth::hash_password(&password)
    })
    .await?
    .map_err(internal)?;
    let open = s.open;
    let (secret, info) = change(&s, move |c| {
        let email = take_ticket(c, &n.ticket)?;
        if native_of(c, &email)?.is_some() {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "This address has an account: sign in".into(),
            ));
        }
        let company = matches!(n.start, Start::Company { .. });
        if !open && !company && !expected(c, &email)? {
            return Err(forbidden(
                "Only invited people can register here: ask your administrator for an invitation",
            ));
        }
        let name = match n.profile.name() {
            name if name.is_empty() => email.clone(),
            name => name,
        };
        let id = new_identity(c, &email, &name, &n.profile)?;
        c.execute(
            "INSERT INTO native_accounts (identity, email, password) VALUES (?1, ?2, ?3)",
            params![id, email, stored],
        )
        .map_err(internal)?;
        adopt(c, &id, &email)?;
        let started = match &n.start {
            Start::None => None,
            Start::Free { name } => Some(organizations::create_free(c, &id, name, open)?),
            Start::Company { serial, customer } => {
                Some(organizations::join_company(c, &id, serial, customer)?)
            }
        };
        let secret = begin(c, &id, "", "", None, false)?;
        if let Some(account) = started {
            c.execute(
                "UPDATE sessions SET account = ?2 WHERE hash = ?1",
                params![hash(&secret), account],
            )
            .map_err(internal)?;
        }
        let info = info_of(c, &secret)?;
        Ok((secret, info))
    })
    .await?;
    Ok(answer(&s, secret, None, info))
}

/// Starts a sign-in of `identity`: its secret. With one organization that one is chosen; a
/// program works in company organizations only (CLD-001).
pub(crate) fn begin(
    c: &Connection,
    identity: &str,
    provider: &str,
    tenant: &str,
    program: Option<&str>,
    code_needed: bool,
) -> Result<String, ApiError> {
    let accounts: Vec<String> = organizations::memberships(c, identity)?
        .into_iter()
        .filter(|m| m.deleted.is_none())
        .filter(|m| program.is_none() || m.kind == OrganizationKind::Company)
        .map(|m| m.account)
        .collect();
    if program.is_some() && accounts.is_empty() {
        return Err(forbidden(
            "The program works in company organizations, and you are in none",
        ));
    }
    let only = match accounts.as_slice() {
        [one] => Some(one),
        _ => None,
    };
    let secret = secret();
    let t = now();
    let lasts = if program.is_some() { PROGRAM } else { BROWSER };
    c.execute(
        "INSERT INTO sessions (hash, identity, account, provider, tenant, program, code_needed,
             created, expires) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            hash(&secret),
            identity,
            only,
            provider,
            tenant,
            program,
            code_needed,
            t,
            t + lasts
        ],
    )
    .map_err(internal)?;
    Ok(secret)
}

/// What sign-in `secret` shows of itself.
pub(crate) fn info_of(c: &Connection, secret: &str) -> Result<SessionInfo, ApiError> {
    let s = super::find_session(c, secret)?.ok_or_else(super::unauthorized)?;
    info(c, &s)
}

fn info(c: &Connection, s: &Session) -> Result<SessionInfo, ApiError> {
    if s.code_needed {
        return Ok(SessionInfo {
            step: Step::Code,
            identity: None,
            organization: None,
            proved: false,
        });
    }
    let identity = identity(c, &s.identity)?;
    let chosen = s.account.as_ref().and_then(|a| {
        identity
            .organizations
            .iter()
            .find(|m| m.account == *a && m.deleted.is_none())
            .map(|m| m.organization.clone())
    });
    let step = match &chosen {
        None => Step::Choose,
        Some(org) => step_for(c, s, org)?,
    };
    Ok(SessionInfo {
        step,
        identity: Some(identity),
        organization: chosen,
        proved: s.proved + super::PROOF >= now(),
    })
}

fn identity(c: &Connection, id: &str) -> Result<Identity, ApiError> {
    let (email, name, profile, picture, settings): (String, String, String, bool, String) = c
        .query_row(
            "SELECT email, name, profile, picture IS NOT NULL, settings FROM identities
             WHERE id = ?1",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .map_err(internal)?;
    let native: Option<String> = c
        .query_row(
            "SELECT email FROM native_accounts WHERE identity = ?1",
            params![id],
            |r| r.get(0),
        )
        .optional()
        .map_err(internal)?;
    let external = c
        .prepare(
            "SELECT e.id, e.provider, p.name, e.label FROM external_accounts e
             JOIN providers p ON p.key = e.provider WHERE e.identity = ?1 ORDER BY p.name, e.label",
        )
        .and_then(|mut q| {
            q.query_map(params![id], |r| {
                Ok(External {
                    id: r.get(0)?,
                    provider: r.get(1)?,
                    provider_name: r.get(2)?,
                    label: r.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()
        })
        .map_err(internal)?;
    Ok(Identity {
        id: id.to_string(),
        invitations: match &native {
            Some(e) => super::members::invitations_for(c, e)?,
            None => Vec::new(),
        },
        native: native.is_some(),
        two_factor: two_factor::enabled(c, id)?,
        organizations: organizations::memberships(c, id)?,
        email: native.unwrap_or(email),
        name,
        profile: serde_json::from_str(&profile).unwrap_or_default(),
        picture,
        external,
        settings: serde_json::from_str(&settings).unwrap_or_default(),
    })
}

/// The answer to a sign-in: a browser keeps the secret in a cookie no script reads, a program
/// gets it.
pub(crate) fn answer(
    s: &AppState,
    secret: String,
    program: Option<&str>,
    session: SessionInfo,
) -> Response {
    if program.is_some() {
        return axum::Json(SignedIn {
            session,
            secret: Some(secret),
        })
        .into_response();
    }
    let cookie = session_cookie(s, &secret, BROWSER);
    (
        [(header::SET_COOKIE, cookie)],
        axum::Json(SignedIn {
            session,
            secret: None,
        }),
    )
        .into_response()
}

/// `POST /identity/sign-in` (CLD-003).
pub(crate) async fn sign_in(
    State(s): State<AppState>,
    axum::Json(n): axum::Json<SignIn>,
) -> Result<Response, ApiError> {
    let wrong = || {
        ApiError(
            StatusCode::UNAUTHORIZED,
            "The address or the password is wrong".into(),
        )
    };
    let email = n.email.trim().to_string();
    let key = format!("sign-in:{email}");
    let k = key.clone();
    let known: Option<(String, String)> = db(&s, move |c| {
        count_attempt(c, &k)?;
        c.query_row(
            "SELECT identity, password FROM native_accounts WHERE email = ?1",
            params![email],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(internal)
    })
    .await?;
    let (identity, stored) = match known {
        Some((i, p)) => (Some(i), p),
        // An unknown address takes as long as a wrong password.
        None => (None, credentials::nobody().to_string()),
    };
    let password = n.password;
    let fits = slowly(&s, move || credentials::matches(&stored, &password)).await?;
    let identity = identity.filter(|_| fits).ok_or_else(wrong)?;
    let program = n.program.clone();
    let (secret, info) = change(&s, move |c| {
        clear_attempts(c, &key)?;
        let code = two_factor::enabled(c, &identity)?;
        let secret = begin(c, &identity, "", "", program.as_deref(), code)?;
        let info = info_of(c, &secret)?;
        Ok((secret, info))
    })
    .await?;
    Ok(answer(&s, secret, n.program.as_deref(), info))
}

/// Checks `code` as the second factor of `identity`, counting the try.
pub(crate) fn check_code(c: &Connection, identity: &str, code: &str) -> Result<(), ApiError> {
    let key = format!("code:{identity}");
    count_attempt(c, &key)?;
    two_factor::check(c, identity, code)?;
    clear_attempts(c, &key)
}

/// `POST /identity/sign-in/code`: the second factor (CLD-011).
pub(crate) async fn sign_in_code(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<Code>,
) -> Result<axum::Json<SessionInfo>, ApiError> {
    db(&s, move |c| {
        let mut s = any_session(c, &h)?;
        if s.code_needed {
            check_code(c, &s.identity, &n.code)?;
            c.execute(
                "UPDATE sessions SET code_needed = 0 WHERE hash = ?1",
                params![s.hash],
            )
            .map_err(internal)?;
            s.code_needed = false;
        }
        info(c, &s).map(axum::Json)
    })
    .await
}

/// `POST /identity/sign-out`.
pub(crate) async fn sign_out(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<Response, ApiError> {
    db(&s, move |c| {
        if let Some(secret) = secret_of(&h) {
            c.execute(
                "DELETE FROM sessions WHERE hash = ?1",
                params![hash(&secret)],
            )
            .map_err(internal)?;
        }
        Ok(())
    })
    .await?;
    Ok((
        StatusCode::NO_CONTENT,
        [(header::SET_COOKIE, session_cookie(&s, "", 0))],
    )
        .into_response())
}

/// `GET /identity`: how far the sign-in is and who it is.
pub(crate) async fn get(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<SessionInfo>, ApiError> {
    db(&s, move |c| {
        any_session(c, &h).and_then(|s| info(c, &s)).map(axum::Json)
    })
    .await
}

/// `POST /identity/organization`: works in this organization from now on (CLD-016).
pub(crate) async fn choose(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<Choose>,
) -> Result<axum::Json<SessionInfo>, ApiError> {
    change(&s, move |c| {
        let mut s = session(c, &h)?;
        let m = organizations::memberships(c, &s.identity)?
            .into_iter()
            .find(|m| m.organization == n.organization && m.deleted.is_none())
            .ok_or_else(|| not_found("You are not in this organization"))?;
        if s.program.is_some() && m.kind == OrganizationKind::Free {
            return Err(forbidden("The program works in company organizations"));
        }
        c.execute(
            "UPDATE sessions SET account = ?2 WHERE hash = ?1",
            params![s.hash, m.account],
        )
        .map_err(internal)?;
        s.account = Some(m.account);
        info(c, &s).map(axum::Json)
    })
    .await
}

/// Checks password, and code with two factors, of whoever sent `h` (CLD-010).
pub(crate) async fn check_proof(s: &AppState, h: HeaderMap, n: Proof) -> Result<Session, ApiError> {
    let (session, stored) = db(s, move |c| {
        let s = session(c, &h)?;
        let stored: String = c
            .query_row(
                "SELECT password FROM native_accounts WHERE identity = ?1",
                params![s.identity],
                |r| r.get(0),
            )
            .optional()
            .map_err(internal)?
            .ok_or_else(|| forbidden("Confirm with your linked account"))?;
        count_attempt(c, &format!("prove:{}", s.identity))?;
        Ok((s, stored))
    })
    .await?;
    let password = n.password;
    if !slowly(s, move || credentials::matches(&stored, &password)).await? {
        return Err(forbidden("The password is wrong"));
    }
    db(s, move |c| {
        if two_factor::enabled(c, &session.identity)? {
            check_code(c, &session.identity, &n.code)?;
        }
        clear_attempts(c, &format!("prove:{}", session.identity))?;
        Ok(session)
    })
    .await
}

/// `POST /identity/prove`: opens the changes to the sign-in for [`super::PROOF`] seconds
/// (CLD-010).
pub(crate) async fn prove(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<Proof>,
) -> Result<StatusCode, ApiError> {
    let session = check_proof(&s, h, n).await?;
    db(&s, move |c| {
        c.execute(
            "UPDATE sessions SET proved = ?2 WHERE hash = ?1",
            params![session.hash, now()],
        )
        .map_err(internal)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `PUT /identity/profile` (CLD-009): the name is taken over by the memberships.
pub(crate) async fn put_profile(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(p): axum::Json<Profile>,
) -> Result<StatusCode, ApiError> {
    check_profile(&p)?;
    change(&s, move |c| {
        let s = session(c, &h)?;
        let text = serde_json::to_string(&p).map_err(internal)?;
        c.execute(
            "UPDATE identities SET profile = ?2 WHERE id = ?1",
            params![s.identity, text],
        )
        .map_err(internal)?;
        let name = p.name();
        if !name.is_empty() {
            c.execute(
                "UPDATE identities SET name = ?2 WHERE id = ?1",
                params![s.identity, name],
            )
            .map_err(internal)?;
            c.execute(
                "UPDATE accounts SET name = ?2 WHERE identity = ?1 AND directory IS NULL",
                params![s.identity, name],
            )
            .map_err(internal)?;
        }
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// The largest profile picture, in bytes: the page sends it cropped to a small square.
const PICTURE: usize = 512 << 10;

/// The type of picture `bytes`, when it is one the pages show.
fn picture_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else {
        None
    }
}

/// `PUT /identity/picture` (CLD-009); an empty body removes it.
pub(crate) async fn put_picture(
    State(s): State<AppState>,
    h: HeaderMap,
    body: Bytes,
) -> Result<StatusCode, ApiError> {
    if body.len() > PICTURE || (!body.is_empty() && picture_type(&body).is_none()) {
        return Err(bad(
            "The picture must be a PNG or JPEG file of at most 512 KB",
        ));
    }
    db(&s, move |c| {
        let s = session(c, &h)?;
        let picture = (!body.is_empty()).then_some(body.as_ref());
        c.execute(
            "UPDATE identities SET picture = ?2 WHERE id = ?1",
            params![s.identity, picture],
        )
        .map_err(internal)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `GET /identity/picture`.
pub(crate) async fn get_picture(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<Response, ApiError> {
    let picture: Option<Vec<u8>> = db(&s, move |c| {
        let s = session(c, &h)?;
        c.query_row(
            "SELECT picture FROM identities WHERE id = ?1",
            params![s.identity],
            |r| r.get(0),
        )
        .map_err(internal)
    })
    .await?;
    let picture = picture.ok_or_else(|| not_found("There is no picture"))?;
    let kind = picture_type(&picture).unwrap_or("application/octet-stream");
    Ok((
        [
            (header::CONTENT_TYPE, kind),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::CACHE_CONTROL, "private, no-cache"),
        ],
        picture,
    )
        .into_response())
}

/// `PUT /identity/settings` (CLD-013).
pub(crate) async fn put_settings(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<Settings>,
) -> Result<StatusCode, ApiError> {
    n.check().map_err(bad)?;
    db(&s, move |c| {
        let s = session(c, &h)?;
        c.execute(
            "UPDATE identities SET settings = ?2 WHERE id = ?1",
            params![s.identity, serde_json::to_string(&n).map_err(internal)?],
        )
        .map_err(internal)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// The language identity `id` reads mails in.
pub(crate) fn language(c: &Connection, id: &str) -> Result<String, ApiError> {
    let settings: Option<String> = c
        .query_row(
            "SELECT settings FROM identities WHERE id = ?1",
            params![id],
            |r| r.get(0),
        )
        .optional()
        .map_err(internal)?;
    Ok(settings
        .and_then(|s| serde_json::from_str::<Settings>(&s).ok())
        .unwrap_or_default()
        .language)
}
