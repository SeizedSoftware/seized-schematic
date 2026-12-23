//! Controls a running Seized Schematic from another program (API-017, ADR-0223).
//!
//! ```no_run
//! use std::time::Duration;
//!
//! // An instance on this computer, started by the same user.
//! let server = seized_remote::servers().into_iter().next().expect("no instance takes calls");
//! let client = server.connect(Duration::from_secs(60))?;
//! let answer = client.execute("selectionset", [("TYPE", "PROJECT")])?;
//! println!("open project: {}", answer["PROJECT"]);
//! # Ok::<(), seized_remote::Error>(())
//! ```
//!
//! The instance must allow remote access (Settings > Workstation > Remote access). It runs one
//! call at a time, in the order they arrive. Every call stands for itself: nothing is kept open
//! between two calls, so there is nothing to close; dropping the [`Client`] is the disconnect.

pub mod registry;

use std::collections::BTreeMap;
use std::process::{Child, Command};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

pub use registry::{Installation, Server};

/// Parameters of an action by name, given to it or answered by it.
pub type Params = BTreeMap<String, String>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Nothing answered at the address, or not in time.
    Unreachable(String),
    /// The token is missing or unknown.
    NotAuthorized(String),
    /// The instance answered that it did not do what was asked: `kind` is `permission`,
    /// `unknown_action`, `invalid_arguments`, `busy` or `failed`.
    Refused { kind: String, message: String },
    /// Something else than Seized Schematic answered.
    Protocol(String),
    /// The program could not be started.
    Start(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Refused { message, .. } => f.write_str(message),
            Error::Unreachable(e)
            | Error::NotAuthorized(e)
            | Error::Protocol(e)
            | Error::Start(e) => f.write_str(e),
        }
    }
}

impl std::error::Error for Error {}

/// What an instance says about itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Info {
    pub variant: String,
    pub version: String,
    pub pid: u32,
    /// The name this client goes by in the undo history and the log.
    pub client: String,
    /// What this client may do: `read`, `edit`, `files` or `external`.
    pub profile: String,
}

/// The body of `POST /call`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Call {
    pub action: String,
    #[serde(default)]
    pub parameters: Params,
}

/// The body of `POST /select`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    /// An open project, by file or name; the current one when empty.
    #[serde(default)]
    pub project: String,
    /// `class/id` each, as [`Selection::object`] writes them.
    pub objects: Vec<String>,
    /// Added to what is selected instead of replacing it.
    #[serde(default)]
    pub add: bool,
}

impl Selection {
    /// Object `id` of class `class` as a selection names it.
    pub fn object(class: &str, id: &str) -> String {
        format!("{class}/{id}")
    }
}

/// The answer to `POST /call` and `POST /select`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Answer {
    pub ok: bool,
    /// The calling context after the action: its parameters and the results it added.
    #[serde(default)]
    pub parameters: Params,
    /// Why not, when not `ok`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub error: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub message: String,
}

/// A connection to one instance. Cheap to clone; clones talk to the same instance.
#[derive(Clone)]
pub struct Client {
    url: String,
    token: String,
    agent: ureq::Agent,
    info: Info,
}

impl Client {
    /// Connects to the instance at `url` (`http://127.0.0.1:49152`) with a token from its
    /// settings. A call that takes longer than `timeout` fails; the action still runs to its
    /// end in the instance.
    pub fn connect(url: &str, token: &str, timeout: Duration) -> Result<Client, Error> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            // The token goes to the instance and to nobody else.
            .proxy(None)
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_connect(Some(timeout.min(Duration::from_secs(10))))
            .timeout_global(Some(timeout))
            .build()
            .into();
        let url = url.trim().trim_end_matches('/').to_string();
        let answer = agent
            .get(format!("{url}/info"))
            .header("Authorization", format!("Bearer {token}"))
            .call();
        let info = read_answer(&url, answer)?;
        Ok(Client {
            url,
            token: token.to_string(),
            agent,
            info,
        })
    }

    /// What the instance said when the client connected.
    pub fn info(&self) -> &Info {
        &self.info
    }

    /// Runs action `action` and waits for it; its parameters afterwards, with the results it
    /// added. Actions and their parameters are in the action catalogue (`docs/actions.md`).
    pub fn execute<K: Into<String>, V: Into<String>>(
        &self,
        action: &str,
        parameters: impl IntoIterator<Item = (K, V)>,
    ) -> Result<Params, Error> {
        self.call(&Call {
            action: action.to_string(),
            parameters: parameters
                .into_iter()
                .map(|(k, v)| (k.into(), v.into()))
                .collect(),
        })
    }

    /// Runs an action without waiting: `done` gets the outcome, on a thread of its own.
    pub fn execute_async<K: Into<String>, V: Into<String>>(
        &self,
        action: &str,
        parameters: impl IntoIterator<Item = (K, V)>,
        done: impl FnOnce(Result<Params, Error>) + Send + 'static,
    ) -> JoinHandle<()> {
        let client = self.clone();
        let call = Call {
            action: action.to_string(),
            parameters: parameters
                .into_iter()
                .map(|(k, v)| (k.into(), v.into()))
                .collect(),
        };
        std::thread::spawn(move || done(client.call(&call)))
    }

    fn call(&self, call: &Call) -> Result<Params, Error> {
        self.post("call", call).map(|a| a.parameters)
    }

    /// Selects objects in the instance's window, for the actions that work on the selection:
    /// pages in the page navigator, or objects on one page in the editor.
    pub fn select(&self, selection: &Selection) -> Result<(), Error> {
        self.post("select", selection).map(drop)
    }

    fn post(&self, path: &str, body: &impl Serialize) -> Result<Answer, Error> {
        let answer = self
            .agent
            .post(format!("{}/{path}", self.url))
            .header("Authorization", format!("Bearer {}", self.token))
            .send_json(body);
        let answer: Answer = read_answer(&self.url, answer)?;
        if answer.ok {
            Ok(answer)
        } else {
            Err(Error::Refused {
                kind: answer.error,
                message: answer.message,
            })
        }
    }
}

