//! The optional seat server (T14.32, ADR-0307; spec SYS-018 to SYS-031): `seized-server seats`
//! gives out a limited number of module sessions, lends them for work without a connection and
//! keeps the usage log. It is a service of its own beside the online services, with a data
//! directory of its own, because an organization may want one without the other.
//!
//! The rules are in [`seized_core::seats`]. Here are the clock, the state on disk, the
//! listeners and who may ask what:
//!
//! * Programs start, keep and give back seats. Who they are is their computer's word; the
//!   groups are looked up here. A name with a password of the server's own needs it.
//! * A session's secret number is what its program shows for every later request.
//! * Everything under `/admin` needs the administrator's sign-in.
//! * Passwords are only taken over HTTPS or from this computer.

mod admin;
mod directory;
mod pairing;
mod reports;
mod state;

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use axum::extract::{ConnectInfo, DefaultBodyLimit, Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Extension, Json, Router};
use seized_core::seats::{
    Action, BorrowRequest, Borrowing, Caller, Choice, Health, Lent, Loan, ModuleRequest, Overview,
    PROTOCOL, Person, Refusal, Refused, Role, Row, Seats, Session, StartRequest, Started,
};
use seized_store::seat_log;

pub use admin::PasswordGate;
pub use directory::{Directory, System};
pub use reports::{local_log, start_reports};
pub use state::{INITIAL, check, init, reset_password, upgrade};
use state::{Stored, lock};

/// Where programs reach the server when nothing else is said.
pub const CLIENT_ADDR: &str = "127.0.0.1:8660";
/// Where a standby server listens for its primary server.
pub const PAIR_ADDR: &str = "127.0.0.1:8661";
/// Where the reporting service listens.
pub const REPORT_ADDR: &str = "127.0.0.1:8662";

/// The largest request: a configuration with many bundles.
const BODY: usize = 1 << 20;
/// More programs than this are no real ones.
const SESSIONS: usize = 20_000;
/// So many asks for a seat a minute from one address: a terminal server has many users.
const ASKS: u32 = 300;
/// The longest name of a user, a computer or a module.
const NAME: usize = 256;

type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;

/// How the seat server runs.
#[derive(Clone)]
pub struct Options {
    /// For programs: `host:port`, port 0 for any free one.
    pub addr: String,
    /// For the primary server, when this is the standby server.
    pub pair_addr: String,
    /// A PKCS#12 key store and its password: the server speaks HTTPS then.
    pub key_store: Option<(PathBuf, String)>,
    /// The seconds since 1970.
    pub clock: Clock,
    pub directory: Arc<dyn Directory>,
    /// How often lost programs are looked for and the standby server is told.
    pub rhythm: Duration,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            addr: CLIENT_ADDR.into(),
            pair_addr: PAIR_ADDR.into(),
            key_store: None,
            clock: Arc::new(crate::now),
            directory: Arc::new(System),
            rhythm: Duration::from_secs(10),
        }
    }
}

/// What changes while the server runs.
struct Inner {
    stored: Stored,
    seats: Seats,
    pairing: pairing::Runtime,
    problems: Vec<String>,
    asks: HashMap<IpAddr, (i64, u32)>,
}

struct Shared {
    dir: PathBuf,
    name: String,
    started: i64,
    options: Options,
    /// Where programs reach this server: its scheme and port.
    scheme: &'static str,
    port: u16,
    inner: Mutex<Inner>,
    gate: PasswordGate,
    groups: directory::Cache,
    /// Nobody else writes the data directory.
    _lock: seized_store::file_lock::FileLock,
}

type App = Arc<Shared>;

/// Why a request is not answered.
struct No(StatusCode, Option<Refusal>, String);

impl From<Refusal> for No {
    fn from(why: Refusal) -> No {
        let status = match why {
            Refusal::Password => StatusCode::UNAUTHORIZED,
            Refusal::NoSeat => StatusCode::GONE,
            _ => StatusCode::CONFLICT,
        };
        No(status, Some(why), why.text().into())
    }
}

impl From<String> for No {
    /// Something is wrong here and not with the request.
    fn from(e: String) -> No {
        eprintln!("seized-server seats: {e}");
        No(
            StatusCode::INTERNAL_SERVER_ERROR,
            None,
            "The seat server failed; its log says why".into(),
        )
    }
}

