//! Remote control and the HTTP action service (T14.4, ADR-0223; spec API-017, API-018, UI-052,
//! ECA-054): another program runs actions in this instance, over plain HTTP. One server
//! answers both: `/ping` and `/action` for clients in any language, `/info`, `/call` and
//! `/select` for the client library (`seized-remote`).
//!
//! A call goes the way an agent's tool call goes (ADR-0194 to ADR-0197): the same tokens and
//! profiles, the same actions, one undo step, the same log. Off by default, on this computer
//! only by default, and without a token nothing but the ping is answered.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use seized_core::action::Effect;
use seized_remote::registry;
use seized_remote::{Answer, Call, Info, Params, Selection};
use serde_json::{Value as J, json};

use crate::listener::Listener;
use crate::mcp::{Caller, Reply};
use crate::state::AppState;
use crate::web_config::{Request, Response, escape, write_response};

/// The workstation settings of the page "Remote access".
pub const ENABLED_SETTING: &str = "station.remote.enabled";
pub const PORTS_SETTING: &str = "station.remote.ports";
pub const INTERFACE_SETTING: &str = "station.remote.interface";
/// The profile of programs the same user runs on this computer.
pub const LOCAL_PROFILE_SETTING: &str = "station.remote.local_profile";

/// The ports taken when none is named, the first free one of them (API-010, API-017).
pub const PORTS: RangeInclusive<u16> = 49152..=65535;
/// HTTP's own port, for a service address that names none (API-018).
const HTTP_PORT: u16 = 80;
/// The shortest token that is taken: the program's own have 64 characters, but the settings
/// take any word, and a short one can be guessed.
const MIN_TOKEN: usize = 32;
/// How long calls are answered in one go before the window draws again.
const TURN: Duration = Duration::from_millis(50);
/// How long the next call is waited for after one is answered: a program making many calls
/// one after the other need not wait for a frame, a tenth of a second in a hidden window,
/// before each of them.
const LINGER: Duration = Duration::from_millis(4);

/// The name programs of the same user go by in the undo history and the log.
pub(crate) const LOCAL_CLIENT: &str = "local";

/// What the command line says about remote control.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    /// `/NoRemoting`, or stopped by the user: off for this session, whatever the settings say.
    pub off: bool,
    /// `/ServerPort`: this port and no other.
    pub port: Option<u16>,
    /// `/WebService`: on for this session, whatever the settings say.
    pub service: Option<Service>,
    /// `/Frame:0`: nobody sees a dialog, so none may wait for an answer.
    pub hidden: bool,
}

/// The value of `/WebService` (API-018): an address, a port, or neither.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Service {
    pub ip: Option<IpAddr>,
    pub port: Option<u16>,
    /// The service name, `/name`, or empty.
    pub base: String,
}

impl Service {
    /// Reads a port, or an address such as `http://127.0.0.1:8080/seized`.
    pub fn parse(value: &str) -> Result<Service, String> {
        let value = value.trim();
        if value.is_empty() {
            return Ok(Service::default());
        }
        if let Ok(port) = value.parse::<u16>() {
            return Ok(Service {
                port: Some(port),
                ..Service::default()
            });
        }
        let rest = value.strip_prefix("http://").ok_or_else(|| {
            format!("'{value}' is no port and no address starting with http:// (there is no TLS)")
        })?;
        let (host, name) = rest.split_once('/').unwrap_or((rest, ""));
        let (ip, port) = if let Ok(a) = host.parse::<SocketAddr>() {
            (a.ip(), a.port())
        } else {
            let (name, port) = match host.rsplit_once(':') {
                Some((h, p)) if !host.ends_with(']') => {
                    (h, p.parse().map_err(|_| format!("'{p}' is no port"))?)
                }
                _ => (host, HTTP_PORT),
            };
            let ip = match name.trim_matches(['[', ']']) {
                "localhost" => Ipv4Addr::LOCALHOST.into(),
                n => n.parse().map_err(|_| {
                    format!(
                        "'{n}' is no IP address: give localhost, or the address of one network card"
                    )
                })?,
            };
            (ip, port)
        };
        let name = name.trim_matches('/');
        Ok(Service {
            ip: Some(ip),
            port: Some(port),
            base: if name.is_empty() {
                String::new()
            } else {
                format!("/{name}")
            },
        })
    }
}

