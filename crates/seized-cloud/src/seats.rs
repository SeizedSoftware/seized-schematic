//! The seat server's clients (T14.32, ADR-0307): the calls of the program, of the
//! administration tool and of the monitor, and a seat that is held for as long as a program
//! runs ([`Seat`]).

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use seized_core::seats::{
    AccountChange, Administration, BorrowRequest, Caller, Choice, Configuration, ConfirmRequest,
    Confirmation, DirectoryEntry, Excerpt, Health, Lent, Overview, PROTOCOL, Password,
    PrimaryServer, Refusal, Refused, RequestFile, StartRequest, Started, address, takes_secrets,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::json;

/// How long a seat server may take: the person waits for some of the answers.
const PATIENCE: Duration = Duration::from_secs(10);
/// The longest pause between two tries to get a lost seat back.
const RETRY: Duration = Duration::from_secs(10);

/// Why a seat server did not do what was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    /// What the server said no with; none when it did not answer, or answered otherwise.
    pub why: Option<Refusal>,
    pub text: String,
    /// Nothing answered.
    pub unreachable: bool,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

impl From<String> for Error {
    fn from(text: String) -> Error {
        Error {
            why: None,
            text,
            unreachable: false,
        }
    }
}

impl From<Error> for String {
    fn from(e: Error) -> String {
        e.text
    }
}

/// Calls `method` at `url`; the answer's body, empty for one without.
fn call(
    method: &str,
    url: &str,
    secret: &str,
    body: Option<&impl Serialize>,
) -> Result<Vec<u8>, Error> {
    let agent: ureq::Agent = crate::network::agent(url)?
        .timeout_global(Some(PATIENCE))
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .into();
    let mut request = ureq::http::Request::builder().method(method).uri(url);
    if !secret.is_empty() {
        request = request.header("Authorization", format!("Bearer {secret}"));
    }
    let data = match body {
        Some(b) => {
            request = request.header("Content-Type", "application/json");
            serde_json::to_vec(b).map_err(|e| e.to_string())?
        }
        None => Vec::new(),
    };
    let request = request.body(data).map_err(|e| e.to_string())?;
    let mut answer = agent.run(request).map_err(|e| Error {
        why: None,
        text: format!("The seat server does not answer: {e}"),
        unreachable: true,
    })?;
    let status = answer.status();
    let body = answer
        .body_mut()
        .with_config()
        .limit(64 << 20)
        .read_to_vec()
        .map_err(|e| e.to_string())?;
    if status.is_success() {
        return Ok(body);
    }
    match serde_json::from_slice::<Refused>(&body) {
        Ok(r) => Err(Error {
            why: r.why,
            text: r.error,
            unreachable: false,
        }),
        // A proxy in between, say, whose server is away.
        Err(_) => Err(Error {
            why: None,
            text: format!("This is no seat server, or it is out of order ({status})"),
            unreachable: status.is_server_error(),
        }),
    }
}

fn read<T: DeserializeOwned>(body: &[u8]) -> Result<T, Error> {
    serde_json::from_slice(body)
        .map_err(|e| format!("The seat server is of a version that does not fit: {e}").into())
}

/// The calls to one seat server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Client {
    url: String,
}

impl Client {
    /// The server at `text` (`host:port`).
    pub fn new(text: &str) -> Result<Client, Error> {
        Ok(Client {
            url: address(text)?,
        })
    }

    pub fn url(&self) -> &str {
        &self.url
    }

    fn ask<T: DeserializeOwned>(
        &self,
        path: &str,
        secret: &str,
        body: &impl Serialize,
    ) -> Result<T, Error> {
        read(&self.send("POST", path, secret, Some(body))?)
    }

    fn send(
        &self,
        method: &str,
        path: &str,
        secret: &str,
        body: Option<&impl Serialize>,
    ) -> Result<Vec<u8>, Error> {
        call(
            method,
            &format!("{}/seats/v1{path}", self.url),
            secret,
            body,
        )
    }

    /// A password leaves this computer encrypted only.
    fn may_carry(&self, password: bool) -> Result<(), Error> {
        if password && !takes_secrets(&self.url) {
            return Err("The password would go over the network unencrypted: the seat server needs a certificate (https://)"
                .to_string()
                .into());
        }
        Ok(())
    }

    pub fn health(&self) -> Result<Health, Error> {
        let h: Health = read(&self.send("GET", "/health", "", None::<&()>)?)?;
        if h.protocol != PROTOCOL {
            return Err(Error {
                why: Some(Refusal::Version),
                text: Refusal::Version.text().into(),
                unreachable: false,
            });
        }
        Ok(h)
    }

