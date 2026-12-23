//! The MCP server (T13.1, ADR-0194; spec MCP-001): the Model Context Protocol answered by the
//! application itself, so agents work on the instance the user has open. A hand-written
//! JSON-RPC layer; Streamable HTTP on loopback with a bearer token per client, answered on
//! the application thread; stdio through `seized-schematic --mcp`, a bridge to the
//! running instance or a headless one. Every session has a permission profile, every tool
//! an effect; calls beyond the profile are refused, calls hard to undo wait for the user, and
//! every call is written to the audit log (T13.2, ADR-0197).

use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::time::Duration;

use seized_core::action::Effect;
use serde_json::{Value as J, json};

use crate::listener::{Incoming, Listener};
use crate::mcp_tools::take_dry_run;
use crate::state::AppState;
use crate::web_config::{Request, Response, write_response};

/// The protocol revision the server speaks.
pub const PROTOCOL: &str = "2025-06-18";

pub const ENABLED_SETTING: &str = "user.mcp.enabled";
pub const PORT_SETTING: &str = "user.mcp.port";
pub const INTERFACE_SETTING: &str = "user.mcp.interface";
/// One `name token [profile]` per line.
pub const TOKENS_SETTING: &str = "user.mcp.tokens";
/// The profile of the stdio bridge's sessions.
pub const STDIO_PROFILE_SETTING: &str = "user.mcp.stdio_profile";
/// Deleting more objects than this asks the user (MCP-010).
pub const CONFIRM_DELETE_SETTING: &str = "user.mcp.confirm_delete_over";
/// The audit log's file, beside the project (ADR-0197).
pub const AUDIT_FILE: &str = "agent-audit.jsonl";

/// Who sends a message: the client's name, its profile, and whether a user can be asked.
#[derive(Debug, Clone, PartialEq)]
pub struct Caller {
    pub client: String,
    /// The session the call came in on, whose subscriptions it changes (MCP-009).
    pub session: String,
    pub profile: Effect,
    pub can_ask: bool,
}

/// Why an HTTP request is not answered at once.
enum Waiting {
    /// It waits for the user (ADR-0197).
    Ask(Held),
    /// It started a batch (ADR-0196).
    Batch,
    /// It opened session `0`'s stream of notifications (MCP-009).
    Stream(String),
}

/// A call waiting for the user's answer (MCP-010).
#[derive(Debug, Clone, PartialEq)]
pub struct Held {
    pub caller: Caller,
    pub message: J,
    /// What the window asks.
    pub question: String,
}

/// A held call and the connection its answer goes to.
pub struct Pending {
    pub held: Held,
    stream: Option<std::net::TcpStream>,
}

/// What a message gets: an answer, nothing (a notification), a question to the user first,
/// or a batch that runs over the next frames (ADR-0196).
#[derive(Debug, Clone, PartialEq)]
pub enum Reply {
    Answer(J),
    Nothing,
    Ask(Held),
    Running,
}

/// A batch running one call per frame (ADR-0196).
/// Where the histories an agent's call may change stood before it (ADR-0196): the open
/// project's, with its path so a call that switches projects leaves the new one alone, and the
/// open configurator model's.
#[derive(Debug, Clone)]
pub struct Marks {
    project: Option<(PathBuf, u64)>,
    model: Option<u64>,
}

pub struct Running {
    pub caller: Caller,
    /// The request's id, which its answer and a cancellation name.
    pub id: J,
    calls: Vec<(String, J)>,
    pub next: usize,
    /// The histories' marks before its first call.
    marks: Marks,
    results: Vec<J>,
    started: std::time::Instant,
    arguments: J,
    stream: Option<std::net::TcpStream>,
    /// The answer once it ended, for the tests' way in.
    pub answered: Option<Response>,
    /// The tool the agent called: `batch`, or a long operation run in steps (ADR-0207).
    tool: String,
    /// The client's progress token: each step is reported (ADR-0207).
    progress_token: Option<J>,
    /// The steps' results make one answer of the called tool (a check run class by class).
    merge: bool,
}

impl Running {
    /// `k of n` for the window.
    pub fn progress(&self) -> (usize, usize) {
        (self.next, self.calls.len())
    }
}

/// The session of a stdio client answered in-process (MCP-009: its subscriptions).
pub const STDIO_SESSION: &str = "stdio";

/// The file a running server announces itself in, for the stdio bridge.
pub const DISCOVERY_FILE: &str = "mcp.json";

/// One connected agent (MCP-001): named after its token.
#[derive(Debug, Clone, PartialEq)]
pub struct McpSession {
    pub client: String,
    pub profile: Effect,
    /// The name and version the client gave on initialisation.
    pub client_info: String,
}

/// The running server: its listener, its sessions and the stdio bridge's token.
pub struct McpServer {
    listener: Listener,
    pub address: String,
    pub sessions: BTreeMap<String, McpSession>,
    /// Calls waiting for the user, oldest first.
    pub pending: Vec<Pending>,
    bridge_token: String,
    discovery: PathBuf,
    /// The sessions' open streams of notifications (MCP-009: `GET /mcp`).
    streams: BTreeMap<String, std::net::TcpStream>,
}

impl Drop for McpServer {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.discovery);
    }
}

pub(crate) fn random_token() -> String {
    format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    )
}