/// `/ServerPort`'s value (API-010).
pub fn server_port(value: &str) -> Result<u16, String> {
    value
        .trim()
        .parse()
        .ok()
        .filter(|p| PORTS.contains(p))
        .ok_or_else(|| {
            format!(
                "'{value}' is no port from {} to {}",
                PORTS.start(),
                PORTS.end()
            )
        })
}

/// The ports a setting lists: `8080, 8090-8093`; empty for the usual range.
fn ports(text: &str) -> Result<Vec<RangeInclusive<u16>>, String> {
    let list: Vec<RangeInclusive<u16>> = text
        .split([',', ';'])
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .map(|w| {
            let (from, to) = w.split_once('-').unwrap_or((w, w));
            let port = |t: &str| t.trim().parse::<u16>().ok().filter(|p| *p > 0);
            match (port(from), port(to)) {
                (Some(a), Some(b)) if a <= b => Ok(a..=b),
                _ => Err(format!("'{w}' is no port and no range of ports")),
            }
        })
        .collect::<Result<_, _>>()?;
    Ok(if list.is_empty() { vec![PORTS] } else { list })
}

/// Where the server is to listen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    ip: IpAddr,
    /// The first free one is taken.
    ports: Vec<RangeInclusive<u16>>,
    base: String,
}

/// The running server.
pub struct RemoteServer {
    listener: Listener,
    base: String,
    /// How this instance is announced to the user's own programs, with their token.
    pub announced: seized_remote::Server,
    dir: Option<PathBuf>,
}

impl RemoteServer {
    fn start(
        place: &Place,
        wake: crate::listener::Wake,
        dir: Option<PathBuf>,
    ) -> Result<RemoteServer, String> {
        let mut last = "there is no port to try".to_string();
        for port in place.ports.iter().cloned().flatten() {
            let address = SocketAddr::new(place.ip, port);
            let listener = match Listener::bind(address, wake.clone()) {
                Ok(l) => l,
                // Taken, or reserved by the system: the next one.
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::AddrInUse | std::io::ErrorKind::PermissionDenied
                    ) =>
                {
                    last = format!("{address}: {e}");
                    continue;
                }
                Err(e) => return Err(format!("{address}: {e}")),
            };
            // The user's own programs come in over the loopback interface where it is open.
            let near = match place.ip {
                IpAddr::V4(ip) if ip.is_unspecified() => Ipv4Addr::LOCALHOST.into(),
                IpAddr::V6(ip) if ip.is_unspecified() => std::net::Ipv6Addr::LOCALHOST.into(),
                ip => ip,
            };
            let announced = seized_remote::Server {
                variant: seized_core::APP_NAME.into(),
                version: seized_core::APP_VERSION.into(),
                port,
                pid: std::process::id(),
                url: format!("http://{}{}", SocketAddr::new(near, port), place.base),
                token: crate::mcp_tokens::random_token(),
            };
            if let Some(dir) = &dir {
                registry::announce(dir, &announced)
                    .map_err(|e| format!("{}: {e}", dir.display()))?;
            }
            return Ok(RemoteServer {
                listener,
                base: place.base.clone(),
                announced,
                dir,
            });
        }
        Err(last)
    }

    /// `http://127.0.0.1:49152`, as it listens.
    pub fn address(&self) -> String {
        format!("http://{}{}", self.listener.address, self.base)
    }
}

impl Drop for RemoteServer {
    fn drop(&mut self) {
        if let Some(dir) = &self.dir {
            registry::withdraw(dir, &self.announced);
        }
    }
}

/// Notes this program among the user's installations, for clients that start it.
pub fn note_installation() -> std::io::Result<()> {
    let Some(dir) = registry::dir() else {
        return Ok(());
    };
    registry::note_installation(
        &dir,
        &seized_remote::Installation {
            variant: seized_core::APP_NAME.into(),
            version: seized_core::APP_VERSION.into(),
            bits: usize::BITS,
            path: std::env::current_exe()?,
        },
    )
}

