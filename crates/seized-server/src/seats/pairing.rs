//! The standby server (SYS-028): the primary server tells it every few seconds what it needs
//! to stand in, and it stands in when the primary server falls silent.
//!
//! * What the primary server told holds for 30 days; every contact begins them anew.
//! * It gives out seats for seven days at most.
//! * After a day or more of that it is locked for a day: it takes nothing over and may not
//!   stand in. The specification leaves the length open.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::post;
use axum::{Json, Router};
use seized_core::seats::{
    Action, Configuration, Failover, Health, Loan, PROTOCOL, Pairing, PrimaryServer, Refusal, Role,
    Seats, Session, address, takes_secrets,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::state::Stored;
use super::{API, App, Inner, No, Shared, bad, bearer, same_secret};

const DAY: i64 = 86_400;
/// How long the standby server may stand in after the last contact.
const VALID: i64 = 30 * DAY;
/// The longest it gives out seats in one go.
const SERVES: i64 = 7 * DAY;
/// Serving this long locks it, and for this long.
const LOCKS_AFTER: i64 = DAY;
const LOCK: i64 = DAY;
/// So many silent rhythms and the primary server counts as gone.
const SILENT: u32 = 3;
/// How long the other server may take to answer.
const PATIENCE: Duration = Duration::from_secs(5);
/// The path of the standby server's requests from the primary server.
const PAIR: &str = "/pair/v1";

/// What the primary server hands over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Replica {
    configuration: Configuration,
    accounts: BTreeMap<String, String>,
    loans: Vec<Loan>,
    sessions: Vec<Session>,
}

/// What a standby server keeps about its part.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Standby {
    /// The primary server, as programs reach it.
    primary: String,
    replica: Option<Replica>,
    valid_until: Option<i64>,
    serving_since: Option<i64>,
    locked_until: Option<i64>,
    /// Loans given out or extended while it stood in, and those that came back: the primary
    /// server has to hear of them.
    lent: Vec<Loan>,
    returned: Vec<String>,
}

/// What is only known while the server runs.
#[derive(Default)]
pub(super) struct Runtime {
    /// Where programs find the standby server.
    pub programs_go_to: String,
    /// The last contact with the other server.
    heard: Option<Instant>,
    /// Whether the primary server answered when last asked.
    primary_answers: Option<bool>,
    told: Told,
    /// The loans taken over with the last answer.
    taken: Vec<String>,
    error: String,
}

/// The primary server's message.
#[derive(Serialize, Deserialize)]
struct Tell {
    protocol: u32,
    version: String,
    /// None while the function is switched off: the standby server then stays idle.
    replica: Option<Replica>,
    /// What it has taken over from the last answer.
    taken: Vec<String>,
}

/// The standby server's answer.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Told {
    valid_until: Option<i64>,
    locked_until: Option<i64>,
    lent: Vec<Loan>,
    returned: Vec<String>,
    /// How programs reach it: at the host the primary server knows.
    scheme: String,
    port: u16,
}

/// The other server's address, which has to be encrypted or on this computer.
pub(super) fn peer_address(text: &str) -> Result<String, String> {
    let a = address(text)?;
    if takes_secrets(&a) {
        Ok(a)
    } else {
        Err("The two servers speak over HTTPS: give the address as https://host:port".into())
    }
}

/// Asks the other server; what it answers, or why it does not.
fn call<T: DeserializeOwned>(
    url: &str,
    key: &str,
    body: Option<&impl Serialize>,
) -> Result<T, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        // The secret goes to the other server and to nobody else.
        .proxy(None)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(PATIENCE))
        .tls_config(
            ureq::tls::TlsConfig::builder()
                // A company's own authority is in the system's store.
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into();
    let answer = match body {
        Some(b) => agent
            .post(url)
            .header("Authorization", &format!("Bearer {key}"))
            .send_json(b),
        None => agent.get(url).call(),
    };
    let mut answer = answer.map_err(|e| e.to_string())?;
    if !answer.status().is_success() {
        let said = answer
            .body_mut()
            .read_json::<seized_core::seats::Refused>()
            .map(|r| r.error);
        return Err(said.unwrap_or_else(|_| answer.status().to_string()));
    }
    answer
        .body_mut()
        .with_config()
        .limit(16 << 20)
        .read_json()
        .map_err(|e| e.to_string())
}