    /// The bundles `c` may start.
    pub fn choices(&self, c: &Caller) -> Result<Vec<Choice>, Error> {
        self.may_carry(c.password.is_some())?;
        self.ask("/choices", "", c)
    }

    fn start(&self, r: &StartRequest) -> Result<Started, Error> {
        self.may_carry(r.caller.password.is_some())?;
        self.ask("/start", "", r)
    }

    fn beat(&self, session: &str) -> Result<(), Error> {
        self.send("POST", "/beat", session, None::<&()>).map(drop)
    }

    fn occupy(&self, session: &str, module: &str) -> Result<(), Error> {
        self.send(
            "POST",
            "/occupy",
            session,
            Some(&json!({ "module": module })),
        )
        .map(drop)
    }

    fn release(&self, session: &str) -> Result<(), Error> {
        self.send("POST", "/release", session, None::<&()>)
            .map(drop)
    }

    /// Borrows modules, or extends a loan.
    pub fn borrow(&self, r: &BorrowRequest) -> Result<Lent, Error> {
        self.may_carry(r.caller.password.is_some())?;
        let lent: Lent = self.ask("/borrow", "", r)?;
        Ok(Lent {
            server: self.url.clone(),
            ..lent
        })
    }

    /// Gives loan `id` back.
    pub fn give_back(&self, id: &str) -> Result<(), Error> {
        self.send("POST", "/return", "", Some(&json!({ "loan": id })))
            .map(drop)
    }

    /// Asks the administrators for modules (CLD-015).
    pub fn ask_for(&self, c: &Caller, modules: &BTreeSet<String>) -> Result<(), Error> {
        self.may_carry(c.password.is_some())?;
        let body = json!({ "caller": c, "modules": modules });
        self.send("POST", "/requests", "", Some(&body)).map(drop)
    }

    /// What the monitor shows; with the secret of [`Client::sign_in`] also names.
    pub fn overview(&self, secret: &str) -> Result<Overview, Error> {
        read(&self.send("GET", "/overview", secret, None::<&()>)?)
    }

    /// The administrator's part, for `password`.
    pub fn sign_in(&self, password: &str) -> Result<Admin, Error> {
        self.may_carry(true)?;
        let p = Password {
            password: password.into(),
            new: String::new(),
        };
        Ok(Admin {
            client: self.clone(),
            secret: self.ask("/sign-in", "", &p)?,
        })
    }
}

/// The calls of a signed-in administrator.
#[derive(Clone)]
pub struct Admin {
    client: Client,
    secret: String,
}

impl Admin {
    pub fn client(&self) -> &Client {
        &self.client
    }

    fn send(
        &self,
        method: &str,
        path: &str,
        body: Option<&impl Serialize>,
    ) -> Result<Vec<u8>, Error> {
        self.client
            .send(method, &format!("/admin{path}"), &self.secret, body)
    }

    pub fn overview(&self) -> Result<Overview, Error> {
        self.client.overview(&self.secret)
    }

    pub fn administration(&self) -> Result<Administration, Error> {
        read(&self.send("GET", "/state", None::<&()>)?)
    }

    /// Keeps `c` without using it yet.
    pub fn apply(&self, c: &Configuration) -> Result<(), Error> {
        self.send("PUT", "/configuration", Some(c)).map(drop)
    }

    /// Lets the service use what was applied ("Update service").
    pub fn publish(&self) -> Result<(), Error> {
        self.send("POST", "/publish", None::<&()>).map(drop)
    }

    pub fn change_password(&self, old: &str, new: &str) -> Result<(), Error> {
        let p = Password {
            password: old.into(),
            new: new.into(),
        };
        self.send("POST", "/password", Some(&p)).map(drop)
    }

    pub fn change_account(&self, a: &AccountChange) -> Result<(), Error> {
        self.send("PUT", "/accounts", Some(a)).map(drop)
    }

    pub fn request_done(&self, id: &str) -> Result<(), Error> {
        self.send("POST", "/requests/done", Some(&id)).map(drop)
    }

    /// Lends to a computer without a connection.
    pub fn confirm(&self, c: &ConfirmRequest) -> Result<Confirmation, Error> {
        let mut done: Confirmation = read(&self.send("POST", "/confirm", Some(c))?)?;
        done.loan.server = self.client.url.clone();
        Ok(done)
    }

    /// The server's users and groups with `find` in their name.
    pub fn directory(&self, find: &str) -> Result<Vec<DirectoryEntry>, Error> {
        read(&self.send("POST", "/directory", Some(&find))?)
    }