fn json_answer(status: u16, body: &impl serde::Serialize) -> Response {
    Response {
        status,
        content_type: "application/json".into(),
        headers: Vec::new(),
        body: serde_json::to_vec(body).unwrap_or_default(),
    }
}

/// `text` as the string document of API-018.
fn string_document(text: &str) -> Response {
    // XML has no way to write the other control characters.
    let text: String = text
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\t' | '\n' | '\r'))
        .collect();
    Response {
        status: 200,
        content_type: "text/xml; charset=utf-8".into(),
        headers: Vec::new(),
        body: format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<string>{}</string>",
            escape(&text)
        )
        .into_bytes(),
    }
}

fn refused(kind: &str, message: impl Into<String>) -> Answer {
    Answer {
        error: kind.into(),
        message: message.into(),
        ..Answer::default()
    }
}

fn answer(a: &Answer) -> Response {
    let status = match a.error.as_str() {
        "permission" => 403,
        "unknown_action" => 404,
        "busy" => 503,
        _ => 200,
    };
    json_answer(status, a)
}

impl AppState {
    /// Where the server is to listen, if it is to run.
    fn remote_place(&self) -> Option<Result<Place, String>> {
        let o = &self.remote_options;
        if o.off || (o.service.is_none() && !self.settings.bool(ENABLED_SETTING)) {
            return None;
        }
        let service = o.service.clone().unwrap_or_default();
        let place = || {
            let ip = match service.ip {
                Some(ip) => ip,
                None => {
                    let text = self.settings.text(INTERFACE_SETTING);
                    text.trim()
                        .parse()
                        .map_err(|_| format!("the interface '{text}' is no IP address"))?
                }
            };
            Ok(Place {
                ip,
                ports: match service.port.or(o.port) {
                    Some(p) => std::iter::once(p..=p).collect(),
                    None => ports(&self.settings.text(PORTS_SETTING))?,
                },
                base: service.base.clone(),
            })
        };
        Some(place())
    }

    /// Starts, moves or stops the server as the settings and the command line say, then
    /// answers the calls waiting now (called between frames).
    pub fn poll_remote(&mut self) {
        let place = self.remote_place();
        if place != self.remote_place {
            // First the old one goes: the new one may want its port.
            self.remote = None;
            self.remote_place = place.clone();
            if let Err(e) = self.hash_plain_tokens() {
                self.report_error(format!("Remote access: {e}"));
            }
            let started = place.transpose().and_then(|p| {
                p.map(|p| RemoteServer::start(&p, self.wake.clone(), self.remote_dir.clone()))
                    .transpose()
            });
            match started {
                Ok(server) => self.remote = server,
                // Tried again once the settings change.
                Err(e) => self.report_error(format!("Remote access: {e}")),
            }
        }
        let started = Instant::now();
        let mut next = self.remote.as_ref().and_then(|r| r.listener.next());
        while let Some(mut incoming) = next {
            let r = match &incoming.request {
                Ok(req) => self.handle_remote(req, incoming.local),
                Err(e) => json_answer(400, &refused("request", e)),
            };
            let _ = write_response(&mut incoming.stream, &r);
            if started.elapsed() > TURN {
                self.wake.wake();
                break;
            }
            let remote = self.remote.as_ref();
            next = remote.and_then(|r| r.listener.next_within(LINGER));
        }
    }

    /// Who sends `req`, by its token; `local` when from this computer.
    fn remote_caller(&self, req: &Request, local: bool) -> Option<Caller> {
        let token = req
            .header("authorization")
            .and_then(|a| a.strip_prefix("Bearer "))
            .map(str::trim)
            .filter(|t| t.len() >= MIN_TOKEN)?;
        let own = local
            && self
                .remote
                .as_ref()
                .is_some_and(|r| crate::mcp_tokens::same_token(&r.announced.token, token));
        let (client, profile) = if own {
            let profile = self.settings.text(LOCAL_PROFILE_SETTING);
            (
                LOCAL_CLIENT.to_string(),
                Effect::of(&profile).unwrap_or(Effect::Read),
            )
        } else {
            self.token_client(token)?
        };
        Some(Caller {
            client,
            session: String::new(),
            profile,
            can_ask: false,
        })
    }