impl IntoResponse for No {
    fn into_response(self) -> Response {
        let body = Refused {
            why: self.1,
            error: self.2,
        };
        (self.0, Json(body)).into_response()
    }
}

fn bad(text: impl Into<String>) -> No {
    No(StatusCode::BAD_REQUEST, None, text.into())
}

/// The secret a request shows (`Authorization: Bearer …`).
fn bearer(h: &HeaderMap) -> &str {
    h.get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .unwrap_or("")
}

/// How a request arrived.
#[derive(Clone, Copy)]
struct Way {
    from: IpAddr,
    encrypted: bool,
}

impl Way {
    /// Whether a password may come this way.
    fn safe(self) -> bool {
        self.encrypted || self.from.is_loopback()
    }

    fn must_be_safe(self) -> Result<(), No> {
        if self.safe() {
            return Ok(());
        }
        Err(No(
            StatusCode::FORBIDDEN,
            None,
            "Passwords are taken over HTTPS only, or on the seat server's own computer".into(),
        ))
    }
}

impl Shared {
    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn now(&self) -> i64 {
        (self.options.clock)()
    }

    /// Runs `f` on the seats of the serving server, then writes down what happened.
    fn seats<T>(&self, f: impl FnOnce(&mut Seats, i64) -> Result<T, Refusal>) -> Result<T, No> {
        let now = self.now();
        let mut i = self.inner();
        if i.stored.role == Role::Standby {
            self.must_serve(&mut i, now)?;
        }
        i.seats.tidy(now);
        let before = i.seats.loans.clone();
        let answer = f(&mut i.seats, now);
        self.settle(&mut i, &before)?;
        Ok(answer?)
    }

    /// Writes the log and, when loans changed, the state.
    fn settle(&self, i: &mut Inner, before: &[Loan]) -> Result<(), String> {
        if i.seats.loans != before {
            i.note_loans(before);
            i.stored.save(&self.dir)?;
        }
        self.write_log(i);
        Ok(())
    }

    /// Writes what happened to the usage log. A log that cannot be written keeps nobody from
    /// working; the administration tool shows it.
    fn write_log(&self, i: &mut Inner) {
        let events = i.seats.take_events();
        if events.is_empty() {
            return;
        }
        let at = events[0].logged;
        let done = seat_log::append(&i.stored.log_dir(&self.dir), i.stored.role, events, || {
            i.seats.standing(at)
        });
        i.problems.clear();
        if let Err(e) = done {
            eprintln!("seized-server seats: usage log: {e}");
            i.problems.push(format!("Usage log: {e}"));
        }
    }

    /// Counts an ask for a seat from `way` against the most there may be.
    fn count_ask(&self, way: Way) -> Result<(), No> {
        let minute = self.now() / 60;
        let mut i = self.inner();
        if i.asks.len() > 10_000 {
            i.asks.retain(|_, (m, _)| *m == minute);
        }
        let ask = i.asks.entry(way.from).or_insert((minute, 0));
        if ask.0 != minute {
            *ask = (minute, 0);
        }
        ask.1 += 1;
        if ask.1 > ASKS {
            return Err(No(
                StatusCode::TOO_MANY_REQUESTS,
                None,
                "Too many requests from this address: try again in a minute".into(),
            ));
        }
        Ok(())
    }

    /// Who `c` is: a name of the server's own with its password, else the directory's.
    async fn person(self: &Arc<Self>, c: &Caller, way: Way) -> Result<Person, No> {
        if c.protocol != PROTOCOL {
            return Err(Refusal::Version.into());
        }
        let long = |t: &str| t.trim().is_empty() || t.len() > NAME;
        if long(&c.user) || long(&c.computer) || c.version.len() > NAME {
            return Err(bad("The program does not say who asks"));
        }
        let account = {
            let i = self.inner();
            i.stored.account(&c.user).map(|(_, hash)| hash.to_string())
        };
        if let Some(hash) = account {
            way.must_be_safe()?;
            let password = c.password.clone().unwrap_or_default();
            self.gate
                .check(way.from, self.now(), hash, password)
                .await?;
        } else if c.password.is_some() {
            // The same answer as for a wrong password: names are not to be tried out.
            return Err(Refusal::Password.into());
        }
        self.known(&c.user, &c.computer).await
    }