impl Stored {
    /// What a standby server uses: the primary server's configuration, with its own limits of
    /// borrowing and its own log.
    pub(super) fn adopt(&mut self) {
        let own = self.applied.clone();
        let from = match &self.standby.replica {
            Some(r) => r.configuration.clone(),
            None => Configuration::default(),
        };
        self.published = Configuration {
            max_borrowing_computers: own.max_borrowing_computers,
            max_borrow_days: own.max_borrow_days,
            borrow_per_computer: own.borrow_per_computer,
            log_directory: own.log_directory,
            keep: own.keep,
            reporting: own.reporting,
            open_monitor: own.open_monitor,
            ..from
        };
    }
}

impl Inner {
    /// Whether this server gives out seats at `now`.
    pub(super) fn serving(&self, now: i64) -> bool {
        self.stored.role == Role::Primary
            || self.stored.standby.serving_since.is_some_and(|t| {
                now < t + SERVES && self.stored.standby.valid_until.is_some_and(|v| now < v)
            })
    }

    /// Keeps the loans as they are now; `before` they were changed.
    pub(super) fn note_loans(&mut self, before: &[Loan]) {
        let now = &self.seats.loans;
        self.stored.loans = now.clone();
        if self.stored.role == Role::Primary {
            return;
        }
        let s = &mut self.stored.standby;
        for l in now.iter().filter(|l| !before.contains(l)) {
            s.lent.retain(|o| o.id != l.id);
            s.lent.push(l.clone());
        }
        for l in before {
            if !now.iter().any(|n| n.id == l.id) {
                s.lent.retain(|o| o.id != l.id);
                s.returned.push(l.id.clone());
            }
        }
    }

    pub(super) fn pairing_shown(&self, now: i64) -> Pairing {
        let r = &self.pairing;
        let s = &self.stored.standby;
        match self.stored.role {
            Role::Primary => Pairing {
                other: self.stored.published.standby.clone(),
                connected: r.heard.is_some() && r.error.is_empty(),
                valid_until: r.told.valid_until,
                serving_since: None,
                locked_until: r.told.locked_until.filter(|t| now < *t),
                error: r.error.clone(),
            },
            Role::Standby => Pairing {
                other: s.primary.clone(),
                connected: r.primary_answers == Some(true),
                valid_until: s.valid_until,
                serving_since: s.serving_since,
                locked_until: s.locked_until.filter(|t| now < *t),
                error: r.error.clone(),
            },
        }
    }
}

impl Shared {
    /// Refuses unless this standby server serves, or may begin to now.
    pub(super) fn must_serve(&self, i: &mut Inner, now: i64) -> Result<(), No> {
        if i.serving(now) {
            return Ok(());
        }
        let s = &i.stored.standby;
        let silent = i
            .pairing
            .heard
            .is_none_or(|t| t.elapsed() > self.options.rhythm * SILENT);
        let may = s.serving_since.is_none()
            && silent
            && i.pairing.primary_answers == Some(false)
            && s.valid_until.is_some_and(|v| now < v)
            && s.locked_until.is_none_or(|t| now >= t);
        let Some(r) = s
            .replica
            .clone()
            .filter(|r| may && r.configuration.failover == Failover::On)
        else {
            return Err(Refusal::Standby.into());
        };
        i.stored.standby.serving_since = Some(now);
        i.stored.adopt();
        i.stored.accounts = r.accounts;
        // What came back or was lent here and the primary server does not know of yet.
        let changes = &i.stored.standby;
        let mut loans: Vec<Loan> = r
            .loans
            .into_iter()
            .filter(|l| !changes.returned.contains(&l.id))
            .filter(|l| !changes.lent.iter().any(|o| o.id == l.id))
            .collect();
        loans.extend(changes.lent.iter().cloned());
        i.stored.loans = loans.clone();
        i.seats = Seats::new(i.stored.published.clone(), loans);
        // The programs' own sessions go on.
        i.seats.sessions = r.sessions;
        i.seats.sessions.iter_mut().for_each(|s| s.seen = now);
        i.seats.server_event(Action::ServerStart, now);
        i.stored.save(&self.dir)?;
        self.write_log(i);
        eprintln!("seized-server seats: the primary server is silent; this standby server serves");
        Ok(())
    }

    /// One round with the other server.
    pub(super) fn tell_standby(&self) {
        let (role, to) = {
            let i = self.inner();
            let to = match i.stored.role {
                Role::Primary => i.stored.published.standby.clone(),
                Role::Standby => i.stored.standby.primary.clone(),
            };
            (i.stored.role, to)
        };
        if to.trim().is_empty() {
            return;
        }
        match role {
            Role::Primary => self.tell(&to),
            Role::Standby => self.listen(&to),
        }
    }