    /// Tries the connection to the other server; its name.
    pub fn test(&self, address: &str) -> Result<String, Error> {
        read(&self.send("POST", "/standby/test", Some(&address))?)
    }

    pub fn sign_out_standby(&self) -> Result<(), Error> {
        self.send("POST", "/standby/sign-out", None::<&()>)
            .map(drop)
    }

    pub fn set_primary(&self, p: &PrimaryServer) -> Result<(), Error> {
        self.send("PUT", "/primary", Some(p)).map(drop)
    }

    /// The usage log of a period, first and last second included.
    pub fn log(&self, from: i64, to: i64) -> Result<Excerpt, Error> {
        read(&self.send("POST", "/log", Some(&json!({ "from": from, "to": to })))?)
    }

    pub fn sign_out(&self) {
        // Out of reach, the sign-in ends by itself.
        let _ = self.send("POST", "/sign-out", None::<&()>);
    }
}

/// The usage log of a period from the reporting service at `server`.
pub fn reported(server: &str, password: &str, from: i64, to: i64) -> Result<Excerpt, Error> {
    let c = Client::new(server)?;
    c.may_carry(true)?;
    let at = |path: &str| format!("{}/reports/v1{path}", c.url);
    let p = Password {
        password: password.into(),
        new: String::new(),
    };
    let secret: String = read(&call("POST", &at("/sign-in"), "", Some(&p))?)?;
    read(&call(
        "POST",
        &at("/log"),
        &secret,
        Some(&json!({ "from": from, "to": to })),
    )?)
}

/// What a computer keeps of its seat server, beside the program's settings.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    /// Empty without a seat server.
    pub server: String,
    /// The standby server, as the primary one named it.
    pub standby: String,
    /// The bundle started last.
    pub bundle: Option<u32>,
    /// Start it without asking.
    pub always: bool,
    /// The account of the seat server's own; the operating system's user when empty.
    pub account: String,
    pub loan: Option<Lent>,
    /// The request a confirmation file is awaited for.
    pub request: Option<RequestFile>,
}

const FILE: &str = "seats.json";

impl Kept {
    /// Reads it from `config`; the defaults without any.
    pub fn load(config: &Path) -> Result<Kept, String> {
        let file = config.join(FILE);
        match std::fs::read_to_string(&file) {
            Ok(t) => serde_json::from_str(&t).map_err(|e| format!("{}: {e}", file.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Kept::default()),
            Err(e) => Err(format!("{}: {e}", file.display())),
        }
    }

    pub fn save(&self, config: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        crate::private_file::write(&config.join(FILE), &text)
    }
}

/// How a seat stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Held,
    /// It is gone, with the reason; the seat goes on trying.
    Lost(String),
}

struct Held {
    /// The primary server and, once known, the standby server.
    servers: [Option<Client>; 2],
    /// The server the session is at.
    at: Client,
    request: StartRequest,
    choice: Choice,
    rhythm: Duration,
    state: State,
    /// The last time the server knew the session.
    seen: Instant,
}