    /// Answers HTTP request `req`, `local` when it comes from this computer.
    pub fn handle_remote(&mut self, req: &Request, local: bool) -> Response {
        // A browser sends this with what a web page asks for: no page is to reach the program,
        // not even to learn that it runs.
        if req.header("origin").is_some() {
            return json_answer(403, &refused("origin", "Not for web pages"));
        }
        let base = self.remote.as_ref().map_or("", |r| r.base.as_str());
        let path = req.path.strip_prefix(base).unwrap_or("").to_string();
        let method = match path.as_str() {
            "/ping" | "/info" | "/action" => "GET",
            "/call" | "/select" => "POST",
            _ => return json_answer(404, &refused("not_found", "Not found")),
        };
        if req.method != method {
            let mut r = json_answer(405, &refused("method", format!("Use {method}")));
            r.headers.push(("Allow".into(), method.into()));
            return r;
        }
        if path == "/ping" {
            return string_document("OK");
        }
        let Some(caller) = self.remote_caller(req, local) else {
            let mut r = json_answer(401, &refused("token", "A valid bearer token is needed"));
            r.headers.push(("WWW-Authenticate".into(), "Bearer".into()));
            return r;
        };
        match path.as_str() {
            "/info" => json_answer(
                200,
                &Info {
                    variant: seized_core::APP_NAME.into(),
                    version: seized_core::APP_VERSION.into(),
                    pid: std::process::id(),
                    client: caller.client,
                    profile: caller.profile.key().into(),
                },
            ),
            // API-018: one value holds the action and its parameters, as on a command line.
            "/action" => {
                let line = req
                    .fields
                    .iter()
                    .find(|(k, _)| k == "command")
                    .map_or("", |(_, v)| v.as_str());
                let a = match seized_core::action::parse_command_line(line) {
                    Ok((action, c)) => {
                        let parameters = c.params().map(|(k, v)| (k.into(), v.into())).collect();
                        self.remote_call(&caller, &Call { action, parameters })
                    }
                    Err(e) => refused("invalid_arguments", e),
                };
                string_document(
                    &match (a.ok, a.parameters.get(seized_core::action::RESULT)) {
                        (true, Some(text)) => format!("1:{text}"),
                        (true, None) => "1".into(),
                        (false, _) => format!("0:{}", a.message),
                    },
                )
            }
            "/call" => match serde_json::from_slice::<Call>(&req.body) {
                Ok(call) => answer(&self.remote_call(&caller, &call)),
                Err(e) => json_answer(400, &refused("request", e.to_string())),
            },
            _ => match serde_json::from_slice::<Selection>(&req.body) {
                Ok(selection) => answer(&match self.remote_select(&selection) {
                    Ok(()) => Answer {
                        ok: true,
                        ..Answer::default()
                    },
                    Err(e) => refused("failed", e),
                }),
                Err(e) => json_answer(400, &refused("request", e.to_string())),
            },
        }
    }