    /// `user` with the groups and domain this server knows them by.
    async fn known(self: &Arc<Self>, user: &str, computer: &str) -> Result<Person, No> {
        let (account, rights, follow) = {
            let i = self.inner();
            let c = &i.seats.configuration;
            (i.stored.account(user).is_some(), c.rights, c.follow_groups)
        };
        let mut person = Person {
            user: user.trim().to_string(),
            computer: computer.trim().to_string(),
            account,
            ..Default::default()
        };
        if !account {
            person.foreign =
                seized_core::seats::domain(&person.user).is_some_and(|d| !self.groups.is_own(d));
            if rights {
                let (s, user, now) = (self.clone(), person.user.clone(), self.now());
                person.groups =
                    tokio::task::spawn_blocking(move || s.groups.of(&user, follow, now))
                        .await
                        .map_err(|e| e.to_string())?;
            }
        }
        Ok(person)
    }

    fn overview(&self, names: bool) -> Overview {
        let now = self.now();
        let i = self.inner();
        let c = &i.seats.configuration;
        let names = names || c.open_monitor;
        let holder = |user: &str, computer: &str| format!("{user} ({computer})");
        let rows = c
            .bundles
            .iter()
            .flat_map(|b| c.content(b).into_iter().map(move |m| (b, m)))
            .map(|(b, module)| {
                let mut holders: Vec<String> = Vec::new();
                if names {
                    let sessions = i.seats.sessions.iter();
                    holders.extend(
                        sessions
                            .filter(|s| s.bundle == b.id && s.modules.contains(&module))
                            .map(|s| holder(&s.user, &s.computer)),
                    );
                    let loans = i.seats.loans.iter();
                    holders.extend(
                        loans
                            .filter(|l| l.bundle == b.id && l.modules.contains(&module))
                            .map(|l| holder(&l.user, &l.computer)),
                    );
                    holders.sort();
                    holders.dedup();
                }
                Row {
                    bundle: b.name.clone(),
                    counts: i.seats.counts(b, &module),
                    module,
                    holders,
                }
            })
            .collect();
        // A session's number is its program's secret.
        let sessions: Vec<Session> = i
            .seats
            .sessions
            .iter()
            .map(|s| Session {
                id: String::new(),
                ..s.clone()
            })
            .collect();
        let mut computers: Vec<String> =
            sessions.iter().map(|s| s.computer.to_lowercase()).collect();
        computers.sort();
        computers.dedup();
        Overview {
            name: self.name.clone(),
            version: env!("CARGO_PKG_VERSION").into(),
            role: i.stored.role,
            serving: i.serving(now),
            started: self.started,
            pairing: i.pairing_shown(now),
            rows,
            computers: computers.len() as u32,
            sessions: names.then_some(sessions),
            loans: names.then(|| i.seats.loans.clone()),
        }
    }
}

async fn health(State(s): State<App>) -> Json<Health> {
    Json(Health {
        name: s.name.clone(),
        version: env!("CARGO_PKG_VERSION").into(),
        protocol: PROTOCOL,
        role: s.inner().stored.role,
    })
}

/// `POST /choices`: the bundles somebody may start.
async fn choices(
    State(s): State<App>,
    Extension(way): Extension<Way>,
    Json(c): Json<Caller>,
) -> Result<Json<Vec<Choice>>, No> {
    s.count_ask(way)?;
    let who = s.person(&c, way).await?;
    s.seats(|seats, now| Ok(seats.choices(&who, now))).map(Json)
}

/// `POST /start`: a seat for a program.
async fn start_session(
    State(s): State<App>,
    Extension(way): Extension<Way>,
    Json(r): Json<StartRequest>,
) -> Result<Json<Started>, No> {
    s.count_ask(way)?;
    let who = s.person(&r.caller, way).await?;
    let id = crate::secret();
    let choice = s.seats(|seats, now| {
        // A program that comes back gives up what it had: it needs one seat.
        if !r.session.is_empty() {
            seats.release(&r.session, now);
        }
        if seats.sessions.len() >= SESSIONS {
            return Err(Refusal::UserQuota);
        }
        seats.start(&id, &who, &r.caller.version, r.bundle, &r.modules, now)?;
        let mut all = seats.choices(&who, now);
        all.retain(|c| c.id == r.bundle);
        all.pop().ok_or(Refusal::NotPermitted)
    })?;
    let i = s.inner();
    Ok(Json(Started {
        session: id,
        bundle: choice,
        // Three signs of life may get lost.
        rhythm: (i.seats.configuration.silence / 4).max(5),
        standby: i.pairing.programs_go_to.clone(),
    }))
}