    /// The standby server looks whether the primary server is there, and stops when its time
    /// is over.
    fn listen(&self, primary: &str) {
        let answers = address(primary)
            .and_then(|a| call::<Health>(&format!("{a}{API}/health"), "", None::<&()>));
        let now = self.now();
        let mut i = self.inner();
        i.pairing.primary_answers = Some(answers.is_ok());
        i.pairing.error = answers.err().unwrap_or_default();
        if i.stored.standby.serving_since.is_some()
            && !i.serving(now)
            && !i.seats.sessions.is_empty()
        {
            i.seats.sessions.clear();
            i.seats.server_event(Action::ServerStop, now);
            self.write_log(&mut i);
        }
    }

    /// The primary server tells the standby server at `to` how things are.
    fn tell(&self, to: &str) {
        let (tell, key) = {
            let i = self.inner();
            let c = &i.stored.published;
            let replica = (c.failover == Failover::On).then(|| Replica {
                configuration: c.clone(),
                accounts: i.stored.accounts.clone(),
                loans: i.seats.loans.clone(),
                sessions: i.seats.sessions.clone(),
            });
            let tell = Tell {
                protocol: PROTOCOL,
                version: env!("CARGO_PKG_VERSION").into(),
                replica,
                taken: i.pairing.taken.clone(),
            };
            (tell, i.stored.pairing.clone())
        };
        let answer = peer_address(to).and_then(|a| {
            Ok((
                call::<Told>(&format!("{a}{PAIR}/tell"), &key, Some(&tell))?,
                a,
            ))
        });
        let mut i = self.inner();
        let (told, at) = match answer {
            Ok(a) => a,
            Err(e) => {
                i.pairing.error = e;
                return;
            }
        };
        i.pairing.heard = Some(Instant::now());
        i.pairing.error.clear();
        let host = at
            .split_once("://")
            .and_then(|(_, r)| r.rsplit_once(':'))
            .map_or("", |(h, _)| h);
        i.pairing.programs_go_to = format!("{}://{host}:{}", told.scheme, told.port);
        // The loans of the time it stood in become this server's.
        i.pairing.taken = told
            .lent
            .iter()
            .map(|l| l.id.clone())
            .chain(told.returned.iter().cloned())
            .collect();
        if !i.pairing.taken.is_empty() {
            let loans = &mut i.seats.loans;
            loans.retain(|l| {
                !told.returned.contains(&l.id) && !told.lent.iter().any(|o| o.id == l.id)
            });
            loans.extend(told.lent.iter().cloned());
            i.stored.loans = i.seats.loans.clone();
            if let Err(e) = i.stored.save(&self.dir) {
                eprintln!("seized-server seats: {e}");
                // Told again, they are taken again.
                i.pairing.taken.clear();
            }
        }
        i.pairing.told = told;
    }
}

fn must_be_paired(s: &Shared, h: &HeaderMap) -> Result<(), No> {
    if same_secret(&s.inner().stored.pairing, bearer(h)) {
        return Ok(());
    }
    Err(No(
        StatusCode::UNAUTHORIZED,
        None,
        "The pairing code is not this standby server's".into(),
    ))
}

/// `POST /pair/v1/tell`: the primary server is there.
async fn hear(State(s): State<App>, h: HeaderMap, Json(t): Json<Tell>) -> Result<Json<Told>, No> {
    must_be_paired(&s, &h)?;
    let now = s.now();
    let mut i = s.inner();
    i.pairing.heard = Some(Instant::now());
    if let Some(since) = i.stored.standby.serving_since.take() {
        // The programs find back to the primary server by themselves.
        i.seats.sessions.clear();
        i.seats.server_event(Action::ServerStop, now);
        s.write_log(&mut i);
        if now - since >= LOCKS_AFTER {
            i.stored.standby.locked_until = Some(now + LOCK);
        }
        i.stored.save(&s.dir)?;
    }
    if t.protocol != PROTOCOL || t.version != env!("CARGO_PKG_VERSION") {
        return Err(No(
            StatusCode::CONFLICT,
            Some(Refusal::Version),
            format!(
                "The standby server is of version {}, the primary server of {}",
                env!("CARGO_PKG_VERSION"),
                t.version
            ),
        ));
    }
    let own = &mut i.stored.standby;
    own.lent.retain(|l| !t.taken.contains(&l.id));
    own.returned.retain(|l| !t.taken.contains(l));
    if own.locked_until.is_none_or(|l| now >= l) {
        own.locked_until = None;
        own.valid_until = Some(now + VALID);
        match t.replica {
            Some(r) => own.replica = Some(r),
            None => {
                if let Some(r) = &mut own.replica {
                    r.configuration.failover = Failover::Off;
                }
            }
        }
        i.stored.adopt();
        i.seats.configuration = i.stored.published.clone();
    }
    i.stored.save(&s.dir)?;
    let own = &i.stored.standby;
    Ok(Json(Told {
        valid_until: own.valid_until,
        locked_until: own.locked_until,
        lent: own.lent.clone(),
        returned: own.returned.clone(),
        scheme: s.scheme.into(),
        port: s.port,
    }))
}