    /// Runs an action for `caller` as an agent's tool call runs it (ADR-0195 to ADR-0197).
    fn remote_call(&mut self, caller: &Caller, call: &Call) -> Answer {
        let offered = self
            .actions
            .get(&call.action)
            .is_some_and(crate::mcp_offer::offered_to_programs);
        if !offered {
            return refused(
                "unknown_action",
                format!("There is no action {} for other programs", call.action),
            );
        }
        let dialog = self.dialog.is_some() || self.backstage.is_some();
        let msg = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {"name": call.action, "arguments": call.parameters}});
        let reply = match self.mcp_message(caller, &msg) {
            Reply::Answer(a) => a,
            _ => return refused("failed", "The action gave no answer"),
        };
        if self.remote_options.hidden {
            // The caller has decided to end the program; nobody else is there to confirm it.
            self.exit_confirmed |= self.exit_requested;
            if !dialog && (self.dialog.is_some() || self.backstage.is_some()) {
                self.dialog = None;
                self.backstage = None;
                return refused("failed", "The action needs a dialog; give its parameters");
            }
        }
        if let Some(e) = reply.get("error") {
            // Refused before it ran: an agent's batch is running.
            return refused("busy", e["message"].as_str().unwrap_or_default());
        }
        let content = &reply["result"]["structuredContent"];
        if reply["result"]["isError"] != J::Bool(false) {
            return refused(
                content["error"].as_str().unwrap_or("failed"),
                content["message"].as_str().unwrap_or_default(),
            );
        }
        let parameters: Params = content["context"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
            .collect();
        Answer {
            ok: true,
            parameters,
            ..Answer::default()
        }
    }

    /// Selects what a client names (API-017): pages in the page navigator, or objects on one
    /// page in the editor.
    fn remote_select(&mut self, s: &Selection) -> Result<(), String> {
        use seized_core::object::ObjectId;
        if !s.project.is_empty() {
            let path = self
                .open_project_named(&s.project)
                .ok_or_else(|| format!("Project {} is not open", s.project))?;
            self.make_current(&path)?;
        }
        let doc = &self.session().ok_or("No project is open")?.doc;
        let ids = s
            .objects
            .iter()
            .map(|name| {
                name.split_once('/')
                    .and_then(|(class, id)| {
                        doc.get(ObjectId::parse(id)?).filter(|o| o.class == class)
                    })
                    .map(|o| o.id)
                    .ok_or_else(|| format!("There is no object {name}"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        self.select_objects(&ids, s.add)
    }

    /// Selects `ids`: pages in the page navigator, or objects on one page in the editor;
    /// `add` keeps what is selected.
    pub(crate) fn select_objects(
        &mut self,
        ids: &[seized_core::object::ObjectId],
        add: bool,
    ) -> Result<(), String> {
        use crate::dock::Tab;
        use seized_core::props::class::PAGE;
        let doc = &self.session().ok_or("No project is open")?.doc;
        // Everything is checked before anything is selected.
        let mut pages = Vec::new();
        let mut objects = Vec::new();
        let mut on = None;
        for id in ids {
            let o = doc
                .get(*id)
                .ok_or_else(|| format!("There is no object {}", id.0))?;
            if o.class == PAGE {
                pages.push(o.id);
                continue;
            }
            let page = seized_core::find::page_of(doc, o)
                .ok_or_else(|| format!("{} is not placed on a page", id.0))?;
            if *on.get_or_insert(page) != page {
                return Err("The objects are on different pages".into());
            }
            objects.push(o.id);
        }
        match (on, pages.is_empty()) {
            (Some(_), false) => {
                return Err("Select pages or the objects of one page, not both".into());
            }
            (Some(page), true) => {
                self.open_page(page);
                self.focused_tab = Some(Tab::Page(page));
                let selection = &mut self.element_selection;
                if !add || selection.page != Some(page) {
                    selection.ids.clear();
                }
                selection.page = Some(page);
                selection.ids.extend(objects);
            }
            (None, false) => {
                if add {
                    let mut all = self.selection();
                    all.retain(|p| !pages.contains(p));
                    all.append(&mut pages);
                    pages = all;
                }
                crate::navigator::select_pages(self, &pages);
                if !crate::dock::contains(&self.dock, Tab::Pages) {
                    crate::dock::toggle_panel(&mut self.dock, &mut self.flyouts, Tab::Pages);
                }
                crate::dock::open_editor_tab(&mut self.dock, Tab::Pages);
                self.focused_tab = Some(Tab::Pages);
            }
            (None, true) => {
                if !add {
                    self.element_selection.clear();
                }
            }
        }
        Ok(())
    }

    /// Ends remote access until the program is started again (UI-052).
    pub fn stop_remote(&mut self) {
        self.remote_options.off = true;
        self.poll_remote();
    }
}

pub(crate) fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    r.register(
        seized_core::action::ActionDef::new(
            "remote.stop",
            "Stop remote access",
            "Take no calls from other programs until Seized Schematic is started again (UI-052)",
        )
        .channels(crate::actions::NOT_ON_RIBBON)
        .ui_only(),
        |s: &mut AppState, _| {
            s.stop_remote();
            Ok(())
        },
    );
}

#[cfg(test)]
mod tests;