/// `POST /beat`: a program is still there.
async fn beat(State(s): State<App>, h: HeaderMap) -> Result<StatusCode, No> {
    s.seats(|seats, now| seats.beat(bearer(&h), now))?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(serde::Deserialize)]
struct Occupy {
    module: String,
}

/// `POST /occupy`: a program needs a module.
async fn occupy(
    State(s): State<App>,
    h: HeaderMap,
    Json(o): Json<Occupy>,
) -> Result<StatusCode, No> {
    if o.module.len() > NAME {
        return Err(Refusal::NotInBundle.into());
    }
    s.seats(|seats, now| {
        seats.beat(bearer(&h), now)?;
        seats.occupy(bearer(&h), &o.module, now)
    })?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /release`: a program ends. One the server has forgotten is none.
async fn release(State(s): State<App>, h: HeaderMap) -> Result<StatusCode, No> {
    s.seats(|seats, now| {
        seats.release(bearer(&h), now);
        Ok(())
    })?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /borrow`: a loan, or an extension of one.
async fn borrow(
    State(s): State<App>,
    Extension(way): Extension<Way>,
    Json(r): Json<BorrowRequest>,
) -> Result<Json<Lent>, No> {
    s.count_ask(way)?;
    let who = s.person(&r.caller, way).await?;
    let loan = s.seats(|seats, now| {
        if !r.extend.is_empty() {
            return seats.extend(&who, &r.extend, r.days, false, now);
        }
        let ask = Borrowing {
            id: crate::secret(),
            bundle: r.bundle,
            modules: r.modules.clone(),
            days: r.days,
            ignore_rights: false,
        };
        seats.borrow(&who, &ask, now)
    })?;
    Ok(Json(s.lent(loan)))
}

#[derive(serde::Deserialize)]
struct GiveBack {
    loan: String,
}

/// `POST /return`: a loan is back. Its number is known to the borrower only.
async fn give_back(State(s): State<App>, Json(g): Json<GiveBack>) -> Result<StatusCode, No> {
    s.seats(|seats, now| seats.give_back(&g.loan, now))?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(serde::Deserialize)]
struct AskModules {
    caller: Caller,
    modules: std::collections::BTreeSet<String>,
}

/// The most requests kept; whoever asks again replaces what they asked before.
const REQUESTS: usize = 1000;

/// `POST /requests`: somebody asks the administrators for modules (CLD-015).
async fn ask_modules(
    State(s): State<App>,
    Extension(way): Extension<Way>,
    Json(r): Json<AskModules>,
) -> Result<StatusCode, No> {
    s.count_ask(way)?;
    let who = s.person(&r.caller, way).await?;
    if r.modules.is_empty()
        || r.modules
            .iter()
            .any(|m| seized_core::features::module(m).is_none())
    {
        return Err(bad("Choose a module"));
    }
    let now = s.now();
    let mut i = s.inner();
    if i.stored.role == Role::Standby {
        return Err(Refusal::Standby.into());
    }
    let list = &mut i.stored.requests;
    list.retain(|o| !seized_core::seats::same(&o.user, &who.user));
    if list.len() >= REQUESTS {
        return Err(bad("The administrators have too many requests to answer"));
    }
    list.push(ModuleRequest {
        id: uuid::Uuid::new_v4().to_string(),
        user: who.user,
        computer: who.computer,
        modules: r.modules,
        time: now,
    });
    i.stored.save(&s.dir)?;
    Ok(StatusCode::ACCEPTED)
}

/// `GET /overview`: the monitor. Names only with the administrator's sign-in, unless the
/// configuration opens them.
async fn overview(State(s): State<App>, h: HeaderMap) -> Json<Overview> {
    let names = s.gate.signed_in(bearer(&h), s.now());
    Json(s.overview(names))
}

impl Shared {
    fn lent(&self, loan: Loan) -> Lent {
        let i = self.inner();
        Lent {
            bundle: i
                .seats
                .configuration
                .bundle(loan.bundle)
                .map(|b| b.name.clone())
                .unwrap_or_default(),
            loan,
            server: String::new(),
        }
    }
}

/// The path all requests begin with.
pub const API: &str = "/seats/v1";

fn routes(s: App) -> Router {
    let administration = Router::new()
        .route("/state", get(admin::administration))
        .route("/configuration", put(admin::apply))
        .route("/publish", post(admin::publish))
        .route("/password", post(admin::change_password))
        .route("/accounts", put(admin::change_account))
        .route("/requests/done", post(admin::request_done))
        .route("/confirm", post(admin::confirm))
        .route("/directory", post(admin::directory))
        .route("/standby/test", post(pairing::test))
        .route("/standby/sign-out", post(pairing::sign_out))
        .route("/primary", put(pairing::set_primary))
        .route("/log", post(admin::log))
        .route("/sign-out", post(admin::sign_out))
        // For every route above, also those added later.
        .route_layer(axum::middleware::from_fn_with_state(
            s.clone(),
            admin::must_be_signed_in,
        ));
    let api = Router::new()
        .route("/health", get(health))
        .route("/choices", post(choices))
        .route("/start", post(start_session))
        .route("/beat", post(beat))
        .route("/occupy", post(occupy))
        .route("/release", post(release))
        .route("/borrow", post(borrow))
        .route("/return", post(give_back))
        .route("/requests", post(ask_modules))
        .route("/overview", get(overview))
        .route("/sign-in", post(admin::sign_in))
        .nest("/admin", administration)
        .layer(DefaultBodyLimit::max(BODY))
        .with_state(s);
    Router::new().nest(API, api)
}

/// Notes how a request came.
async fn way(
    Extension(encrypted): Extension<Encrypted>,
    ConnectInfo(from): ConnectInfo<SocketAddr>,
    mut r: Request,
    next: Next,
) -> Response {
    r.extensions_mut().insert(Way {
        from: from.ip().to_canonical(),
        encrypted: encrypted.0,
    });
    next.run(r).await
}

#[derive(Clone, Copy)]
struct Encrypted(bool);

/// A bound address with or without encryption.
enum Bound {
    Plain(tokio::net::TcpListener),
    Tls(crate::tls::Listener),
}

impl Bound {
    async fn new(addr: &str, key_store: &Option<(PathBuf, String)>) -> Result<Bound, String> {
        match key_store {
            None => tokio::net::TcpListener::bind(addr)
                .await
                .map(Bound::Plain)
                .map_err(|e| format!("{addr}: {e}")),
            Some((file, password)) => crate::tls::Listener::bind(&crate::Https {
                addr: addr.into(),
                key_store: file.clone(),
                password: password.clone(),
            })
            .await
            .map(Bound::Tls),
        }
    }

    fn addr(&self) -> Result<SocketAddr, String> {
        match self {
            Bound::Plain(l) => l.local_addr(),
            Bound::Tls(l) => axum::serve::Listener::local_addr(l),
        }
        .map_err(|e| e.to_string())
    }

    async fn serve(self, app: Router, mut stop: tokio::sync::watch::Receiver<bool>) {
        let stopped = async move {
            let _ = stop.wait_for(|s| *s).await;
        };
        let app = |encrypted: bool| {
            app.layer(axum::middleware::from_fn(way))
                .layer(Extension(Encrypted(encrypted)))
        };
        let _ = match self {
            Bound::Plain(l) => {
                let app = app(false).into_make_service_with_connect_info::<SocketAddr>();
                axum::serve(l, app).with_graceful_shutdown(stopped).await
            }
            Bound::Tls(l) => {
                let app = app(true)
                    .layer(axum::middleware::from_fn(crate::tls::peer))
                    .into_make_service_with_connect_info::<crate::tls::Peer>();
                axum::serve(l, app).with_graceful_shutdown(stopped).await
            }
        };
    }
}

/// A seat server that runs until it is dropped.
pub struct Running {
    /// Where programs reach it.
    pub addr: SocketAddr,
    /// Where a standby server waits for its primary server.
    pub pair_addr: Option<SocketAddr>,
    stop: tokio::sync::watch::Sender<bool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.stop.send(true);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn runtime() -> Result<tokio::runtime::Runtime, String> {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(|e| e.to_string())
}

/// Waits until the process is asked to end, by Ctrl+C or, as service managers do, by SIGTERM.
pub fn until_asked_to_end() -> Result<(), String> {
    runtime()?
        .block_on(async {
            #[cfg(unix)]
            {
                use tokio::signal::unix::{SignalKind, signal};
                let mut term = signal(SignalKind::terminate())?;
                tokio::select! {
                    r = tokio::signal::ctrl_c() => r,
                    _ = term.recv() => Ok(()),
                }
            }
            #[cfg(not(unix))]
            tokio::signal::ctrl_c().await
        })
        .map_err(|e| e.to_string())
}

/// Serves the seats of data directory `dir`, which [`init`] has set up.
pub fn start(dir: &Path, options: Options) -> Result<Running, String> {
    let lock = lock(dir)?;
    let stored = Stored::load(dir)?;
    let rt = runtime()?;
    let standby = stored.role == Role::Standby;
    let bound = rt.block_on(Bound::new(&options.addr, &options.key_store))?;
    let addr = bound.addr()?;
    let pair = standby
        .then(|| rt.block_on(Bound::new(&options.pair_addr, &options.key_store)))
        .transpose()?;
    let pair_addr = pair.as_ref().map(Bound::addr).transpose()?;
    let now = (options.clock)();
    let mut seats = Seats::new(stored.published.clone(), stored.loans.clone());
    if !standby {
        seats.server_event(Action::ServerStart, now);
    }
    let s: App = Arc::new(Shared {
        dir: dir.to_path_buf(),
        name: seized_store::project_file::Environment::host(&seized_store::project_file::SystemEnv),
        started: now,
        scheme: if options.key_store.is_some() {
            "https"
        } else {
            "http"
        },
        port: addr.port(),
        groups: directory::Cache::new(options.directory.clone(), &stored.published),
        gate: PasswordGate::default(),
        inner: Mutex::new(Inner {
            pairing: pairing::Runtime::default(),
            stored,
            seats,
            problems: Vec::new(),
            asks: HashMap::new(),
        }),
        options,
        _lock: lock,
    });
    s.write_log(&mut s.inner());
    let (stop, stopped) = tokio::sync::watch::channel(false);
    let thread = std::thread::spawn(move || {
        rt.block_on(async move {
            let app = routes(s.clone());
            let serving = tokio::spawn(bound.serve(app, stopped.clone()));
            let paired =
                pair.map(|p| tokio::spawn(p.serve(pairing::routes(s.clone()), stopped.clone())));
            let mut rhythm = tokio::time::interval(s.options.rhythm);
            let mut ended = stopped;
            loop {
                tokio::select! {
                    _ = rhythm.tick() => {}
                    _ = ended.wait_for(|e| *e) => break,
                }
                let s = s.clone();
                let _ = tokio::task::spawn_blocking(move || s.tick()).await;
            }
            let _ = serving.await;
            if let Some(p) = paired {
                let _ = p.await;
            }
            let mut i = s.inner();
            if i.serving(s.now()) {
                i.seats.server_event(Action::ServerStop, s.now());
                s.write_log(&mut i);
            }
        });
    });
    Ok(Running {
        addr,
        pair_addr,
        stop,
        thread: Some(thread),
    })
}

impl Shared {
    /// What is done again and again: seats of lost programs, old logs, the standby server.
    fn tick(&self) {
        let now = self.now();
        {
            let mut i = self.inner();
            if i.serving(now) {
                i.seats.tidy(now);
                let before = i.stored.loans.clone();
                if let Err(e) = self.settle(&mut i, &before) {
                    eprintln!("seized-server seats: {e}");
                    i.problems.push(e);
                }
            }
            let keep = i.stored.published.keep.clone();
            if let Err(e) = seat_log::clean(&i.stored.log_dir(&self.dir), &keep, now) {
                eprintln!("seized-server seats: usage log: {e}");
            }
        }
        self.gate.tidy(now);
        self.tell_standby();
    }
}

/// `text` for the secret in it to be compared: equal hashes in place of equal texts say
/// nothing about how much of a guess was right.
fn same_secret(a: &str, b: &str) -> bool {
    !a.is_empty() && crate::hash(a) == crate::hash(b)
}