fn read_answer<T: for<'a> Deserialize<'a>>(
    url: &str,
    answer: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
) -> Result<T, Error> {
    let mut r = answer.map_err(|e| Error::Unreachable(format!("{url}: {e}")))?;
    if r.status() == 401 {
        return Err(Error::NotAuthorized(format!(
            "{url}: the token is not known there"
        )));
    }
    let status = r.status();
    r.body_mut()
        .with_config()
        .limit(256 << 20)
        .read_json()
        .map_err(|e| match e {
            ureq::Error::Timeout(_) | ureq::Error::Io(_) => {
                Error::Unreachable(format!("{url}: {e}"))
            }
            e => Error::Protocol(format!("{url}: status {status}: {e}")),
        })
}

impl Server {
    /// Connects to this instance with the rights it gives programs of its own user.
    pub fn connect(&self, timeout: Duration) -> Result<Client, Error> {
        Client::connect(&self.url, &self.token, timeout)
    }

    /// Whether something still listens at its port.
    fn alive(&self) -> bool {
        self.url
            .strip_prefix("http://")
            .and_then(|r| r.split('/').next())
            .and_then(|a| a.parse().ok())
            .is_some_and(|a| {
                std::net::TcpStream::connect_timeout(&a, Duration::from_millis(500)).is_ok()
            })
    }
}

/// The installed programs this user has started at least once.
pub fn installations() -> Vec<Installation> {
    registry::dir()
        .map(|d| registry::installations(&d))
        .unwrap_or_default()
}

/// This user's running instances that take calls, by port.
pub fn servers() -> Vec<Server> {
    let Some(dir) = registry::dir() else {
        return Vec::new();
    };
    let (alive, dead): (Vec<Server>, Vec<Server>) = registry::announced(&dir)
        .into_iter()
        .partition(Server::alive);
    // Left behind by an instance that did not end in order.
    for s in dead {
        registry::withdraw(&dir, &s);
    }
    alive
}

/// How [`start`] starts an instance.
#[derive(Debug, Clone)]
pub struct Start {
    /// 49152 to 65535; none for the first free one.
    pub port: Option<u16>,
    /// Without a visible window.
    pub hidden: bool,
    /// Further arguments, as on the command line: general parameters, then a project file.
    pub arguments: Vec<String>,
    /// How long the start may take, and afterwards each call.
    pub timeout: Duration,
}

impl Default for Start {
    fn default() -> Self {
        Self {
            port: None,
            hidden: true,
            arguments: Vec::new(),
            timeout: Duration::from_secs(120),
        }
    }
}

/// Starts `installation` and connects to it once it takes calls. The instance runs on when the
/// client is dropped; the action `app.exit` ends it in order.
pub fn start(installation: &Installation, how: &Start) -> Result<(Child, Client), Error> {
    let dir = registry::dir().ok_or_else(|| Error::Start("there is no user folder".into()))?;
    let mut command = Command::new(&installation.path);
    if let Some(port) = how.port {
        command.arg(format!("/ServerPort:{port}"));
    }
    if how.hidden {
        command.arg("/Frame:0");
    }
    command.args(&how.arguments);
    let program = installation.path.display();
    let mut child = command
        .spawn()
        .map_err(|e| Error::Start(format!("{program}: {e}")))?;
    let until = Instant::now() + how.timeout;
    loop {
        if let Some(s) = registry::announced(&dir)
            .into_iter()
            .find(|s| s.pid == child.id())
        {
            return s.connect(how.timeout).map(|c| (child, c));
        }
        if let Ok(Some(status)) = child.try_wait() {
            return Err(Error::Start(format!("{program} ended at once: {status}")));
        }
        if Instant::now() >= until {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::Start(format!(
                "{program} took no calls within {} s; is remote access allowed in its settings?",
                how.timeout.as_secs()
            )));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}