/// Whether two tokens are the same, in a time that does not tell how much of them is.
pub(crate) fn same_token(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

/// The tokens of setting text `text`: `name token [profile]` per line, edit by default.
fn tokens(text: &str) -> Vec<(String, String, Effect)> {
    text.lines()
        .filter_map(|l| {
            let mut w = l.split_whitespace();
            let name = w.next()?.to_string();
            let token = w.next()?.to_string();
            let profile = w.next().and_then(Effect::of).unwrap_or(Effect::Edit);
            Some((name, token, profile))
        })
        .collect()
}

fn error(id: &J, code: i64, message: &str) -> J {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn result(id: &J, r: J) -> J {
    json!({"jsonrpc": "2.0", "id": id, "result": r})
}

impl AppState {
    /// Adds a token for client `name` to the settings (MCP-001); the token.
    pub fn new_mcp_token(&mut self, name: &str) -> Result<String, String> {
        let name = name.trim();
        if name.is_empty() || name.contains(char::is_whitespace) {
            return Err("A token's name is one word".into());
        }
        // The names of clients that come without a token of the list.
        if matches!(name, "stdio" | crate::remote::LOCAL_CLIENT) {
            return Err(format!("{name} is the program's own name for a client"));
        }
        let mut list = tokens(&self.settings.text(TOKENS_SETTING));
        if list.iter().any(|(n, _, _)| n == name) {
            return Err(format!("There is a token named {name} already"));
        }
        let token = random_token();
        list.push((name.to_string(), token.clone(), Effect::Edit));
        let text: String = list
            .iter()
            .map(|(n, t, p)| format!("{n} {t} {}\n", p.key()))
            .collect();
        self.set_setting(TOKENS_SETTING, seized_core::value::Value::Text(text))?;
        Ok(token)
    }

    /// The client a bearer token belongs to, with its profile.
    fn mcp_client(&self, token: &str) -> Option<(String, Effect)> {
        if self
            .mcp
            .as_ref()
            .is_some_and(|m| same_token(&m.bridge_token, token))
        {
            return Some(("stdio".into(), self.stdio_profile()));
        }
        self.token_client(token)
    }

    /// The client a token of the settings belongs to, with its profile: agents and programs
    /// under remote control alike (ADR-0223).
    pub(crate) fn token_client(&self, token: &str) -> Option<(String, Effect)> {
        tokens(&self.settings.text(TOKENS_SETTING))
            .into_iter()
            .find(|(_, t, _)| same_token(t, token))
            .map(|(n, _, p)| (n, p))
    }

    /// The profile of stdio sessions.
    pub fn stdio_profile(&self) -> Effect {
        Effect::of(&self.settings.text(STDIO_PROFILE_SETTING)).unwrap_or(Effect::Edit)
    }

    /// Starts or stops the server as the settings say, then answers the requests waiting now
    /// (called between frames and by the headless runner).
    pub fn poll_mcp(&mut self) {
        let on = self.settings.bool(ENABLED_SETTING);
        if !on {
            self.end_batch(Err("cancelled: the server was switched off".into()));
            self.mcp = None;
            return;
        }
        // ADR-0196: the running batch's next call, once a frame.
        self.step_mcp();
        // MCP-009: what subscribers are owed goes down their streams.
        self.deliver_notifications();
        if self.mcp.is_none()
            && let Err(e) = self.start_mcp()
        {
            self.settings
                .set(ENABLED_SETTING, seized_core::value::Value::Bool(false))
                .ok();
            self.report_error(format!("MCP server: {e}"));
            return;
        }
        loop {
            let Some(m) = &self.mcp else { return };
            let Some(Incoming {
                request,
                mut stream,
                ..
            }) = m.listener.next()
            else {
                return;
            };
            match request {
                Ok(req) => match self.mcp_http(&req) {
                    Ok(r) => {
                        let _ = write_response(&mut stream, &r);
                    }
                    // ADR-0197: the connection waits for the user's answer.
                    Err(Waiting::Ask(held)) => self.hold(held, Some(stream)),
                    // ADR-0196: or for the batch's end.
                    Err(Waiting::Batch) => {
                        if let Some(r) = self.mcp_running.as_mut() {
                            r.stream = Some(stream);
                        }
                    }
                    // MCP-009: an event stream stays open for the session's notifications.
                    Err(Waiting::Stream(session)) => {
                        let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: keep-alive\r\n\r\n";
                        let _ = stream.set_write_timeout(Some(Duration::from_secs(1)));
                        if stream.write_all(head.as_bytes()).is_ok()
                            && let Some(m) = self.mcp.as_mut()
                        {
                            m.streams.insert(session, stream);
                        }
                    }
                },
                Err(e) => {
                    let _ = write_response(&mut stream, &json_response(400, &json!({"error": e})));
                }
            }
        }
    }

    /// Publishes the subscribers' notifications and writes them down the open streams as
    /// server-sent events; a stream that fails is closed, its notifications kept.
    fn deliver_notifications(&mut self) {
        self.publish_mcp_changes();
        let sessions: Vec<String> = self
            .mcp
            .as_ref()
            .map(|m| m.streams.keys().cloned().collect())
            .unwrap_or_default();
        for session in sessions {
            let owed = self.take_notifications(&session);
            if owed.is_empty() {
                continue;
            }
            let Some(m) = self.mcp.as_mut() else { return };
            let Some(stream) = m.streams.get_mut(&session) else {
                continue;
            };
            let text: String = owed
                .iter()
                .map(|n| format!("event: message\ndata: {n}\n\n"))
                .collect();
            if stream
                .write_all(text.as_bytes())
                .and_then(|()| stream.flush())
                .is_err()
            {
                m.streams.remove(&session);
                if let Some(sub) = self.mcp_subscribers.get_mut(&session) {
                    sub.outbox.splice(0..0, owed);
                }
            }
        }
    }

    fn hold(&mut self, held: Held, stream: Option<std::net::TcpStream>) {
        match self.mcp.as_mut() {
            Some(m) => m.pending.push(Pending { held, stream }),
            None => {
                if let Some(mut s) = stream {
                    let _ =
                        write_response(&mut s, &json_response(503, &json!({"error": "stopped"})));
                }
            }
        }
    }

    fn start_mcp(&mut self) -> Result<(), String> {
        let interface = self.settings.text(INTERFACE_SETTING);
        let interface = if interface.trim().is_empty() {
            "127.0.0.1".to_string()
        } else {
            interface.trim().to_string()
        };
        let port = self.settings.int(PORT_SETTING);
        let addr = format!("{interface}:{port}");
        let listener =
            Listener::bind(&addr, self.wake.clone()).map_err(|e| format!("{addr}: {e}"))?;
        let port = listener.address.port();
        let bridge_token = random_token();
        let discovery = self.config.root.join(DISCOVERY_FILE);
        // Whoever reads the token may do what the user lets agents do.
        seized_remote::registry::write_private(
            &discovery,
            &json!({"port": port, "token": bridge_token, "pid": std::process::id()}).to_string(),
        )
        .map_err(|e| format!("{}: {e}", discovery.display()))?;
        self.mcp = Some(McpServer {
            listener,
            address: format!("http://{interface}:{port}/mcp"),
            sessions: BTreeMap::new(),
            pending: Vec::new(),
            bridge_token,
            discovery,
            streams: BTreeMap::new(),
        });
        Ok(())
    }

    /// Answers HTTP request `req` to the server (ADR-0194): `POST /mcp` with a bearer token and,
    /// after initialisation, the session header. A call that must ask the user first is held
    /// (its answer comes from [`AppState::answer_mcp`]); the response here is then empty.
    /// The tests' way in: the listener keeps the held call's connection instead.
    #[cfg(test)]
    pub fn handle_mcp_http(&mut self, req: &Request) -> Response {
        match self.mcp_http(req) {
            Ok(r) => r,
            Err(Waiting::Batch) => Response {
                status: 0,
                content_type: String::new(),
                headers: Vec::new(),
                body: Vec::new(),
            },
            Err(Waiting::Ask(held)) => {
                self.hold(held, None);
                Response {
                    status: 0,
                    content_type: String::new(),
                    headers: Vec::new(),
                    body: Vec::new(),
                }
            }
            Err(Waiting::Stream(_)) => Response {
                status: 0,
                content_type: "text/event-stream".into(),
                headers: Vec::new(),
                body: Vec::new(),
            },
        }
    }

    fn mcp_http(&mut self, req: &Request) -> Result<Response, Waiting> {
        if req.path != "/mcp" {
            return Ok(json_response(404, &json!({"error": "not found"})));
        }
        let token = req
            .header("authorization")
            .and_then(|a| a.strip_prefix("Bearer "))
            .map(str::trim);
        let Some((client, profile)) = token.and_then(|t| self.mcp_client(t)) else {
            let mut r = json_response(401, &json!({"error": "a valid bearer token is needed"}));
            r.headers.push(("WWW-Authenticate".into(), "Bearer".into()));
            return Ok(r);
        };
        let session = req.header("mcp-session-id").map(str::to_string);
        match req.method.as_str() {
            "DELETE" => {
                if let (Some(s), Some(m)) = (&session, self.mcp.as_mut()) {
                    m.sessions.remove(s);
                    m.streams.remove(s);
                    self.mcp_subscribers.remove(s);
                }
                Ok(json_response(200, &json!({})))
            }
            // MCP-009: the server-to-client stream of the session's notifications.
            "GET" => match session.filter(|s| {
                self.mcp
                    .as_ref()
                    .is_some_and(|m| m.sessions.contains_key(s))
            }) {
                Some(s) => Err(Waiting::Stream(s)),
                None => Ok(json_response(
                    400,
                    &error(&J::Null, -32600, "Initialise first: no such session"),
                )),
            },
            "POST" => {
                let msg: J = match serde_json::from_slice(&req.body) {
                    Ok(m) => m,
                    Err(e) => {
                        return Ok(json_response(400, &error(&J::Null, -32700, &e.to_string())));
                    }
                };
                let initialize = msg.get("method").and_then(J::as_str) == Some("initialize");
                let id = if initialize {
                    let id = uuid::Uuid::new_v4().simple().to_string();
                    let info = msg
                        .pointer("/params/clientInfo")
                        .map(|c| {
                            format!(
                                "{} {}",
                                c.get("name").and_then(J::as_str).unwrap_or(""),
                                c.get("version").and_then(J::as_str).unwrap_or("")
                            )
                            .trim()
                            .to_string()
                        })
                        .unwrap_or_default();
                    if let Some(m) = self.mcp.as_mut() {
                        m.sessions.insert(
                            id.clone(),
                            McpSession {
                                client: client.clone(),
                                profile,
                                client_info: info,
                            },
                        );
                    }
                    id
                } else {
                    match session.filter(|s| {
                        self.mcp
                            .as_ref()
                            .is_some_and(|m| m.sessions.contains_key(s))
                    }) {
                        Some(s) => s,
                        None => {
                            return Ok(json_response(
                                400,
                                &error(&J::Null, -32600, "Initialise first: no such session"),
                            ));
                        }
                    }
                };
                let caller = Caller {
                    client,
                    session: id.clone(),
                    profile,
                    can_ask: true,
                };
                let mut r = match self.mcp_message(&caller, &msg) {
                    Reply::Answer(answer) => json_response(200, &answer),
                    Reply::Nothing => Response {
                        status: 202,
                        content_type: "application/json".into(),
                        headers: Vec::new(),
                        body: Vec::new(),
                    },
                    Reply::Ask(held) => return Err(Waiting::Ask(held)),
                    Reply::Running => return Err(Waiting::Batch),
                };
                r.headers.push(("Mcp-Session-Id".into(), id));
                Ok(r)
            }
            _ => Ok(json_response(
                405,
                &json!({"error": "POST a message, GET the session's notifications, or DELETE the session"}),
            )),
        }
    }

    /// Answers JSON-RPC message (or batch) `msg` from `caller`. A batch never waits for the
    /// user: a call in it that would ask is refused.
    pub fn mcp_message(&mut self, caller: &Caller, msg: &J) -> Reply {
        if let J::Array(batch) = msg {
            let quiet = Caller {
                can_ask: false,
                ..caller.clone()
            };
            let answers: Vec<J> = batch
                .iter()
                .filter_map(|m| match self.mcp_one(&quiet, m) {
                    Reply::Answer(a) => Some(a),
                    _ => None,
                })
                .collect();
            return if answers.is_empty() {
                Reply::Nothing
            } else {
                Reply::Answer(J::Array(answers))
            };
        }
        self.mcp_one(caller, msg)
    }

    fn mcp_one(&mut self, caller: &Caller, msg: &J) -> Reply {
        let Some(id) = msg.get("id").cloned() else {
            // ADR-0196: the client cancels its running batch.
            if msg.get("method").and_then(J::as_str) == Some("notifications/cancelled")
                && let Some(request) = msg.pointer("/params/requestId")
                && self
                    .mcp_running
                    .as_ref()
                    .is_some_and(|r| r.id == *request && r.caller.client == caller.client)
            {
                self.end_batch(Err("cancelled by the agent".into()));
            }
            return Reply::Nothing;
        };
        let Some(method) = msg.get("method").and_then(J::as_str) else {
            return Reply::Answer(error(&id, -32600, "A request names its method"));
        };
        let params = msg.get("params").cloned().unwrap_or(J::Null);
        Reply::Answer(match method {
            "initialize" => result(
                &id,
                json!({
                    "protocolVersion": PROTOCOL,
                    "capabilities": {"tools": {"listChanged": false}, "resources": {"subscribe": true, "listChanged": false}, "prompts": {"listChanged": false}},
                    "serverInfo": {"name": "seized-schematic", "version": seized_core::APP_VERSION},
                    "instructions": "Seized Schematic: the project the user has open. Read it with project.tree or the resource seized://project/tree."
                }),
            ),
            "ping" => result(&id, json!({})),
            "tools/list" => result(&id, json!({"tools": self.tool_list()})),
            "tools/call" => return self.call_tool(caller, &id, msg, &params, false),
            "resources/list" => {
                let mut list = json!([{
                    "uri": TREE_URI,
                    "name": "project-tree",
                    "title": "Project tree",
                    "description": "The open project and its pages",
                    "mimeType": "application/json"
                }, {
                    "uri": crate::mcp_read::PROJECT_URI,
                    "name": "project",
                    "title": "Project summary",
                    "description": "The open project, its pages and how many objects of each class it holds",
                    "mimeType": "application/json"
                }, {
                    "uri": crate::mcp_live::SELECTION_URI,
                    "name": "selection",
                    "title": "Selection",
                    "description": "What the user has selected on the open page",
                    "mimeType": "application/json"
                }, {
                    "uri": crate::mcp_live::VIEW_URI,
                    "name": "view",
                    "title": "View",
                    "description": "The page the user is looking at and the pages open in the editor",
                    "mimeType": "application/json"
                }, {
                    "uri": TOOLS_URI,
                    "name": "tool-catalogue",
                    "title": "Tool catalogue",
                    "description": "Every tool with its schema, the profile it needs and the requirements it serves",
                    "mimeType": "application/json"
                }]);
                if let J::Array(a) = &mut list {
                    a.extend(crate::mcp_prompts::guidance_list());
                }
                result(&id, json!({"resources": list}))
            }
            "resources/read" => match params.get("uri").and_then(J::as_str) {
                Some(TOOLS_URI) => result(
                    &id,
                    json!({"contents": [{
                        "uri": TOOLS_URI,
                        "mimeType": "application/json",
                        "text": J::Array(self.tool_catalogue()).to_string()
                    }]}),
                ),
                Some(u @ (crate::mcp_live::SELECTION_URI | crate::mcp_live::VIEW_URI)) => {
                    let v = if u == crate::mcp_live::SELECTION_URI {
                        self.selection_resource()
                    } else {
                        self.view_resource()
                    };
                    result(
                        &id,
                        json!({"contents": [{"uri": u, "mimeType": "application/json", "text": v.to_string()}]}),
                    )
                }
                Some(u) if self.guidance_resource(u).is_some() => {
                    let v = self.guidance_resource(u).unwrap_or_default();
                    result(
                        &id,
                        json!({"contents": [{"uri": u, "mimeType": "application/json", "text": v.to_string()}]}),
                    )
                }
                Some(TREE_URI) => result(
                    &id,
                    json!({"contents": [{
                        "uri": TREE_URI,
                        "mimeType": "application/json",
                        "text": self.project_tree().to_string()
                    }]}),
                ),
                Some(other) => match self.read_model_resource(other) {
                    Some(Ok(v)) => result(
                        &id,
                        json!({"contents": [{
                            "uri": other,
                            "mimeType": "application/json",
                            "text": v.to_string()
                        }]}),
                    ),
                    Some(Err(e)) => error(&id, -32602, &e),
                    None => error(&id, -32602, &format!("There is no resource {other}")),
                },
                None => error(&id, -32602, "Name the resource's uri"),
            },
            "resources/subscribe" => match params.get("uri").and_then(J::as_str) {
                Some(uri) => match self.subscribe(&caller.session, uri) {
                    Ok(()) => result(&id, json!({})),
                    Err(e) => error(&id, -32602, &e),
                },
                None => error(&id, -32602, "Name the resource's uri"),
            },
            "resources/unsubscribe" => {
                if let Some(uri) = params.get("uri").and_then(J::as_str) {
                    self.unsubscribe(&caller.session, uri);
                }
                result(&id, json!({}))
            }
            "prompts/list" => result(&id, json!({"prompts": crate::mcp_prompts::prompt_list()})),
            "prompts/get" => match self.prompt(
                params.get("name").and_then(J::as_str).unwrap_or(""),
                params.get("arguments").unwrap_or(&J::Null),
            ) {
                Ok(p) => result(&id, p),
                Err(e) => error(&id, -32602, &e),
            },
            "resources/templates/list" => result(
                &id,
                json!({"resourceTemplates": crate::mcp_read::templates()}),
            ),
            other => error(&id, -32601, &format!("Method {other} is not offered")),
        })
    }

    /// Calls a tool (MCP-010): the profile checked, a call hard to undo held for the user
    /// unless `confirmed`, the call written to the audit log.
    fn call_tool(
        &mut self,
        caller: &Caller,
        id: &J,
        msg: &J,
        params: &J,
        confirmed: bool,
    ) -> Reply {
        let Some(name) = params.get("name").and_then(J::as_str) else {
            return Reply::Answer(error(id, -32602, "Name the tool"));
        };
        // ADR-0196: nothing runs beside a batch, so nothing falls into its step.
        if self.mcp_running.is_some() {
            return Reply::Answer(error(
                id,
                -32000,
                "Busy: a batch is running; try again when it ends",
            ));
        }
        if name == "batch" {
            return self.start_batch(caller, id, params);
        }
        let Some(effect) = self.tool_effect(name) else {
            return Reply::Answer(error(id, -32602, &format!("There is no tool {name}")));
        };
        let mut args = params.get("arguments").cloned().unwrap_or(json!({}));
        let started = std::time::Instant::now();
        let refuse = |kind: &str, text: String, extra: J| {
            let mut structured = json!({"error": kind, "message": text});
            if let (Some(o), J::Object(e)) = (structured.as_object_mut(), extra) {
                o.extend(e);
            }
            result(
                id,
                json!({
                    "content": [{"type": "text", "text": text}],
                    "structuredContent": structured,
                    "isError": true
                }),
            )
        };
        if effect > caller.profile {
            let text = format!(
                "{name} needs the {} profile; this session has {}",
                effect.key(),
                caller.profile.key()
            );
            self.audit(caller, name, &args, "permission", &text, started);
            return Reply::Answer(refuse(
                "permission",
                text,
                json!({"needs": effect.key(), "profile": caller.profile.key()}),
            ));
        }
        // ADR-0202: the arguments are checked before anything runs.
        if let Err(e) = self
            .tool_schema(name)
            .map_or(Ok(()), |schema| crate::mcp_edit::validate(&schema, &args))
        {
            self.audit(caller, name, &args, "invalid", &e, started);
            return Reply::Answer(refuse("invalid_arguments", e, json!({})));
        }
        // ADR-0207: a full check with a progress token runs class by class over frames.
        if name == "checks.run"
            && let Some(token) = progress_token(params)
        {
            return self.start_long_check(caller, id, args, token);
        }
        // The schemas offer `dry_run` only to tools that edit the project alone.
        if take_dry_run(&mut args) {
            let r = self.dry_run(|s| s.run_tool_named(caller, name, &args));
            let (outcome, text) = match &r {
                Ok(_) => ("dry_run", String::new()),
                Err(e) => ("error", e.clone()),
            };
            self.audit(caller, name, &args, outcome, &text, started);
            return Reply::Answer(match r {
                Ok(v) => result(
                    id,
                    json!({
                        "content": [{"type": "text", "text": v.to_string()}],
                        "structuredContent": v,
                        "isError": false
                    }),
                ),
                Err(e) => refuse("failed", e, json!({})),
            });
        }
        if !confirmed && let Some(question) = self.needs_confirmation(caller, name, &args) {
            if !caller.can_ask {
                let text = format!("{question}: nobody can confirm it here");
                self.audit(caller, name, &args, "refused", &text, started);
                return Reply::Answer(refuse("refused", text, json!({})));
            }
            return Reply::Ask(Held {
                caller: caller.clone(),
                message: msg.clone(),
                question,
            });
        }
        // ADR-0196: one call, one step named after the agent and the tool; a failure leaves
        // nothing behind.
        let marks = self.agent_marks_now();
        let r = self.run_tool_named(caller, name, &args);
        match &r {
            Ok(_) => self.commit_agent_step(&marks, &format!("Agent {}: {name}", caller.client)),
            Err(_) => self.roll_back_agent(&marks),
        }
        let (outcome, text) = match &r {
            Ok(_) => ("ok", String::new()),
            Err(e) => ("error", e.clone()),
        };
        self.audit(caller, name, &args, outcome, &text, started);
        Reply::Answer(match r {
            Ok(v) => result(id, success(v)),
            Err(e) => refuse("failed", e, json!({})),
        })
    }

    /// What the user is asked before tool `name` runs with `args`, if anything (MCP-010).
    fn needs_confirmation(&self, caller: &Caller, name: &str, args: &J) -> Option<String> {
        if name == "objects.delete" {
            let n = args.get("ids").and_then(J::as_array).map_or(0, Vec::len);
            let limit = usize::try_from(self.settings.int(CONFIRM_DELETE_SETTING)).unwrap_or(0);
            if n > limit {
                return Some(format!(
                    "Agent {} wants to delete {n} objects",
                    caller.client
                ));
            }
        }
        if name == "config.generate_schematic" {
            return Some(format!(
                "Agent {} wants to generate project {} in {} and open it in place of this one",
                caller.client,
                args.get("name").and_then(J::as_str).unwrap_or(""),
                args.get("folder").and_then(J::as_str).unwrap_or(""),
            ));
        }
        if name == "checkpoint.revert"
            && let Some(cp) = args.get("name").and_then(J::as_str)
        {
            let n = self.user_steps_since(&caller.client, cp);
            if n > 0 {
                return Some(format!(
                    "Agent {} wants to revert to checkpoint {cp}, taking back {n} of your own steps",
                    caller.client
                ));
            }
        }
        if name == "pages.delete"
            && let Some(doc) = self.session().map(|s| &s.doc)
        {
            let pages: Vec<seized_core::object::ObjectId> = args
                .get("pages")
                .and_then(J::as_array)
                .into_iter()
                .flatten()
                .filter_map(|p| p.as_str().and_then(seized_core::object::ObjectId::parse))
                .collect();
            let n = doc
                .iter()
                .filter(|o| {
                    seized_core::find::page_of(doc, o).is_some_and(|p| pages.contains(&p))
                        && !pages.contains(&o.id)
                })
                .count();
            let limit = usize::try_from(self.settings.int(CONFIRM_DELETE_SETTING)).unwrap_or(0);
            if n > limit {
                return Some(format!(
                    "Agent {} wants to delete {} pages holding {n} objects",
                    caller.client,
                    pages.len()
                ));
            }
        }
        None
    }

    /// Starts batch `params` (ADR-0196, ADR-0202): every call's tool, arguments and profile
    /// checked first, a failure naming its operation (from 1); then run one per frame by
    /// [`AppState::step_mcp`], or, as a dry run, all at once and rolled back.
    fn start_batch(&mut self, caller: &Caller, id: &J, params: &J) -> Reply {
        let mut args = params.get("arguments").cloned().unwrap_or(json!({}));
        let started = std::time::Instant::now();
        let refuse = |kind: &str, text: String, operation: Option<(usize, &str)>| {
            let mut structured = json!({"error": kind, "message": text});
            if let Some((k, tool)) = operation {
                structured["operation"] = json!(k);
                structured["tool"] = json!(tool);
            }
            result(
                id,
                json!({
                    "content": [{"type": "text", "text": text}],
                    "structuredContent": structured,
                    "isError": true
                }),
            )
        };
        if let Some(schema) = self.tool_schema("batch")
            && let Err(e) = crate::mcp_edit::validate(&schema, &args)
        {
            self.audit(caller, "batch", &args, "invalid", &e, started);
            return Reply::Answer(refuse("invalid_arguments", e, None));
        }
        let dry_run = take_dry_run(&mut args);
        let list = args["calls"].as_array().cloned().unwrap_or_default();
        let mut calls = Vec::new();
        for (k, c) in list.iter().enumerate() {
            let k = k + 1;
            let name = c.get("name").and_then(J::as_str).unwrap_or("");
            let mut a = c.get("arguments").cloned().unwrap_or(json!({}));
            let checked = match self
                .tool_effect(name)
                .filter(|_| !matches!(name, "batch" | "history.undo" | "history.redo"))
            {
                None => Err(("unknown_tool", format!("There is no tool {name}"))),
                Some(effect) if effect > caller.profile => Err((
                    "permission",
                    format!(
                        "{name} needs the {} profile; this session has {}",
                        effect.key(),
                        caller.profile.key()
                    ),
                )),
                Some(_) if dry_run && self.tool_effect(name) > Some(Effect::Edit) => Err((
                    "dry_run_unsupported",
                    format!("{name} reaches outside the project: a dry run could not take it back"),
                )),
                Some(_) => self
                    .tool_schema(name)
                    .map_or(Ok(()), |schema| crate::mcp_edit::validate(&schema, &a))
                    .and_then(|()| {
                        if take_dry_run(&mut a) {
                            Err("dry_run belongs to the batch, not to its calls".into())
                        } else {
                            Ok(())
                        }
                    })
                    .map_err(|e| ("invalid_arguments", e)),
            };
            let checked = checked.and_then(|()| match self.needs_confirmation(caller, name, &a) {
                Some(q) if !dry_run => Err((
                    "refused",
                    format!("{q}: a batch cannot wait for an answer; call it alone"),
                )),
                _ => Ok(()),
            });
            if let Err((kind, e)) = checked {
                let text = format!("Operation {k} ({name}): {e}");
                self.audit(caller, "batch", &args, kind, &text, started);
                return Reply::Answer(refuse(kind, text, Some((k, name))));
            }
            calls.push((name.to_string(), a));
        }
        if dry_run {
            let mut failed = None;
            let r = self.dry_run(|s| {
                let mut results = Vec::new();
                for (k, (name, a)) in calls.iter().enumerate() {
                    match s.run_tool_named(caller, name, a) {
                        Ok(v) => results.push(v),
                        Err(e) => {
                            failed = Some((k + 1, name.clone()));
                            return Err(format!("Operation {} ({name}): {e}", k + 1));
                        }
                    }
                }
                Ok(json!({"results": results, "calls": calls.len()}))
            });
            let (outcome, text) = match &r {
                Ok(_) => ("dry_run", String::new()),
                Err(e) => ("error", e.clone()),
            };
            self.audit(caller, "batch", &args, outcome, &text, started);
            return Reply::Answer(match r {
                Ok(v) => result(
                    id,
                    json!({
                        "content": [{"type": "text", "text": v.to_string()}],
                        "structuredContent": v,
                        "isError": false
                    }),
                ),
                Err(e) => refuse("failed", e, failed.as_ref().map(|(k, n)| (*k, n.as_str()))),
            });
        }
        let marks = self.agent_marks_now();
        self.mcp_running = Some(Running {
            caller: caller.clone(),
            id: id.clone(),
            calls,
            next: 0,
            marks,
            results: Vec::new(),
            started,
            arguments: args,
            stream: None,
            answered: None,
            tool: "batch".into(),
            progress_token: progress_token(params),
            merge: false,
        });
        Reply::Running
    }

    /// Starts a check run in steps, one check class a frame, reported to progress token
    /// `token` and cancellable (ADR-0207); its answer is one check run's.
    fn start_long_check(&mut self, caller: &Caller, id: &J, args: J, token: J) -> Reply {
        use seized_core::check;
        let wanted: Option<Vec<u64>> = args
            .get("numbers")
            .and_then(J::as_array)
            .map(|a| a.iter().filter_map(J::as_u64).collect());
        let mut classes: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for r in check::rules() {
            let n = r.number();
            let class = check::class_of(n).0;
            if class != seized_core::part_check::CLASS
                && wanted.as_ref().is_none_or(|w| w.contains(&u64::from(n)))
            {
                classes.entry(class).or_default().push(n);
            }
        }
        let calls: Vec<(String, J)> = classes
            .into_values()
            .map(|numbers| {
                let mut a = args.clone();
                a["numbers"] = json!(numbers);
                ("checks.run".to_string(), a)
            })
            .collect();
        if calls.is_empty() {
            return Reply::Answer(error(id, -32602, "No check has those numbers"));
        }
        let marks = self.agent_marks_now();
        self.mcp_running = Some(Running {
            caller: caller.clone(),
            id: id.clone(),
            calls,
            next: 0,
            marks,
            results: Vec::new(),
            started: std::time::Instant::now(),
            arguments: args,
            stream: None,
            answered: None,
            tool: "checks.run".into(),
            progress_token: Some(token),
            merge: true,
        });
        Reply::Running
    }

    /// Runs the running batch's next call (once a frame); at its end, or on a failure, ends
    /// it. Whether one is running.
    pub fn step_mcp(&mut self) -> bool {
        let Some((caller, (name, args))) = self
            .mcp_running
            .as_ref()
            .and_then(|r| r.calls.get(r.next).map(|c| (r.caller.clone(), c.clone())))
        else {
            if self.mcp_running.is_some() {
                self.end_batch(Ok(()));
            }
            return false;
        };
        match self.run_tool_named(&caller, &name, &args) {
            Ok(v) => {
                let mut report = None;
                if let Some(r) = self.mcp_running.as_mut() {
                    r.results.push(v);
                    r.next += 1;
                    report = r.progress_token.clone().map(|token| {
                        (
                            r.caller.session.clone(),
                            json!({"jsonrpc": "2.0", "method": "notifications/progress", "params": {
                                "progressToken": token,
                                "progress": r.next,
                                "total": r.calls.len(),
                                "message": format!("{name}: {} of {}", r.next, r.calls.len()),
                            }}),
                        )
                    });
                }
                if let Some((session, n)) = report {
                    self.notify(&session, n);
                }
                true
            }
            Err(e) => {
                let k = self.mcp_running.as_ref().map_or(0, |r| r.next) + 1;
                self.end_batch(Err(format!("Operation {k} ({name}): {e}")));
                false
            }
        }
    }

    /// Ends the running batch: done, its steps one named step; failed or cancelled, rolled
    /// back. The answer goes to its connection.
    pub fn end_batch(&mut self, outcome: Result<(), String>) {
        let Some(mut r) = self.mcp_running.take() else {
            return;
        };
        let label = format!("Agent {}: {}", r.caller.client, r.tool);
        let (answer, audit) = match outcome {
            Ok(()) if r.next == r.calls.len() => {
                self.commit_agent_step(&r.marks, &label);
                let v = if r.merge {
                    merged_checks(&r.results)
                } else {
                    json!({"results": r.results, "calls": r.calls.len()})
                };
                (
                    result(
                        &r.id,
                        json!({
                            "content": [{"type": "text", "text": v.to_string()}],
                            "structuredContent": v,
                            "isError": false
                        }),
                    ),
                    ("ok", String::new()),
                )
            }
            other => {
                let text = other.err().unwrap_or_else(|| "cancelled".into());
                self.roll_back_agent(&r.marks);
                let kind = if text.starts_with("cancelled") {
                    "cancelled"
                } else {
                    "failed"
                };
                (
                    result(
                        &r.id,
                        json!({
                            "content": [{"type": "text", "text": text}],
                            "structuredContent": if kind == "failed" {
                                json!({
                                    "error": kind,
                                    "message": text,
                                    "done": r.next,
                                    "operation": r.next + 1,
                                    "tool": r.calls.get(r.next).map(|c| c.0.as_str())
                                })
                            } else {
                                json!({"error": kind, "message": text, "done": r.next})
                            },
                            "isError": true
                        }),
                    ),
                    (kind, text),
                )
            }
        };
        self.audit(
            &r.caller,
            &r.tool,
            &r.arguments,
            audit.0,
            &audit.1,
            r.started,
        );
        let resp = json_response(200, &answer);
        if let Some(mut s) = r.stream.take() {
            let _ = write_response(&mut s, &resp);
        }
        r.answered = Some(resp);
        self.mcp_finished = Some(r);
    }

    /// Where the histories an agent's call may change stand now.
    fn agent_marks_now(&self) -> Marks {
        Marks {
            project: self
                .project
                .as_ref()
                .map(|p| (p.path.clone(), p.session.history.mark())),
            model: self
                .config_workbench
                .as_ref()
                .and_then(|w| w.model.as_ref())
                .map(|m| m.session.history.mark()),
        }
    }

    /// The histories' sessions still the ones `marks` were taken on, with their marks.
    fn marked_sessions(&mut self, marks: &Marks) -> Vec<(&mut seized_core::command::Session, u64)> {
        let mut out = Vec::new();
        if let (Some((path, m)), Some(p)) = (&marks.project, self.project.as_mut())
            && &p.path == path
        {
            out.push((&mut p.session, *m));
        }
        if let (Some(m), Some(model)) = (
            marks.model,
            self.config_workbench
                .as_mut()
                .and_then(|w| w.model.as_mut()),
        ) {
            out.push((&mut model.session, m));
        }
        out
    }

    /// Makes what an agent's call did since `marks` one step named `label` in each history
    /// it changed (ADR-0196), and highlights what it changed in the project.
    fn commit_agent_step(&mut self, marks: &Marks, label: &str) {
        for (s, m) in self.marked_sessions(marks) {
            s.history.squash_since(m, label);
        }
        let same = marks
            .project
            .as_ref()
            .zip(self.project.as_ref())
            .is_some_and(|((path, _), p)| &p.path == path);
        if same && let Some((_, m)) = &marks.project {
            self.mark_agent_changes(Some(*m));
        }
    }

    /// Takes back what an agent's call did since `marks`, leaving nothing to redo.
    fn roll_back_agent(&mut self, marks: &Marks) {
        for (s, m) in self.marked_sessions(marks) {
            let _ = s.roll_back_since(m);
        }
    }

    /// Marks the objects of the step agents just committed, drawn highlighted for a while
    /// (MCP-002).
    fn mark_agent_changes(&mut self, mark: Option<u64>) {
        let Some(s) = self.session() else { return };
        if mark.is_some_and(|m| s.history.mark() > m) {
            self.agent_marks = Some((s.history.last_changed(), std::time::Instant::now()));
        }
    }

    /// The user's answer to the oldest held call: run it, or refuse it; the response, also
    /// sent to the waiting connection.
    pub fn answer_mcp(&mut self, allow: bool) -> Option<Response> {
        let m = self.mcp.as_mut()?;
        if m.pending.is_empty() {
            return None;
        }
        let Pending { held, stream } = m.pending.remove(0);
        let id = held.message.get("id").cloned().unwrap_or(J::Null);
        let params = held.message.get("params").cloned().unwrap_or(J::Null);
        let answer = if allow {
            match self.call_tool(&held.caller, &id, &held.message, &params, true) {
                Reply::Answer(a) => a,
                _ => error(&id, -32603, "The call did not answer"),
            }
        } else {
            let name = params.get("name").and_then(J::as_str).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            let text = format!("{}: refused by the user", held.question);
            self.audit(
                &held.caller,
                name,
                &args,
                "refused",
                &text,
                std::time::Instant::now(),
            );
            result(
                &id,
                json!({
                    "content": [{"type": "text", "text": text}],
                    "structuredContent": {"error": "refused", "message": text},
                    "isError": true
                }),
            )
        };
        let r = json_response(200, &answer);
        if let Some(mut s) = stream {
            let _ = write_response(&mut s, &r);
        }
        Some(r)
    }

    /// Stops every agent (MCP-010): the sessions end, every held call is refused.
    pub fn stop_mcp_agents(&mut self) {
        while self.mcp.as_ref().is_some_and(|m| !m.pending.is_empty()) {
            self.answer_mcp(false);
        }
        self.end_batch(Err("cancelled: all agents were stopped".into()));
        if let Some(m) = self.mcp.as_mut() {
            m.sessions.clear();
            m.streams.clear();
        }
        self.mcp_subscribers.clear();
    }

    /// Where the audit log goes: beside the open project, else in the configuration folder.
    pub fn audit_file(&self) -> PathBuf {
        self.project
            .as_ref()
            .and_then(|p| p.db_path().parent().map(std::path::Path::to_path_buf))
            .unwrap_or_else(|| self.config.root.clone())
            .join(AUDIT_FILE)
    }

    fn audit(
        &mut self,
        caller: &Caller,
        tool: &str,
        args: &J,
        outcome: &str,
        message: &str,
        started: std::time::Instant,
    ) {
        let line = json!({
            "at": seized_core::support::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            "client": caller.client,
            "tool": tool,
            "arguments": args,
            "outcome": outcome,
            "message": message,
            "ms": started.elapsed().as_millis() as u64
        });
        let file = self.audit_file();
        let written = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&file)
            .and_then(|mut f| writeln!(f, "{line}"));
        if let Err(e) = written {
            self.report_error(format!("Agent audit log {}: {e}", file.display()));
        }
    }

    /// The audit log's entries, oldest first.
    pub fn audit_entries(&self) -> Vec<J> {
        std::fs::read_to_string(self.audit_file())
            .unwrap_or_default()
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect()
    }

    /// Writes the audit log as CSV to `path` (MCP-010).
    pub fn export_audit(&self, path: &std::path::Path) -> Result<usize, String> {
        let entries = self.audit_entries();
        let field = |v: &J| {
            let t = match v {
                J::String(s) => s.clone(),
                other => other.to_string(),
            };
            format!("\"{}\"", t.replace('"', "\"\""))
        };
        let mut out = String::from("at,client,tool,arguments,outcome,message,ms\n");
        for e in &entries {
            let row: Vec<String> = [
                "at",
                "client",
                "tool",
                "arguments",
                "outcome",
                "message",
                "ms",
            ]
            .iter()
            .map(|k| field(&e[*k]))
            .collect();
            out.push_str(&row.join(","));
            out.push('\n');
        }
        std::fs::write(path, out).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(entries.len())
    }

    /// The open project and its pages in order (MCP-001's acceptance; T13.5 adds the rest).
    pub fn project_tree(&self) -> J {
        let Some(p) = &self.project else {
            return json!({"project": null, "pages": []});
        };
        let pages: Vec<J> = self
            .page_index()
            .map(|i| i.order().to_vec())
            .unwrap_or_default()
            .into_iter()
            .map(|id| {
                json!({
                    "id": id.0.to_string(),
                    "name": self.page_title(id).unwrap_or_default()
                })
            })
            .collect();
        json!({
            "project": seized_store::project_file::project_name(p),
            "pages": pages
        })
    }

    /// The status bar's text (MCP-001): the address and the connected sessions.
    pub fn mcp_status(&self) -> Option<String> {
        let m = self.mcp.as_ref()?;
        let clients: Vec<&str> = m.sessions.values().map(|s| s.client.as_str()).collect();
        Some(if clients.is_empty() {
            format!("MCP {}", m.address)
        } else {
            format!("MCP {} · {}", m.address, clients.join(", "))
        })
    }
}

const TREE_URI: &str = "seized://project/tree";
const TOOLS_URI: &str = "seized://tools";

/// A tool's successful result: its value as structured content and text, and an image it
/// rendered as image content (ADR-0198).
fn success(mut v: J) -> J {
    let image = v
        .as_object_mut()
        .and_then(|o| o.remove(crate::mcp_view::IMAGE));
    let mut content = vec![json!({"type": "text", "text": v.to_string()})];
    if let Some(data) = image {
        content.insert(
            0,
            json!({"type": "image", "data": data, "mimeType": "image/png"}),
        );
    }
    json!({"content": content, "structuredContent": v, "isError": false})
}

/// The progress token a request's `_meta` carries (ADR-0207).
fn progress_token(params: &J) -> Option<J> {
    params
        .pointer("/_meta/progressToken")
        .filter(|t| t.is_string() || t.is_number())
        .cloned()
}

/// One check run's answer from the answers of its classes (ADR-0207).
fn merged_checks(parts: &[J]) -> J {
    let sum = |k: &str| parts.iter().filter_map(|p| p[k].as_u64()).sum::<u64>();
    let all = |k: &str| -> Vec<J> {
        parts
            .iter()
            .filter_map(|p| p[k].as_array())
            .flatten()
            .cloned()
            .collect()
    };
    json!({
        "scheme": parts.first().map_or(J::Null, |p| p["scheme"].clone()),
        "pages": parts.first().map_or(J::Null, |p| p["pages"].clone()),
        "errors": sum("errors"),
        "warnings": sum("warnings"),
        "notes": sum("notes"),
        "messages": all("messages"),
        "failed_checks": all("failed_checks"),
    })
}

fn json_response(status: u16, body: &J) -> Response {
    Response {
        status,
        content_type: "application/json".into(),
        headers: Vec::new(),
        body: body.to_string().into_bytes(),
    }
}

/// Answers the stdio transport in-process (a headless instance): one message per line of
/// `input`, one answer per line on `output`, until the input ends.
pub fn serve_stdio(
    state: &mut AppState,
    input: impl BufRead,
    mut output: impl Write,
) -> std::io::Result<()> {
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        // ADR-0197: a headless instance has nobody to ask.
        let caller = Caller {
            client: "stdio".into(),
            session: STDIO_SESSION.into(),
            profile: state.stdio_profile(),
            can_ask: false,
        };
        let answer = match serde_json::from_str::<J>(&line) {
            Ok(msg) => match state.mcp_message(&caller, &msg) {
                Reply::Answer(a) => Some(a),
                // Without frames a batch runs to its end at once.
                Reply::Running => {
                    // ADR-0207: the steps' progress goes out as they run, the answer after.
                    while state.step_mcp() {
                        for n in state.take_notifications(STDIO_SESSION) {
                            writeln!(output, "{n}")?;
                        }
                        output.flush()?;
                    }
                    state
                        .mcp_finished
                        .as_ref()
                        .and_then(|r| r.answered.as_ref())
                        .and_then(|r| serde_json::from_slice(&r.body).ok())
                }
                _ => None,
            },
            Err(e) => Some(error(&J::Null, -32700, &e.to_string())),
        };
        if let Some(a) = answer {
            writeln!(output, "{a}")?;
        }
        // MCP-009: what the subscriptions are owed, after the answer.
        state.publish_mcp_changes();
        for n in state.take_notifications(STDIO_SESSION) {
            writeln!(output, "{n}")?;
        }
        output.flush()?;
    }
    Ok(())
}