/// `POST /pair/v1/leave`: the primary server has no use for this standby server any more.
async fn leave(State(s): State<App>, h: HeaderMap, Json(()): Json<()>) -> Result<Json<()>, No> {
    must_be_paired(&s, &h)?;
    let mut i = s.inner();
    i.stored.standby = Standby::default();
    i.stored.pairing.clear();
    i.seats.sessions.clear();
    i.stored.save(&s.dir)?;
    Ok(Json(()))
}

/// `POST /pair/v1/test`: whether the two belong together.
async fn tested(
    State(s): State<App>,
    h: HeaderMap,
    Json(()): Json<()>,
) -> Result<Json<String>, No> {
    must_be_paired(&s, &h)?;
    Ok(Json(s.name.clone()))
}

pub(super) fn routes(s: App) -> Router {
    let pair = Router::new()
        .route("/tell", post(hear))
        .route("/leave", post(leave))
        .route("/test", post(tested))
        .layer(axum::extract::DefaultBodyLimit::max(16 << 20))
        .with_state(s);
    Router::new().nest(PAIR, pair)
}

async fn slowly<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, No> {
    let done = tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?;
    done.map_err(bad)
}

/// `POST /admin/standby/test`: tries the connection to the server at an address; its name.
pub(super) async fn test(State(s): State<App>, Json(to): Json<String>) -> Result<Json<String>, No> {
    let (role, key) = {
        let i = s.inner();
        (i.stored.role, i.stored.pairing.clone())
    };
    let name = slowly(move || match role {
        Role::Primary => call(
            &format!("{}{PAIR}/test", peer_address(&to)?),
            &key,
            Some(&()),
        ),
        Role::Standby => {
            let h: Health = call(&format!("{}{API}/health", address(&to)?), "", None::<&()>)?;
            if h.role == Role::Primary {
                Ok(h.name)
            } else {
                Err("This is a standby server too".into())
            }
        }
    })
    .await?;
    Ok(Json(name))
}

/// `POST /admin/standby/sign-out`: "Switch off and sign out from the standby". The standby
/// server has to be in reach; another one gets a pairing code of its own.
pub(super) async fn sign_out(State(s): State<App>) -> Result<StatusCode, No> {
    let (role, to, key) = {
        let i = s.inner();
        let to = i.stored.published.standby.clone();
        (i.stored.role, to, i.stored.pairing.clone())
    };
    if role == Role::Standby || to.is_empty() {
        return Err(bad("There is no standby server"));
    }
    slowly(move || {
        call::<()>(
            &format!("{}{PAIR}/leave", peer_address(&to)?),
            &key,
            Some(&()),
        )
    })
    .await?;
    let mut i = s.inner();
    let stored = &mut i.stored;
    for c in [&mut stored.applied, &mut stored.published] {
        c.failover = Failover::Off;
        c.standby.clear();
    }
    stored.pairing = crate::secret();
    i.seats.configuration = i.stored.published.clone();
    i.pairing = Runtime::default();
    i.stored.save(&s.dir)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `PUT /admin/primary`: the standby server is told its primary server.
pub(super) async fn set_primary(
    State(s): State<App>,
    Json(p): Json<PrimaryServer>,
) -> Result<StatusCode, No> {
    let to = address(&p.address).map_err(bad)?;
    let mut i = s.inner();
    if i.stored.role == Role::Primary {
        return Err(bad("This is a primary server"));
    }
    let code = p.code.trim();
    if !code.is_empty() {
        if code.len() < 32 {
            return Err(bad("This is no pairing code"));
        }
        i.stored.pairing = code.to_string();
    }
    if i.stored.standby.primary != to {
        // What another primary server told is not this one's.
        i.stored.standby = Standby {
            primary: to,
            ..Default::default()
        };
        i.seats.sessions.clear();
    }
    i.pairing = Runtime::default();
    i.stored.save(&s.dir)?;
    Ok(StatusCode::NO_CONTENT)
}
