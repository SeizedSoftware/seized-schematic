//! The administrator's side of the seat server (SYS-020, SYS-021, SYS-024 to SYS-026).

use std::collections::HashMap;
use std::net::IpAddr;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use axum::extract::{Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use axum::{Extension, Json};
use seized_core::config_auth::{hash_password, password_matches};
use seized_core::seats::{
    AccountChange, Administration, Borrowing, Configuration, ConfirmRequest, Confirmation,
    DirectoryEntry, Excerpt, Failover, Password, Principal, Refusal, Role,
};
use seized_store::project_file::{Environment, SystemEnv};
use seized_store::seat_log;

use super::state::Stored;
use super::{App, No, Way, bad, bearer};

/// How long an administrator stays signed in, in seconds.
const SIGNED_IN: i64 = 8 * 3600;
/// Wrong passwords an address may give before it has to wait.
const FREE_GUESSES: u32 = 5;
const LONGEST_WAIT: i64 = 15 * 60;
/// The shortest password an administrator may choose.
const SHORTEST: usize = 10;

/// Wrong passwords of an address: how many, and when the last one came.
type Guesses = HashMap<IpAddr, (u32, i64)>;

/// Checks passwords, slows down who guesses them, and knows who is signed in. The reporting
/// service has one of its own.
pub struct PasswordGate {
    guesses: Mutex<Guesses>,
    /// The hashes of the secrets given out, with when each ends.
    signed_in: Mutex<HashMap<String, i64>>,
    /// Hashing takes 19 MiB each.
    turns: tokio::sync::Semaphore,
}

impl Default for PasswordGate {
    fn default() -> Self {
        PasswordGate {
            guesses: Mutex::default(),
            signed_in: Mutex::default(),
            turns: tokio::sync::Semaphore::new(4),
        }
    }
}

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl PasswordGate {
    /// How long an address waits after `n` wrong passwords.
    fn wait(n: u32) -> i64 {
        match n.checked_sub(FREE_GUESSES) {
            None => 0,
            Some(over) => (1_i64 << over.min(20)).min(LONGEST_WAIT),
        }
    }

    /// Whether `password` is the one of `hash`, asked from `from`.
    pub(super) async fn check(
        &self,
        from: IpAddr,
        now: i64,
        hash: String,
        password: String,
    ) -> Result<(), No> {
        let too_early = || {
            No(
                StatusCode::TOO_MANY_REQUESTS,
                None,
                "Too many wrong passwords: try again later".into(),
            )
        };
        let turn = self.turns.acquire().await.map_err(|e| e.to_string())?;
        {
            // Counted before it is checked, so that many at once are no way around the wait.
            let mut all = locked(&self.guesses);
            let g = all.entry(from).or_insert((0, 0));
            if now < g.1 + Self::wait(g.0) {
                return Err(too_early());
            }
            *g = (g.0 + 1, now);
        }
        let right = tokio::task::spawn_blocking(move || password_matches(&hash, &password))
            .await
            .map_err(|e| e.to_string())?;
        drop(turn);
        if !right {
            return Err(Refusal::Password.into());
        }
        locked(&self.guesses).remove(&from);
        Ok(())
    }

    /// Signs somebody in; their secret.
    pub(super) fn sign_in(&self, now: i64) -> String {
        let secret = crate::secret();
        locked(&self.signed_in).insert(crate::hash(&secret), now + SIGNED_IN);
        secret
    }

    pub(super) fn signed_in(&self, secret: &str, now: i64) -> bool {
        !secret.is_empty()
            && locked(&self.signed_in)
                .get(&crate::hash(secret))
                .is_some_and(|until| now < *until)
    }

    fn sign_out(&self, secret: &str) {
        locked(&self.signed_in).remove(&crate::hash(secret));
    }

    /// Ends every sign-in but the one of `secret`.
    fn end_others(&self, secret: &str) {
        let keep = crate::hash(secret);
        locked(&self.signed_in).retain(|h, _| *h == keep);
    }

    pub(super) fn tidy(&self, now: i64) {
        locked(&self.signed_in).retain(|_, until| now < *until);
        locked(&self.guesses).retain(|_, (_, last)| now < *last + LONGEST_WAIT);
    }
}

/// Lets only a signed-in administrator through, and only where the sign-in cannot be overheard.
pub(super) async fn must_be_signed_in(
    State(s): State<App>,
    Extension(way): Extension<Way>,
    r: Request,
    next: Next,
) -> Result<Response, No> {
    way.must_be_safe()?;
    if !s.gate.signed_in(bearer(r.headers()), s.now()) {
        return Err(No(
            StatusCode::UNAUTHORIZED,
            None,
            "Enter the administrator's password".into(),
        ));
    }
    Ok(next.run(r).await)
}

/// `POST /sign-in`: the secret for the administrator's requests.
pub(super) async fn sign_in(
    State(s): State<App>,
    Extension(way): Extension<Way>,
    Json(p): Json<Password>,
) -> Result<Json<String>, No> {
    way.must_be_safe()?;
    let hash = s.inner().stored.password.clone();
    let now = s.now();
    s.gate.check(way.from, now, hash, p.password).await?;
    Ok(Json(s.gate.sign_in(now)))
}

pub(super) async fn sign_out(State(s): State<App>, h: HeaderMap) -> StatusCode {
    s.gate.sign_out(bearer(&h));
    StatusCode::NO_CONTENT
}

async fn hashed(password: String) -> Result<String, No> {
    if password.chars().count() < SHORTEST {
        return Err(bad(format!(
            "A password has at least {SHORTEST} characters"
        )));
    }
    let hash = tokio::task::spawn_blocking(move || hash_password(&password))
        .await
        .map_err(|e| e.to_string())??;
    Ok(hash)
}

/// `POST /admin/password`: a new password for the old one. Everybody else is signed out.
pub(super) async fn change_password(
    State(s): State<App>,
    Extension(way): Extension<Way>,
    h: HeaderMap,
    Json(p): Json<Password>,
) -> Result<StatusCode, No> {
    let old = s.inner().stored.password.clone();
    s.gate.check(way.from, s.now(), old, p.password).await?;
    let new = hashed(p.new).await?;
    let mut i = s.inner();
    i.stored.password = new;
    i.stored.save(&s.dir)?;
    s.gate.end_others(bearer(&h));
    Ok(StatusCode::NO_CONTENT)
}

/// `GET /admin/state`: what the administration tool shows.
pub(super) async fn administration(State(s): State<App>) -> Json<Administration> {
    let i = s.inner();
    let primary = i.stored.role == Role::Primary;
    Json(Administration {
        role: i.stored.role,
        configuration: i.stored.applied.clone(),
        unpublished: primary && i.stored.applied != i.stored.published,
        accounts: i.stored.accounts.keys().cloned().collect(),
        requests: i.stored.requests.clone(),
        pairing: i.pairing_shown(s.now()),
        pairing_code: if primary {
            i.stored.pairing.clone()
        } else {
            String::new()
        },
        problems: i.problems.clone(),
    })
}

/// `PUT /admin/configuration`: kept, and not used before it is published.
pub(super) async fn apply(
    State(s): State<App>,
    Json(c): Json<Configuration>,
) -> Result<StatusCode, No> {
    c.check().map_err(bad)?;
    if !c.standby.trim().is_empty() {
        super::pairing::peer_address(&c.standby).map_err(bad)?;
    }
    if c.failover == Failover::On && s.inner().stored.role == Role::Standby {
        return Err(bad("A standby server has none of its own"));
    }
    let mut i = s.inner();
    i.stored.applied = c;
    i.stored.save(&s.dir)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /admin/publish`: "Update service". Programs see it at their next choice; who has a
/// seat keeps it.
pub(super) async fn publish(State(s): State<App>) -> Result<StatusCode, No> {
    let now = s.now();
    let mut i = s.inner();
    match i.stored.role {
        Role::Primary => i.stored.published = i.stored.applied.clone(),
        // The rest is the primary server's to say.
        Role::Standby => i.stored.adopt(),
    }
    i.seats.configuration = i.stored.published.clone();
    i.stored.save(&s.dir)?;
    if i.serving(now) {
        i.seats.tidy(now);
        s.write_log(&mut i);
    }
    Ok(StatusCode::NO_CONTENT)
}

/// `PUT /admin/accounts`: a user the directory does not know, with a password of this server's
/// own.
pub(super) async fn change_account(
    State(s): State<App>,
    Json(a): Json<AccountChange>,
) -> Result<StatusCode, No> {
    let name = a.name.trim().to_string();
    if name.is_empty() || name.len() > super::NAME {
        return Err(bad("Enter the user's or group's name"));
    }
    let hash = match a.password {
        Some(p) => Some(hashed(p).await?),
        None => None,
    };
    let mut i = s.inner();
    if i.stored.role == Role::Standby {
        return Err(bad("The accounts are kept on the primary server"));
    }
    if let Some(old) = i.stored.account(&name).map(|(n, _)| n.to_string()) {
        i.stored.accounts.remove(&old);
    }
    if let Some(hash) = hash {
        i.stored.accounts.insert(name, hash);
    }
    i.stored.save(&s.dir)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /admin/requests/done`: a request for modules is answered.
pub(super) async fn request_done(
    State(s): State<App>,
    Json(id): Json<String>,
) -> Result<StatusCode, No> {
    let mut i = s.inner();
    i.stored.requests.retain(|r| r.id != id);
    i.stored.save(&s.dir)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /admin/confirm`: lends to a computer without a connection by its request file.
pub(super) async fn confirm(
    State(s): State<App>,
    Json(c): Json<ConfirmRequest>,
) -> Result<Json<Confirmation>, No> {
    let r = &c.request;
    if r.seat_request != seized_core::seats::FORMAT {
        return Err(Refusal::Version.into());
    }
    let long = |t: &str| t.trim().is_empty() || t.len() > super::NAME;
    // The number becomes the loan's secret, so it has to be as good as one made here.
    if long(&r.user) || long(&r.computer) || long(&r.number) || r.number.len() < 32 {
        return Err(bad("This is no request file"));
    }
    let who = s.known(&r.user, &r.computer).await?;
    let loan = s.seats(|seats, now| {
        if !r.extend.is_empty() {
            return seats.extend(&who, &r.extend, c.days, c.ignore_rights, now);
        }
        // The same file twice would lend twice.
        if seats.loans.iter().any(|l| l.id == r.number) {
            return Err(Refusal::BorrowNotPossible);
        }
        let ask = Borrowing {
            id: r.number.clone(),
            bundle: c.bundle,
            modules: c.modules.clone(),
            days: c.days,
            ignore_rights: c.ignore_rights,
        };
        seats.borrow(&who, &ask, now)
    })?;
    Ok(Json(Confirmation {
        seat_confirmation: seized_core::seats::FORMAT,
        number: r.number.clone(),
        loan: s.lent(loan),
    }))
}

/// `POST /admin/directory`: the server's users and groups with a text in their name.
pub(super) async fn directory(
    State(s): State<App>,
    Json(find): Json<String>,
) -> Result<Json<Vec<DirectoryEntry>>, No> {
    let s = Arc::clone(&s);
    let found = tokio::task::spawn_blocking(move || s.groups.directory().entries(&find))
        .await
        .map_err(|e| e.to_string())?
        .map_err(bad)?;
    let entry = |e: seized_store::os_directory::Entry| DirectoryEntry {
        principal: if e.group {
            Principal::Group(e.name)
        } else {
            Principal::User(e.name)
        },
        description: e.description,
    };
    Ok(Json(found.into_iter().map(entry).collect()))
}

/// The first and the last second a report covers.
#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(super) struct Span {
    pub from: i64,
    pub to: i64,
}

/// What the server of data directory `dir` logged from second `from` to second `to`.
pub(super) fn excerpt(stored: &Stored, dir: &Path, from: i64, to: i64) -> Result<Excerpt, String> {
    Ok(Excerpt {
        server: SystemEnv.host(),
        version: env!("CARGO_PKG_VERSION").into(),
        until: stored.published.until.clone().unwrap_or_default(),
        records: seat_log::read(&stored.log_dir(dir), from, to)?,
    })
}

/// `POST /admin/log`: the usage log of a period, for a report.
pub(super) async fn log(State(s): State<App>, Json(p): Json<Span>) -> Result<Json<Excerpt>, No> {
    let stored = s.inner().stored.clone();
    let dir = s.dir.clone();
    let all = tokio::task::spawn_blocking(move || excerpt(&stored, &dir, p.from, p.to))
        .await
        .map_err(|e| e.to_string())??;
    Ok(Json(all))
}