/// A seat of a running program: it says every few seconds that the program is there, moves to
/// the standby server and back, and gives the seat back when it is dropped (SYS-022, SYS-028).
pub struct Seat {
    held: Arc<Mutex<Held>>,
    stop: Option<Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

fn locked(m: &Mutex<Held>) -> MutexGuard<'_, Held> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether another server, or the same one later, may answer otherwise.
fn elsewhere(e: &Error) -> bool {
    e.unreachable || matches!(e.why, Some(Refusal::Standby | Refusal::NoSeat))
}

/// Starts `r` at the first of `servers` that serves.
fn start_at(servers: &[Option<Client>], r: &StartRequest) -> Result<(Client, Started), Error> {
    let mut wrong: Option<Error> = None;
    for c in servers.iter().flatten() {
        match c.start(r) {
            Ok(s) => return Ok((c.clone(), s)),
            // What the primary server says counts; the standby server only stands in.
            Err(e) if elsewhere(&e) => {
                wrong.get_or_insert(e);
            }
            Err(e) => return Err(e),
        }
    }
    Err(wrong.unwrap_or_else(|| "There is no seat server".to_string().into()))
}

impl Seat {
    /// Gets a seat with bundle `bundle` at `server`, or at `standby` when that is silent.
    pub fn start(server: &str, standby: &str, caller: Caller, bundle: u32) -> Result<Seat, Error> {
        let primary = Client::new(server)?;
        let servers = [Some(primary), Client::new(standby).ok()];
        let mut request = StartRequest {
            caller,
            bundle,
            ..Default::default()
        };
        let (at, started) = start_at(&servers, &request)?;
        request.session = started.session.clone();
        let mut held = Held {
            at,
            request,
            choice: started.bundle.clone(),
            rhythm: Duration::from_secs(1),
            state: State::Held,
            seen: Instant::now(),
            servers,
        };
        held.learn(&started);
        let held = Arc::new(Mutex::new(held));
        let (stop, stopped) = channel::<()>();
        let shared = held.clone();
        let thread = std::thread::Builder::new()
            .name("seat".into())
            .spawn(move || {
                loop {
                    let pause = {
                        let h = locked(&shared);
                        match h.state {
                            State::Held => h.rhythm,
                            State::Lost(_) => h.rhythm.min(RETRY),
                        }
                    };
                    match stopped.recv_timeout(pause) {
                        Err(RecvTimeoutError::Timeout) => keep(&shared),
                        _ => return,
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Seat {
            held,
            stop: Some(stop),
            thread: Some(thread),
        })
    }

    pub fn state(&self) -> State {
        locked(&self.held).state.clone()
    }

    pub fn choice(&self) -> Choice {
        locked(&self.held).choice.clone()
    }

    /// The server the seat is at now, and the standby server.
    pub fn servers(&self) -> (String, String) {
        let h = locked(&self.held);
        let standby = h.servers[1].as_ref().map(|c| c.url.clone());
        (h.at.url.clone(), standby.unwrap_or_default())
    }

    /// Takes `module`, unless the seat has it already. The server is asked, so this waits.
    pub fn occupy(&self, module: &str) -> Result<(), Error> {
        let (at, session) = {
            let h = locked(&self.held);
            if h.request.modules.contains(module) {
                return Ok(());
            }
            (h.at.clone(), h.request.session.clone())
        };
        let mut done = at.occupy(&session, module);
        if done.as_ref().is_err_and(elsewhere) {
            // The server was restarted, say: with a new session it is asked once more.
            keep(&self.held);
            let (at, session) = {
                let h = locked(&self.held);
                (h.at.clone(), h.request.session.clone())
            };
            done = at.occupy(&session, module);
        }
        done?;
        locked(&self.held).request.modules.insert(module.into());
        Ok(())
    }
}

impl Held {
    fn learn(&mut self, s: &Started) {
        self.request.session = s.session.clone();
        self.choice = s.bundle.clone();
        self.rhythm = Duration::from_secs(u64::from(s.rhythm.max(1)));
        if let Ok(c) = Client::new(&s.standby) {
            self.servers[1] = Some(c);
        }
        self.seen = Instant::now();
        self.state = State::Held;
    }
}

/// One sign of life; when the server does not know the session or is silent, a new session.
/// Only ever one at a time asks for a new one.
fn keep(shared: &Mutex<Held>) {
    let (at, request, servers, lost) = {
        let h = locked(shared);
        (
            h.at.clone(),
            h.request.clone(),
            h.servers.clone(),
            h.state != State::Held,
        )
    };
    if !lost {
        match at.beat(&request.session) {
            Ok(()) => {
                locked(shared).seen = Instant::now();
                return;
            }
            Err(e) if elsewhere(&e) => {}
            // The server is there and out of order: the seat holds until it is silent too long.
            Err(_) => return,
        }
    }
    let again = start_at(&servers, &request);
    let mut h = locked(shared);
    if h.request.session != request.session {
        // Somebody else was faster: the seat got here is one too many.
        if let Ok((at, s)) = again {
            drop(h);
            let _ = at.release(&s.session);
        }
        return;
    }
    match again {
        Ok((at, s)) => {
            h.at = at;
            h.learn(&s);
        }
        // A short break is none: the server keeps the seat for as long.
        Err(e) if elsewhere(&e) && h.state == State::Held && h.seen.elapsed() < h.rhythm * 4 => {}
        Err(e) => h.state = State::Lost(e.text),
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(t) = self.thread.take() {
            // A request in the air may take a while. The program does not wait long for it:
            // without a goodbye the server notices by itself.
            let held = self.held.clone();
            let give_back = std::thread::spawn(move || {
                let _ = t.join();
                let (at, session) = {
                    let h = locked(&held);
                    (h.at.clone(), h.request.session.clone())
                };
                let _ = at.release(&session);
            });
            let until = Instant::now() + Duration::from_secs(3);
            while !give_back.is_finished() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }
}