/// What `--mcp` asks for (MCP-013): whether to run headless even when an instance of this
/// user runs (`--headless`, for pipelines), and the project to open.
pub fn stdio_args(args: &[String]) -> (bool, Option<&str>) {
    let rest: Vec<&str> = args.iter().skip(1).map(String::as_str).collect();
    let headless = rest.contains(&"--headless");
    let project = rest.into_iter().find(|a| *a != "--headless");
    (headless, project)
}

/// The running instance's server announced in configuration folder `config`: its port and
/// the bridge's token.
pub fn discovered(config: &std::path::Path) -> Option<(u16, String)> {
    let text = std::fs::read_to_string(config.join(DISCOVERY_FILE)).ok()?;
    let v: J = serde_json::from_str(&text).ok()?;
    let port = u16::try_from(v.get("port")?.as_u64()?).ok()?;
    Some((port, v.get("token")?.as_str()?.to_string()))
}

/// Posts message `body` to the server on 127.0.0.1:`port`; the status, the session header and
/// the answer.
fn post(
    port: u16,
    token: &str,
    session: Option<&str>,
    body: &str,
) -> std::io::Result<(u16, Option<String>, String)> {
    use std::io::Read;
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port))?;
    let mut head = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\nContent-Length: {}\r\n",
        body.len()
    );
    if let Some(id) = session {
        head.push_str(&format!("Mcp-Session-Id: {id}\r\n"));
    }
    head.push_str("Connection: close\r\n\r\n");
    s.write_all(head.as_bytes())?;
    s.write_all(body.as_bytes())?;
    let mut raw = String::new();
    s.read_to_string(&mut raw)?;
    let (head, answer) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
    let status = head
        .split_whitespace()
        .nth(1)
        .and_then(|c| c.parse().ok())
        .unwrap_or(0);
    let session = head.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.trim()
            .eq_ignore_ascii_case("mcp-session-id")
            .then(|| v.trim().to_string())
    });
    Ok((status, session, answer.to_string()))
}

pub(crate) fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError, Param};
    r.register(
        ActionDef::new(
            "mcp.stop_all",
            "Stop all agents",
            "End every agent session and refuse every call waiting for an answer (MCP-010)",
        )
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, _| {
            s.stop_mcp_agents();
            Ok(())
        },
    );
    const EXPORT: &[Param] = &[Param::required("File", "The CSV file to write")];
    r.register(
        ActionDef::new(
            "mcp.export_audit",
            "Export agent audit log",
            "Write the log of every agent call to a CSV file (MCP-010)",
        )
        .params(EXPORT)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| {
            let f = c.get("File").unwrap_or_default().trim().to_string();
            s.export_audit(std::path::Path::new(&f))
                .map(drop)
                .map_err(ActionError::Failed)
        },
    );
}

/// The stdio bridge (ADR-0194): each line of `input` posted to the running instance on
/// `port`, each answer written as a line.
pub fn bridge(
    port: u16,
    token: &str,
    input: impl BufRead,
    mut output: impl Write,
) -> std::io::Result<()> {
    let mut session: Option<String> = None;
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let (status, id, answer) = post(port, token, session.as_deref(), &line)?;
        if id.is_some() {
            session = id;
        }
        // A notification is accepted without an answer; everything else, errors included,
        // goes back to the client.
        if status != 202 && !(status == 200 && answer.is_empty()) {
            writeln!(output, "{answer}")?;
            output.flush()?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
