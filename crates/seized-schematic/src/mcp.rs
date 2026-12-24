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

    /// The input schema of tool `name`, if there is such a tool (ADR-0202).
    fn tool_schema(&self, name: &str) -> Option<J> {
        if let Some(t) = TOOLS.iter().find(|t| t.name == name) {
            return Some(t.input_schema());
        }
        self.actions
            .get(name)
            .filter(|d| offered_to_agents(d))
            .map(|d| action_tool(d)["inputSchema"].clone())
    }

    /// The profile tool `name` needs, if there is such a tool (ADR-0195, ADR-0197).
    fn tool_effect(&self, name: &str) -> Option<Effect> {
        if let Some(t) = TOOLS.iter().find(|t| t.name == name) {
            return Some(t.effect);
        }
        self.actions
            .get(name)
            .filter(|d| offered_to_agents(d))
            .map(seized_core::action::ActionDef::effect_of)
    }

    /// Runs tool `name` with `args`: a curated one, or an action through the scripts' channel
    /// with the arguments as its calling context (ADR-0195).
    fn run_tool_named(&mut self, caller: &Caller, name: &str, args: &J) -> Result<J, String> {
        if let Some(t) = TOOLS.iter().find(|t| t.name == name) {
            return (t.run)(self, caller, args);
        }
        let mut ctx = seized_core::action::ActionContext::new();
        if let Some(o) = args.as_object() {
            for (k, v) in o {
                let text = match v {
                    J::String(t) => t.clone(),
                    J::Null => continue,
                    other => other.to_string(),
                };
                ctx.set(k, text);
            }
        }
        self.run_action(Some(seized_core::action::Channel::Script), name, &mut ctx)
            .map_err(|e| e.to_string())?;
        let context: serde_json::Map<String, J> = ctx
            .params()
            .map(|(k, v)| (k.to_string(), J::String(v.to_string())))
            .collect();
        Ok(json!({
            "result": ctx.get(seized_core::action::RESULT),
            "context": context
        }))
    }

    /// Every tool, the curated ones first, then the actions, by name (ADR-0195). Computed per
    /// request, so actions a script or plug-in adds are there at the next listing.
    pub fn tool_list(&self) -> Vec<J> {
        let mut actions: Vec<J> = self
            .actions
            .defs()
            .filter(|d| offered_to_agents(d))
            .map(action_tool)
            .collect();
        actions.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
        TOOLS.iter().map(Tool::describe).chain(actions).collect()
    }

    /// The tool catalogue (MCP-003): every tool with its schema, the profile it needs and the
    /// requirements its description names.
    pub fn tool_catalogue(&self) -> Vec<J> {
        self.tool_list()
            .into_iter()
            .map(|mut t| {
                let name = t["name"].as_str().unwrap_or("").to_string();
                t["profile"] = json!(self.tool_effect(&name).map(Effect::key));
                t["requirements"] = json!(requirements(t["description"].as_str().unwrap_or("")));
                t
            })
            .collect()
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

/// Takes the `dry_run` flag out of `args` (ADR-0202).
fn take_dry_run(args: &mut J) -> bool {
    args.as_object_mut()
        .and_then(|o| o.remove(crate::mcp_edit::DRY_RUN))
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

/// Actions agents never get, whatever the registry says (ADR-0195, ADR-0197): they would
/// reach the settings (the server's, the tokens, the profiles) or the rights.
fn withheld(id: &str) -> bool {
    id.starts_with("mcp.")
        || id.starts_with("settings.")
        || matches!(
            id,
            "SetSetting"
                | "SetProjectSetting"
                | "ImportSettings"
                | "ExportSettings"
                | "tools.automation_settings"
        )
}

/// Whether action `def` is a tool (ADR-0195): scripts may call it, it is not for the window
/// only, it is not withheld, and no curated tool has its name.
pub fn offered_to_agents(def: &seized_core::action::ActionDef) -> bool {
    def.channels.script
        && !def.ui_only
        && !withheld(def.id)
        && !TOOLS.iter().any(|t| t.name == def.id)
}

/// The tool of action `def` (ADR-0195): its parameters as text properties with their
/// descriptions, allowed values and defaults; the calling context as its result.
pub fn action_tool(def: &seized_core::action::ActionDef) -> J {
    let mut properties = serde_json::Map::new();
    let mut required = Vec::new();
    for p in def.params {
        let mut prop = json!({"type": "string", "description": p.description});
        if !p.allowed.is_empty() {
            prop["enum"] = json!(p.allowed);
        }
        if p.optional && !p.default.is_empty() {
            prop["default"] = json!(p.default);
        }
        if !p.optional {
            required.push(p.name);
        }
        properties.insert(p.name.to_string(), prop);
    }
    let effect = def.effect_of();
    if effect == Effect::Edit {
        properties.insert(crate::mcp_edit::DRY_RUN.into(), dry_run_schema());
    }
    json!({
        "name": def.id,
        "title": def.label,
        "description": def.description,
        "inputSchema": {
            "type": "object",
            "properties": properties,
            "required": required,
            // A script's action declares no parameters and reads whatever its context
            // holds; one that declares them takes nothing else (ADR-0202).
            "additionalProperties": def.params.is_empty()
        },
        "outputSchema": {
            "type": "object",
            "properties": {
                "result": {"type": "string", "description": "The action's textual answer, if any"},
                "context": {"type": "object", "description": "The calling context after the call: its parameters and the results the action set"}
            }
        },
        "annotations": {"readOnlyHint": effect == Effect::Read, "openWorldHint": effect == Effect::External}
    })
}

/// The requirement ids a description names (`(ECU-080)`, `API-026`).
fn requirements(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for w in text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-')) {
        if let Some((a, b)) = w.split_once('-')
            && (2..=5).contains(&a.len())
            && a.chars().all(|c| c.is_ascii_uppercase())
            && b.len() == 3
            && b.chars().all(|c| c.is_ascii_digit())
            && !out.iter().any(|x| x == w)
        {
            out.push(w.to_string());
        }
    }
    out
}

/// A curated tool: its name, what it needs, its schemas and what it does.
struct Tool {
    name: &'static str,
    title: &'static str,
    description: &'static str,
    /// The profile it needs (ADR-0197).
    effect: Effect,
    /// Whether it takes `dry_run` (ADR-0202): it edits the project through steps a dry run
    /// can roll back.
    dry_run: bool,
    input: fn() -> J,
    output: fn() -> J,
    run: fn(&mut AppState, &Caller, &J) -> Result<J, String>,
}

impl Tool {
    /// Its input schema: closed, and with `dry_run` where it edits (ADR-0202).
    fn input_schema(&self) -> J {
        let mut input = (self.input)();
        input["additionalProperties"] = J::Bool(false);
        if self.dry_run {
            input["properties"][crate::mcp_edit::DRY_RUN] = dry_run_schema();
        }
        input
    }

    fn describe(&self) -> J {
        json!({
            "name": self.name,
            "title": self.title,
            "description": self.description,
            "inputSchema": self.input_schema(),
            "outputSchema": (self.output)(),
            "annotations": {
                "readOnlyHint": self.effect == Effect::Read,
                "destructiveHint": matches!(self.name, "objects.delete" | "pages.delete")
            }
        })
    }
}

/// The `dry_run` argument (ADR-0202).
fn dry_run_schema() -> J {
    json!({"type": "boolean", "description": "Answer the object-level diff and change nothing"})
}

fn no_output() -> J {
    json!({"type": "object"})
}

fn no_input() -> J {
    json!({"type": "object", "properties": {}})
}

fn tree_output() -> J {
    json!({
        "type": "object",
        "properties": {
            "project": {"type": ["string", "null"]},
            "pages": {"type": "array", "items": {
                "type": "object",
                "properties": {"id": {"type": "string"}, "name": {"type": "string"}},
                "required": ["id", "name"]
            }}
        },
        "required": ["project", "pages"]
    })
}

fn done_output() -> J {
    json!({"type": "object", "properties": {"changed": {"type": "integer"}}, "required": ["changed"]})
}

fn object_id(v: &J) -> Result<seized_core::object::ObjectId, String> {
    v.as_str()
        .and_then(seized_core::object::ObjectId::parse)
        .ok_or_else(|| format!("{v} is no object id"))
}

/// The tools offered (T13.1 to T13.3); T13.4 adds those generated from the action registry.
const TOOLS: [Tool; 27] = [
    Tool {
        name: "project.tree",
        title: "Project tree",
        description: "The open project's name and its pages in order, each with its id",
        effect: Effect::Read,
        dry_run: false,
        input: no_input,
        output: tree_output,
        run: |s, _, _| Ok(s.project_tree()),
    },
    Tool {
        name: "objects.query",
        title: "Query objects",
        description: "Finds objects by class, page, property values (display text) and text, with the fields chosen and a page of results at a time (MCP-004)",
        effect: Effect::Read,
        dry_run: false,
        input: crate::mcp_read::query_input,
        output: crate::mcp_read::query_output,
        run: |s, _, a| s.query_objects(a),
    },
    Tool {
        name: "object.set_property",
        title: "Set a property",
        description: "Sets property `key` (value `index`, 0 by default) of object `id` to `value`, parsed as the property grid parses it",
        effect: Effect::Edit,
        dry_run: true,
        input: || {
            json!({
                "type": "object",
                "properties": {
                    "id": {"type": "string"},
                    "key": {"type": "string"},
                    "value": {"type": "string"},
                    "index": {"type": "integer", "minimum": 0}
                },
                "required": ["id", "key", "value"]
            })
        },
        output: done_output,
        run: |s, _, a| {
            let id = object_id(&a["id"])?;
            let key = a["key"].as_str().ok_or("Name the property's key")?;
            let value = a["value"].as_str().ok_or("Give the value as text")?;
            let index =
                u16::try_from(a["index"].as_u64().unwrap_or(0)).map_err(|e| e.to_string())?;
            let def = s.property_def(&[id], key)?;
            s.set_property_text(&[id], &def, index, value)?;
            Ok(json!({"changed": 1}))
        },
    },
    Tool {
        name: "objects.delete",
        title: "Delete objects",
        description: "Deletes the elements `ids`, all on one page, as Delete does in the editor; many at once ask the user first",
        effect: Effect::Edit,
        dry_run: true,
        input: || {
            json!({
                "type": "object",
                "properties": {"ids": {"type": "array", "items": {"type": "string"}, "minItems": 1}},
                "required": ["ids"]
            })
        },
        output: done_output,
        run: |s, _, a| {
            let ids: Vec<_> = a["ids"]
                .as_array()
                .ok_or("Give the ids as a list")?
                .iter()
                .map(object_id)
                .collect::<Result<_, _>>()?;
            let doc = &s.session().ok_or("No project is open")?.doc;
            let page = ids
                .first()
                .and_then(|id| doc.get(*id))
                .and_then(|o| o.parent)
                .ok_or("The first object is gone")?;
            if ids
                .iter()
                .any(|id| doc.get(*id).and_then(|o| o.parent) != Some(page))
            {
                return Err("The objects are not all on one page".into());
            }
            s.element_selection.page = Some(page);
            s.element_selection.ids = ids.iter().copied().collect();
            s.delete_elements()?;
            Ok(json!({"changed": ids.len()}))
        },
    },
    Tool {
        name: "page.add_text",
        title: "Add a text",
        description: "Places text `text` on page `page` at `x`, `y` (mm); returns the new text's id",
        effect: Effect::Edit,
        dry_run: true,
        input: || {
            json!({
                "type": "object",
                "properties": {
                    "page": {"type": "string"},
                    "text": {"type": "string"},
                    "x": {"type": "number"},
                    "y": {"type": "number"}
                },
                "required": ["page", "text", "x", "y"]
            })
        },
        output: || json!({"type": "object", "properties": {"id": {"type": "string"}}, "required": ["id"]}),
        run: |s, _, a| {
            let page = object_id(&a["page"])?;
            let text = a["text"].as_str().ok_or("Give the text")?;
            let (x, y) = (
                a["x"].as_f64().ok_or("Give x in mm")?,
                a["y"].as_f64().ok_or("Give y in mm")?,
            );
            let lang = s.lang.clone();
            let p = s.project.as_mut().ok_or("No project is open")?;
            if !p
                .session
                .doc
                .get(page)
                .is_some_and(|o| o.class == seized_core::props::class::PAGE)
            {
                return Err(format!("{} is no page", page.0));
            }
            let (id, c) = seized_core::text::new_text(
                page,
                seized_geom::pt(x, y),
                [(
                    seized_core::text::CONTENT_KEY,
                    seized_core::value::Value::MlText(seized_core::value::MlText::single(
                        lang, text,
                    )),
                )],
            );
            p.session
                .commit("Add text", vec![c])
                .map_err(|e| e.to_string())?;
            Ok(json!({"id": id.0.to_string()}))
        },
    },
    Tool {
        name: "page.create",
        title: "Create a page",
        description: "Creates page `name` of `type` in the structure `function` and `location` and opens it; returns its id (MCP-005)",
        effect: Effect::Edit,
        dry_run: true,
        input: crate::mcp_edit::page_create_input,
        output: || json!({"type": "object", "properties": {"id": {"type": "string"}}, "required": ["id"]}),
        run: |s, _, a| crate::mcp_edit::page_create(s, a),
    },
    Tool {
        name: "page.set_name",
        title: "Rename a page",
        description: "Renames page `page` to `name`; its description stays (MCP-005)",
        effect: Effect::Edit,
        dry_run: true,
        input: crate::mcp_edit::page_rename_input,
        output: done_output,
        run: |s, _, a| crate::mcp_edit::page_rename(s, a),
    },
    Tool {
        name: "pages.delete",
        title: "Delete pages",
        description: "Deletes the pages `pages` with everything on them; pages holding many objects ask the user first (MCP-005)",
        effect: Effect::Edit,
        dry_run: true,
        input: crate::mcp_edit::page_delete_input,
        output: done_output,
        run: |s, _, a| crate::mcp_edit::page_delete(s, a),
    },
    Tool {
        name: "symbol.place",
        title: "Place a symbol",
        description: "Places symbol `number` (variant, A by default) of project library `library` on page `page` at `x`, `y` (mm), as a device with `device_identifier` when given; returns its id and device tag (MCP-005)",
        effect: Effect::Edit,
        dry_run: true,
        input: crate::mcp_edit::symbol_place_input,
        output: || json!({"type": "object", "properties": {"id": {"type": "string"}, "device_tag": {"type": ["string", "null"]}}, "required": ["id"]}),
        run: |s, _, a| crate::mcp_edit::symbol_place(s, a),
    },
    Tool {
        name: "page.render",
        title: "Render a page",
        description: "Page `page`, or a `region` of it in mm, as a PNG image `width` pixels wide; with `identifiers` its devices are boxed and numbered, and the answer maps each number to the device's id, tag and box in pixels and mm (MCP-006)",
        effect: Effect::Read,
        dry_run: false,
        input: crate::mcp_view::render_input,
        output: no_output,
        run: |s, _, a| crate::mcp_view::render_page(s, a),
    },
    Tool {
        name: "objects.move",
        title: "Move objects",
        description: "Moves the elements `ids`, all on one page, by `dx`, `dy` mm as Move does in the editor (MCP-005, MCP-006)",
        effect: Effect::Edit,
        dry_run: true,
        input: crate::mcp_view::move_input,
        output: done_output,
        run: |s, _, a| crate::mcp_view::move_objects(s, a),
    },
    Tool {
        name: "view.show",
        title: "Show the user",
        description: "Opens page `page` in the user's editor and highlights the objects `ids` there for a few seconds: pointing at what the agent means (MCP-006)",
        effect: Effect::Read,
        dry_run: false,
        input: crate::mcp_view::show_input,
        output: no_output,
        run: |s, _, a| crate::mcp_view::show(s, a),
    },
    Tool {
        name: "checks.run",
        title: "Check the project",
        description: "Runs the project checks of the project's check scheme over the whole project, `pages`, or the pages changed since `checkpoint`, optionally only message `numbers`; answers each message with its category, text, fix, object, related objects, page and position. Nothing is stored (MCP-007)",
        effect: Effect::Read,
        dry_run: false,
        input: crate::mcp_check::checks_input,
        output: no_output,
        run: |s, c, a| s.agent_checks(&c.client, a),
    },
    Tool {
        name: "explain",
        title: "Explain",
        description: "Explains a device (`id`): its device tag block by block, its cross-reference and what it refers to, its connections; or a configurator value (`component`, `parameter`): its formula and the parameters it read with their values (MCP-007)",
        effect: Effect::Read,
        dry_run: false,
        input: crate::mcp_check::explain_input,
        output: no_output,
        run: |s, _, a| crate::mcp_check::explain(s, a),
    },
    Tool {
        name: "config.instantiate",
        title: "Instantiate a component",
        description: "Instantiates configurator class `class` into a project (by name) or a component; answers the new component with its parameters and the structure it brought (MCP-008)",
        effect: Effect::Edit,
        dry_run: false,
        input: crate::mcp_config::instantiate_input,
        output: no_output,
        run: |s, _, a| crate::mcp_config::instantiate(s, a),
    },
    Tool {
        name: "config.set_value",
        title: "Set a parameter",
        description: "Sets parameter `parameter` of configurator component `component` to `value`, a literal of its type or a formula starting with =; answers the component (MCP-008)",
        effect: Effect::Edit,
        dry_run: false,
        input: crate::mcp_config::set_value_input,
        output: no_output,
        run: |s, _, a| crate::mcp_config::set_value(s, a),
    },
    Tool {
        name: "config.enable",
        title: "Switch a component on or off",
        description: "Switches configurator component `component` on or off, or sets its `disabler` formula (MCP-008)",
        effect: Effect::Edit,
        dry_run: false,
        input: crate::mcp_config::enable_input,
        output: no_output,
        run: |s, _, a| crate::mcp_config::enable(s, a),
    },
    Tool {
        name: "config.evaluate",
        title: "Evaluate a formula",
        description: "Evaluates `formula` on configurator component `component`; answers its value and the evaluation as the formula inspector records it (MCP-008)",
        effect: Effect::Read,
        dry_run: false,
        input: crate::mcp_config::evaluate_input,
        output: no_output,
        run: |s, _, a| crate::mcp_config::evaluate(s, a),
    },
    Tool {
        name: "config.generate_schematic",
        title: "Generate the schematic",
        description: "Generates the schematic of configurator project `project` as project `name` in `folder` and opens it; answers its file, the generation's messages and its pages. The user is asked first: it switches the open project (MCP-008)",
        effect: Effect::External,
        dry_run: false,
        input: crate::mcp_config::generate_input,
        output: no_output,
        run: |s, _, a| crate::mcp_config::generate(s, a),
    },
    Tool {
        name: "changes.since",
        title: "Changes since",
        description: "The objects changed by anyone since feed `position` (0: everything kept) or since `checkpoint`, with the position to ask from next (MCP-009)",
        effect: Effect::Read,
        dry_run: false,
        input: crate::mcp_live::changes_input,
        output: no_output,
        run: |s, c, a| s.changes_since(&c.client, a),
    },
    Tool {
        name: "checkpoint.set",
        title: "Set a checkpoint",
        description: "Names the point the project's history stands at now as checkpoint `name`, for diffs, reverts and the user's review (MCP-011)",
        effect: Effect::Read,
        dry_run: false,
        input: || json!({"type": "object", "properties": {"name": {"type": "string"}}, "required": ["name"]}),
        output: no_output,
        run: |s, c, a| s.set_checkpoint(&c.client, a["name"].as_str().unwrap_or("")),
    },
    Tool {
        name: "checkpoint.list",
        title: "Checkpoints",
        description: "The open project's checkpoints with who set them and how many steps follow each (MCP-011)",
        effect: Effect::Read,
        dry_run: false,
        input: no_input,
        output: no_output,
        run: |s, c, _| Ok(s.checkpoint_list(&c.client)),
    },
    Tool {
        name: "checkpoint.diff",
        title: "Changes since a checkpoint",
        description: "The steps since checkpoint `name` and the object-level diff from it to now (MCP-011)",
        effect: Effect::Read,
        dry_run: false,
        input: || json!({"type": "object", "properties": {"name": {"type": "string"}}, "required": ["name"]}),
        output: no_output,
        run: |s, c, a| s.checkpoint_diff(&c.client, a["name"].as_str().unwrap_or("")),
    },
    Tool {
        name: "checkpoint.revert",
        title: "Revert to a checkpoint",
        description: "Takes the project back to checkpoint `name` as one new step; when that takes back the user's own steps, the user is asked first (MCP-011)",
        effect: Effect::Edit,
        dry_run: true,
        input: || json!({"type": "object", "properties": {"name": {"type": "string"}}, "required": ["name"]}),
        output: no_output,
        run: |s, c, a| s.revert_to_checkpoint(&c.client, a["name"].as_str().unwrap_or("")),
    },
    Tool {
        name: "history.undo",
        title: "Undo",
        description: "Undoes the last step if it is this agent's own; another's or the user's is refused (MCP-011)",
        effect: Effect::Edit,
        dry_run: false,
        input: no_input,
        output: no_output,
        run: |s, c, _| s.undo_own_step(&c.client),
    },
    Tool {
        name: "history.redo",
        title: "Redo",
        description: "Redoes the last undone step if it is this agent's own (MCP-011)",
        effect: Effect::Edit,
        dry_run: false,
        input: no_input,
        output: no_output,
        run: |s, c, _| s.redo_own_step(&c.client),
    },
    Tool {
        name: "batch",
        title: "Batch",
        description: "Runs `calls` (each a tool name and its arguments) in order as one undo step; every call's arguments are checked before the first runs, the window shows the progress and can cancel it, and a failing call takes all of it back and is named by its position (`operation`, from 1). With `dry_run` it answers the diff of all of them and changes nothing",
        effect: Effect::Read,
        dry_run: true,
        input: || {
            json!({
                "type": "object",
                "properties": {"calls": {"type": "array", "minItems": 1, "items": {
                    "type": "object",
                    "properties": {"name": {"type": "string"}, "arguments": {"type": "object"}},
                    "required": ["name"]
                }}},
                "required": ["calls"]
            })
        },
        output: || json!({"type": "object", "properties": {"results": {"type": "array"}, "calls": {"type": "integer"}}}),
        run: |_, _, _| Err("A batch is run by the server".into()),
    },
];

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
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::value::Value;

    fn request(token: Option<&str>, session: Option<&str>, body: J) -> Request {
        let mut headers = Vec::new();
        if let Some(t) = token {
            headers.push(("authorization".into(), format!("Bearer {t}")));
        }
        if let Some(s) = session {
            headers.push(("mcp-session-id".into(), s.into()));
        }
        Request {
            method: "POST".into(),
            path: "/mcp".into(),
            headers,
            body: body.to_string().into_bytes(),
            ..Request::default()
        }
    }

    /// A project `Plant` with one page, open in `s`.
    fn plant(s: &mut AppState, dir: &std::path::Path) {
        s.create_project(dir, "Plant").unwrap();
        let st = s.structure_of(None);
        let n = s.suggest_page_name(&st);
        s.create_page_in(&n, seized_core::PageType::SchematicMultiLine, "", &st)
            .unwrap();
    }

    fn body(r: &Response) -> J {
        serde_json::from_slice(&r.body).unwrap()
    }

    #[test]
    fn a_client_with_a_token_initialises_lists_tools_and_reads_the_project_tree() {
        // MCP-001 AC: over HTTP with a token; a request without one is refused.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        plant(&mut s, tmp.path());
        s.settings.set(ENABLED_SETTING, Value::Bool(true)).unwrap();
        let token = s.new_mcp_token("assistant").unwrap();
        s.poll_mcp();
        assert!(s.mcp_status().unwrap().starts_with("MCP http://127.0.0.1:"));
        let init = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": PROTOCOL, "capabilities": {},
            "clientInfo": {"name": "reference", "version": "1.0"}}});
        // Refused without a token, or with a wrong one: nothing runs.
        assert_eq!(
            s.handle_mcp_http(&request(None, None, init.clone())).status,
            401
        );
        assert_eq!(
            s.handle_mcp_http(&request(Some("wrong"), None, init.clone()))
                .status,
            401
        );
        assert!(s.mcp.as_ref().unwrap().sessions.is_empty());
        let r = s.handle_mcp_http(&request(Some(&token), None, init));
        assert_eq!(r.status, 200);
        assert_eq!(body(&r)["result"]["protocolVersion"], PROTOCOL);
        let session = r
            .headers
            .iter()
            .find(|(k, _)| k == "Mcp-Session-Id")
            .unwrap()
            .1
            .clone();
        assert!(s.mcp_status().unwrap().ends_with("· assistant"));
        let call = |s: &mut AppState, id: i64, method: &str, params: J| {
            body(&s.handle_mcp_http(&request(
                Some(&token),
                Some(&session),
                json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}),
            )))
        };
        let notified = s.handle_mcp_http(&request(
            Some(&token),
            Some(&session),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        ));
        assert_eq!(notified.status, 202);
        let tools = call(&mut s, 2, "tools/list", json!({}));
        assert_eq!(tools["result"]["tools"][0]["name"], "project.tree");
        let tree = call(
            &mut s,
            3,
            "tools/call",
            json!({"name": "project.tree", "arguments": {}}),
        );
        let content = &tree["result"]["structuredContent"];
        assert_eq!(content["project"], "Plant");
        assert!(
            !content["pages"].as_array().unwrap().is_empty(),
            "{content}"
        );
        let read = call(&mut s, 4, "resources/read", json!({"uri": TREE_URI}));
        let text = read["result"]["contents"][0]["text"].as_str().unwrap();
        assert_eq!(serde_json::from_str::<J>(text).unwrap(), *content);
        // Unknown methods and tools are errors; a request outside a session is refused.
        assert_eq!(
            call(&mut s, 5, "nothing", json!({}))["error"]["code"],
            -32601
        );
        assert_eq!(
            call(&mut s, 6, "tools/call", json!({"name": "nope"}))["error"]["code"],
            -32602
        );
        let lost = s.handle_mcp_http(&request(
            Some(&token),
            Some("nope"),
            json!({"jsonrpc": "2.0", "id": 7, "method": "ping"}),
        ));
        assert_eq!(lost.status, 400);
        // Switched off, the server goes and its announcement with it.
        let (port, _) = discovered(&s.config.root).expect("announced for the stdio bridge");
        assert!(s.mcp_status().unwrap().contains(&port.to_string()));
        s.settings.set(ENABLED_SETTING, Value::Bool(false)).unwrap();
        s.poll_mcp();
        assert!(s.mcp.is_none() && discovered(&s.config.root).is_none());
    }

    #[test]
    fn the_stdio_transport_answers_line_by_line() {
        // MCP-001 AC over stdio, the headless instance answering in-process.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        plant(&mut s, tmp.path());
        let input = [
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": PROTOCOL, "capabilities": {}, "clientInfo": {"name": "ref", "version": "1"}}}),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
            json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "project.tree", "arguments": {}}}),
        ]
        .iter()
        .map(J::to_string)
        .collect::<Vec<_>>()
        .join("\n");
        let mut out = Vec::new();
        serve_stdio(&mut s, input.as_bytes(), &mut out).unwrap();
        let lines: Vec<J> = String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(lines.len(), 3, "the notification has no answer");
        assert_eq!(lines[1]["result"]["tools"][0]["name"], "project.tree");
        assert_eq!(lines[2]["result"]["structuredContent"]["project"], "Plant");
        assert_eq!(
            lines[2]["result"]["structuredContent"]["pages"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        // Without frames, a batch runs to its end at once.
        let page = s.page_index().unwrap().order()[0];
        let batch = tool(
            "batch",
            json!({"calls": [add_text(&page, 1), add_text(&page, 2)]}),
        );
        let mut out = Vec::new();
        serve_stdio(&mut s, batch.to_string().as_bytes(), &mut out).unwrap();
        let answer: J = serde_json::from_slice(&out).unwrap();
        assert_eq!(answer["result"]["structuredContent"]["calls"], 2);
        assert_eq!(texts_on(&s, page), 2);
        // A line that is no JSON is a parse error.
        let mut out = Vec::new();
        serve_stdio(&mut s, "{nope".as_bytes(), &mut out).unwrap();
        assert!(String::from_utf8(out).unwrap().contains("-32700"));
    }

    /// The real listener and the stdio bridge over loopback sockets, which the self-hosted CI
    /// runner refuses: the nightly run has it on hosted runners (ADR-0312), and by hand it is
    /// `cargo test -p seized-schematic -- --ignored loopback`.
    #[test]
    #[ignore = "needs loopback sockets"]
    fn loopback_http_and_the_stdio_bridge() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        plant(&mut s, tmp.path());
        s.settings.set(ENABLED_SETTING, Value::Bool(true)).unwrap();
        s.poll_mcp();
        let (port, token) = discovered(&s.config.root).unwrap();
        let input = [
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": PROTOCOL, "capabilities": {}, "clientInfo": {"name": "bridge", "version": "1"}}}),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "project.tree", "arguments": {}}}),
        ]
        .iter()
        .map(J::to_string)
        .collect::<Vec<_>>()
        .join("\n");
        let client = std::thread::spawn(move || {
            let mut out = Vec::new();
            bridge(port, &token, input.as_bytes(), &mut out).unwrap();
            String::from_utf8(out).unwrap()
        });
        while !client.is_finished() {
            s.poll_mcp();
            std::thread::sleep(Duration::from_millis(5));
        }
        let out = client.join().unwrap();
        let lines: Vec<J> = out
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(lines.len(), 2, "{out}");
        assert_eq!(lines[1]["result"]["structuredContent"]["project"], "Plant");
        assert!(s.mcp_status().unwrap().ends_with("· stdio"));
        // MCP-009: a session's event stream carries the notification of a change.
        let (port, token) = discovered(&s.config.root).unwrap();
        let page = s.page_index().unwrap().order()[0];
        let (ready_tx, ready) = std::sync::mpsc::channel();
        let client = std::thread::spawn(move || {
            use std::io::{BufRead, BufReader, Write};
            let init = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": PROTOCOL, "capabilities": {}, "clientInfo": {"name": "sse", "version": "1"}}});
            let (_, id, _) = post(port, &token, None, &init.to_string()).unwrap();
            let id = id.unwrap();
            let sub = json!({"jsonrpc": "2.0", "id": 2, "method": "resources/subscribe", "params": {"uri": format!("seized://page/{}", page.0)}});
            post(port, &token, Some(&id), &sub.to_string()).unwrap();
            let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            write!(
                stream,
                "GET /mcp HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {token}\r\nMcp-Session-Id: {id}\r\nAccept: text/event-stream\r\n\r\n"
            )
            .unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(20)))
                .unwrap();
            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            assert!(line.contains("200"), "{line}");
            ready_tx.send(()).unwrap();
            loop {
                line.clear();
                reader.read_line(&mut line).unwrap();
                if let Some(data) = line.strip_prefix("data: ") {
                    return serde_json::from_str::<J>(data.trim()).unwrap();
                }
            }
        });
        let mut changed = false;
        while !client.is_finished() {
            s.poll_mcp();
            if !changed && ready.try_recv().is_ok() {
                // Give the server a frame to register the stream before the change.
                s.poll_mcp();
                let (_, c) = seized_core::text::new_text(page, seized_geom::pt(5.0, 5.0), []);
                s.project
                    .as_mut()
                    .unwrap()
                    .session
                    .commit("user", vec![c])
                    .unwrap();
                changed = true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let event = client.join().unwrap();
        assert_eq!(event["method"], "notifications/resources/updated");
        assert_eq!(event["params"]["uri"], format!("seized://page/{}", page.0));
    }

    /// A server with two clients, `reader` (read) and `writer` (edit), each initialised; the
    /// page and its `n` texts.
    fn two_clients(
        s: &mut AppState,
        dir: &std::path::Path,
        n: usize,
    ) -> (
        seized_core::object::ObjectId,
        Vec<seized_core::object::ObjectId>,
    ) {
        plant(s, dir);
        let page = s.page_index().unwrap().order()[0];
        let mut texts = Vec::new();
        let mut cs = Vec::new();
        for k in 0..n {
            let (id, c) = seized_core::text::new_text(
                page,
                seized_geom::pt(10.0 + k as f64, 10.0),
                [(
                    seized_core::text::CONTENT_KEY,
                    Value::MlText(seized_core::value::MlText::single(
                        s.lang.clone(),
                        format!("T{k}"),
                    )),
                )],
            );
            texts.push(id);
            cs.push(c);
        }
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("texts", cs)
            .unwrap();
        s.settings.set(ENABLED_SETTING, Value::Bool(true)).unwrap();
        s.settings
            .set(
                TOKENS_SETTING,
                Value::Text("reader R read\nwriter W edit\n".into()),
            )
            .unwrap();
        s.poll_mcp();
        (page, texts)
    }

    /// Initialises a session for token `token`; its id.
    fn session(s: &mut AppState, token: &str) -> String {
        let init = json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {
            "protocolVersion": PROTOCOL, "capabilities": {}, "clientInfo": {"name": token, "version": "1"}}});
        let r = s.handle_mcp_http(&request(Some(token), None, init));
        r.headers
            .iter()
            .find(|(k, _)| k == "Mcp-Session-Id")
            .unwrap()
            .1
            .clone()
    }

    fn tool(name: &str, args: J) -> J {
        json!({"jsonrpc": "2.0", "id": 9, "method": "tools/call", "params": {"name": name, "arguments": args}})
    }

    #[test]
    fn profiles_refuse_confirmations_hold_and_the_audit_log_records() {
        // MCP-010 AC: a read-only session's edit is refused with a permission error; an edit
        // session's request to delete 200 objects asks, and refusing leaves the project
        // unchanged; the audit log lists both calls.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (_, texts) = two_clients(&mut s, tmp.path(), 200);
        let count = |s: &AppState| {
            texts
                .iter()
                .filter(|id| s.session().unwrap().doc.get(**id).is_some())
                .count()
        };
        let reader = session(&mut s, "R");
        let writer = session(&mut s, "W");
        let first = texts[0].0.to_string();
        let set = tool(
            "object.set_property",
            json!({"id": first, "key": seized_core::text::CONTENT_KEY, "value": "changed"}),
        );
        let r = body(&s.handle_mcp_http(&request(Some("R"), Some(&reader), set)));
        assert_eq!(r["result"]["isError"], true);
        assert_eq!(r["result"]["structuredContent"]["error"], "permission");
        assert_eq!(r["result"]["structuredContent"]["needs"], "edit");
        let ids: Vec<String> = texts.iter().map(|t| t.0.to_string()).collect();
        let delete = tool("objects.delete", json!({"ids": ids}));
        let held = s.handle_mcp_http(&request(Some("W"), Some(&writer), delete.clone()));
        assert_eq!(held.status, 0, "held for the user");
        let pending = &s.mcp.as_ref().unwrap().pending;
        assert_eq!(pending.len(), 1);
        assert_eq!(
            pending[0].held.question,
            "Agent writer wants to delete 200 objects"
        );
        assert_eq!(count(&s), 200, "nothing yet");
        let refused = body(&s.answer_mcp(false).unwrap());
        assert_eq!(refused["result"]["structuredContent"]["error"], "refused");
        assert_eq!(count(&s), 200, "refusing changes nothing");
        let log = s.audit_entries();
        let outcomes: Vec<(&str, &str, &str)> = log
            .iter()
            .map(|e| {
                (
                    e["client"].as_str().unwrap(),
                    e["tool"].as_str().unwrap(),
                    e["outcome"].as_str().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            outcomes,
            [
                ("reader", "object.set_property", "permission"),
                ("writer", "objects.delete", "refused")
            ]
        );
        assert!(s.audit_file().starts_with(tmp.path()), "beside the project");
        // Allowed, the same request deletes all 200 in one go; a small one does not ask.
        s.handle_mcp_http(&request(Some("W"), Some(&writer), delete));
        let done = body(&s.answer_mcp(true).unwrap());
        assert_eq!(done["result"]["structuredContent"]["changed"], 200);
        assert_eq!(count(&s), 0);
        // The writer may set a property; the log exports as CSV.
        let csv = tmp.path().join("audit.csv");
        assert_eq!(s.export_audit(&csv), Ok(3));
        let text = std::fs::read_to_string(&csv).unwrap();
        assert!(text.starts_with("at,client,tool,arguments,outcome,message,ms\n"));
        assert_eq!(text.lines().count(), 4);
    }

    #[test]
    fn stop_all_ends_the_sessions_and_refuses_held_calls() {
        // MCP-010: stopping all agents drops what waits and ends the sessions.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (_, texts) = two_clients(&mut s, tmp.path(), 30);
        let writer = session(&mut s, "W");
        let ids: Vec<String> = texts.iter().map(|t| t.0.to_string()).collect();
        s.handle_mcp_http(&request(
            Some("W"),
            Some(&writer),
            tool("objects.delete", json!({"ids": ids})),
        ));
        assert_eq!(s.mcp.as_ref().unwrap().pending.len(), 1);
        let mut c = seized_core::action::ActionContext::new();
        s.run_action(None, "mcp.stop_all", &mut c).unwrap();
        let m = s.mcp.as_ref().unwrap();
        assert!(m.pending.is_empty() && m.sessions.is_empty());
        assert!(s.session().unwrap().doc.get(texts[0]).is_some());
        let ping = json!({"jsonrpc": "2.0", "id": 1, "method": "ping"});
        assert_eq!(
            s.handle_mcp_http(&request(Some("W"), Some(&writer), ping))
                .status,
            400
        );
        // A headless stdio instance has nobody to ask: such a call is refused at once.
        let caller = Caller {
            client: "stdio".into(),
            session: STDIO_SESSION.into(),
            profile: Effect::Edit,
            can_ask: false,
        };
        let ids: Vec<String> = texts.iter().map(|t| t.0.to_string()).collect();
        let Reply::Answer(a) = s.mcp_message(&caller, &tool("objects.delete", json!({"ids": ids})))
        else {
            panic!("answered at once");
        };
        assert_eq!(a["result"]["structuredContent"]["error"], "refused");
    }

    fn add_text(page: &seized_core::object::ObjectId, k: usize) -> J {
        json!({"name": "page.add_text", "arguments": {
            "page": page.0.to_string(), "text": format!("Device {k}"), "x": 20.0 * k as f64, "y": 30.0}})
    }

    fn texts_on(s: &AppState, page: seized_core::object::ObjectId) -> usize {
        s.session()
            .unwrap()
            .doc
            .children(page)
            .filter(|o| o.class == seized_core::props::class::TEXT)
            .count()
    }

    #[test]
    fn a_batch_lands_live_as_one_undo_step_named_after_the_agent() {
        // MCP-002 AC: three elements placed in one batch appear on the open page without
        // reload (one per frame), one undo removes them, and the history names agent and tool.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (page, _) = two_clients(&mut s, tmp.path(), 0);
        let writer = session(&mut s, "W");
        let batch = tool(
            "batch",
            json!({"calls": [add_text(&page, 1), add_text(&page, 2), add_text(&page, 3)]}),
        );
        let started = s.handle_mcp_http(&request(Some("W"), Some(&writer), batch));
        assert_eq!(started.status, 0, "running");
        // Another call meanwhile is told to wait.
        let busy = body(&s.handle_mcp_http(&request(
            Some("W"),
            Some(&writer),
            tool("project.tree", json!({})),
        )));
        assert_eq!(busy["error"]["code"], -32000);
        for k in 1..=3 {
            assert!(s.step_mcp());
            assert_eq!(texts_on(&s, page), k, "frame {k} shows the element at once");
        }
        assert!(!s.step_mcp(), "ended");
        let answer: J = serde_json::from_slice(
            &s.mcp_finished
                .as_ref()
                .unwrap()
                .answered
                .as_ref()
                .unwrap()
                .body,
        )
        .unwrap();
        assert_eq!(answer["result"]["structuredContent"]["calls"], 3);
        let labels: Vec<String> = s
            .session()
            .unwrap()
            .history
            .undo_labels()
            .map(String::from)
            .collect();
        assert_eq!(labels[0], "Agent writer: batch");
        assert_eq!(
            s.agent_marks.as_ref().unwrap().0.len(),
            3,
            "the three are highlighted"
        );
        s.project.as_mut().unwrap().session.undo().unwrap();
        assert_eq!(texts_on(&s, page), 0, "one undo removes all three");
        // A single call is a step of its own, named after the agent and the tool.
        let one = tool("page.add_text", add_text(&page, 4)["arguments"].clone());
        s.handle_mcp_http(&request(Some("W"), Some(&writer), one));
        let top = s
            .session()
            .unwrap()
            .history
            .undo_labels()
            .next()
            .unwrap()
            .to_string();
        assert_eq!(top, "Agent writer: page.add_text");
        // A failing call leaves nothing behind.
        let before = s.session().unwrap().history.mark();
        let bad = tool(
            "object.set_property",
            json!({"id": page.0.to_string(), "key": "nonsense", "value": "x"}),
        );
        let r = body(&s.handle_mcp_http(&request(Some("W"), Some(&writer), bad)));
        assert_eq!(r["result"]["isError"], true);
        assert_eq!(s.session().unwrap().history.mark(), before);
    }

    #[test]
    fn a_cancelled_or_failing_batch_leaves_nothing_changed() {
        // MCP-002 AC: a cancelled long call leaves nothing changed.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (page, _) = two_clients(&mut s, tmp.path(), 0);
        let writer = session(&mut s, "W");
        let calls: Vec<J> = (1..=5).map(|k| add_text(&page, k)).collect();
        let labels_before: Vec<String> = s
            .session()
            .unwrap()
            .history
            .undo_labels()
            .map(String::from)
            .collect();
        // Cancelled by the agent after two of five.
        s.handle_mcp_http(&request(
            Some("W"),
            Some(&writer),
            tool("batch", json!({"calls": calls.clone()})),
        ));
        s.step_mcp();
        s.step_mcp();
        assert_eq!(texts_on(&s, page), 2);
        let cancel = json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": 9}});
        assert_eq!(
            s.handle_mcp_http(&request(Some("W"), Some(&writer), cancel))
                .status,
            202
        );
        assert!(s.mcp_running.is_none());
        assert_eq!(texts_on(&s, page), 0);
        let answer: J = serde_json::from_slice(
            &s.mcp_finished
                .as_ref()
                .unwrap()
                .answered
                .as_ref()
                .unwrap()
                .body,
        )
        .unwrap();
        assert_eq!(answer["result"]["structuredContent"]["error"], "cancelled");
        assert!(!s.session().unwrap().history.can_redo());
        // Cancelled in the window.
        s.handle_mcp_http(&request(
            Some("W"),
            Some(&writer),
            tool("batch", json!({"calls": calls})),
        ));
        s.step_mcp();
        s.end_batch(Err("cancelled by the user".into()));
        assert_eq!(texts_on(&s, page), 0);
        // A failing call takes the whole batch back.
        let failing = json!({"calls": [add_text(&page, 1), {"name": "page.add_text", "arguments": {"page": "nope", "text": "x", "x": 0, "y": 0}}]});
        s.handle_mcp_http(&request(Some("W"), Some(&writer), tool("batch", failing)));
        while s.step_mcp() {}
        assert_eq!(texts_on(&s, page), 0);
        let labels: Vec<String> = s
            .session()
            .unwrap()
            .history
            .undo_labels()
            .map(String::from)
            .collect();
        assert_eq!(labels, labels_before, "nothing left in the history");
        // A read-only session's batch of edits is refused before anything runs.
        let reader = session(&mut s, "R");
        let r = body(&s.handle_mcp_http(&request(
            Some("R"),
            Some(&reader),
            tool("batch", json!({"calls": [add_text(&page, 1)]})),
        )));
        assert_eq!(r["result"]["structuredContent"]["error"], "permission");
    }

    /// What breaks the tool contract for action `d` (MCP-014).
    fn contract(d: &seized_core::action::ActionDef, tools: &[J]) -> Vec<String> {
        let mut out = Vec::new();
        let Some(t) = tools.iter().find(|t| t["name"] == d.id) else {
            out.push(format!("{}: no tool", d.id));
            return out;
        };
        let props = t["inputSchema"]["properties"].as_object().unwrap();
        if props.contains_key(crate::mcp_edit::DRY_RUN) != (d.effect_of() == Effect::Edit) {
            out.push(format!("{}: dry_run offered against its effect", d.id));
        }
        let names: Vec<&str> = props
            .keys()
            .map(String::as_str)
            .filter(|k| *k != crate::mcp_edit::DRY_RUN)
            .collect();
        let mut params: Vec<&str> = d.params.iter().map(|p| p.name).collect();
        params.sort_unstable();
        let mut sorted = names.clone();
        sorted.sort_unstable();
        if sorted != params {
            out.push(format!(
                "{}: schema {sorted:?} for parameters {params:?}",
                d.id
            ));
        }
        for p in d.params {
            if p.description.trim().is_empty() {
                out.push(format!("{}: parameter {} has no description", d.id, p.name));
            }
            let required = t["inputSchema"]["required"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r == p.name);
            if required == p.optional {
                out.push(format!("{}: {} required is wrong", d.id, p.name));
            }
        }
        if d.description.trim().is_empty() {
            out.push(format!("{}: no description", d.id));
        }
        let valid = !d.id.is_empty()
            && d.id.len() <= 128
            && d.id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c));
        if !valid {
            out.push(format!("{}: not a valid tool name", d.id));
        }
        out
    }

    #[test]
    fn every_scripting_action_is_a_tool_with_described_parameters() {
        // MCP-003 AC, MCP-014 (contract): every action scripts may call is a tool whose schema
        // has exactly its parameters, required where they are, each described; an action
        // without a parameter description fails here.
        let tmp = tempfile::tempdir().unwrap();
        let s = test_state(tmp.path());
        let tools = s.tool_list();
        let problems: Vec<String> = s
            .actions
            .defs()
            .filter(|d| offered_to_agents(d))
            .flat_map(|d| contract(d, &tools))
            .collect();
        assert!(problems.is_empty(), "{problems:#?}");
        // The settings, the rights and the server itself are never tools.
        for id in [
            "SetSetting",
            "ImportSettings",
            "settings.rights_management",
            "mcp.stop_all",
        ] {
            assert!(!tools.iter().any(|t| t["name"] == id), "{id}");
        }
        assert!(tools.len() > 300, "{}", tools.len());
        // An action whose parameter has no description fails the contract.
        const UNDESCRIBED: &[seized_core::action::Param] =
            &[seized_core::action::Param::required("Count", "")];
        let bad =
            seized_core::action::ActionDef::new("test.bad", "Bad", "A test").params(UNDESCRIBED);
        let problems = contract(&bad, &[action_tool(&bad)]);
        assert_eq!(problems, ["test.bad: parameter Count has no description"]);
    }

    #[test]
    fn an_added_action_is_a_tool_at_once_and_runs_with_its_context() {
        // MCP-003 AC: loading an add-in that registers an action makes a new tool appear
        // without reconnecting; results come back as structured content.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (_, _) = two_clients(&mut s, tmp.path(), 0);
        let writer = session(&mut s, "W");
        let list = |s: &mut AppState| {
            body(&s.handle_mcp_http(&request(
                Some("W"),
                Some(&writer),
                json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}),
            )))["result"]["tools"]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| t["name"].as_str().unwrap().to_string())
                .collect::<Vec<_>>()
        };
        assert!(!list(&mut s).contains(&"AgentEcho".to_string()));
        let script = tmp.path().join("echo.rhai");
        std::fs::write(
            &script,
            "/// @action AgentEcho\nfn act(context) { #{ result: \"echo \" + context.text } }\n",
        )
        .unwrap();
        s.load_script(&script, false).unwrap();
        assert!(
            list(&mut s).contains(&"AgentEcho".to_string()),
            "the same session sees it"
        );
        let r = body(&s.handle_mcp_http(&request(
            Some("W"),
            Some(&writer),
            tool("AgentEcho", json!({"text": "hi"})),
        )));
        assert_eq!(r["result"]["structuredContent"]["result"], "echo hi", "{r}");
        assert_eq!(r["result"]["structuredContent"]["context"]["text"], "hi");
        // An action acting outside the project needs the external profile.
        let mail = body(&s.handle_mcp_http(&request(
            Some("W"),
            Some(&writer),
            tool("config.send_mail", json!({"From": "a@b.example"})),
        )));
        assert_eq!(mail["result"]["structuredContent"]["needs"], "external");
        // The catalogue names every tool's profile and requirements.
        let cat = body(&s.handle_mcp_http(&request(
            Some("W"),
            Some(&writer),
            json!({"jsonrpc": "2.0", "id": 2, "method": "resources/read", "params": {"uri": TOOLS_URI}}),
        )));
        let tools: J =
            serde_json::from_str(cat["result"]["contents"][0]["text"].as_str().unwrap()).unwrap();
        let send = tools
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == "config.send_mail")
            .unwrap();
        assert_eq!(send["profile"], "external");
        assert_eq!(send["requirements"], json!(["ECU-080"]));
    }

    fn read(s: &mut AppState, session: &str, uri: &str) -> J {
        let r = body(&s.handle_mcp_http(&request(
            Some("R"),
            Some(session),
            json!({"jsonrpc": "2.0", "id": 5, "method": "resources/read", "params": {"uri": uri}}),
        )));
        serde_json::from_str(
            r["result"]["contents"][0]["text"]
                .as_str()
                .unwrap_or("null"),
        )
        .unwrap()
    }

    #[test]
    fn an_agent_reads_pages_objects_with_units_and_queries_in_pages() {
        // MCP-004 AC: an agent lists the pages, queries objects with a property and reads an
        // object's properties with units; a query over 10 000 objects returns pages.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (page, texts) = two_clients(&mut s, tmp.path(), 10_000);
        let reader = session(&mut s, "R");
        // A read-only session reads everything.
        let project = read(&mut s, &reader, crate::mcp_read::PROJECT_URI);
        assert_eq!(project["pages"].as_array().unwrap().len(), 1);
        assert_eq!(project["objects"]["text"], 10_000);
        assert!(project["libraries"]["symbols"].is_array());
        assert!(project["libraries"]["harness"].is_array());
        let p = read(&mut s, &reader, &format!("seized://page/{}", page.0));
        assert_eq!(p["objects"].as_array().unwrap().len(), 10_000);
        // The page's grid is a quantity: a number with its unit, beside its display text.
        let o = read(&mut s, &reader, &format!("seized://object/{}", page.0));
        let grid = o["properties"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["key"] == "grid")
            .unwrap();
        assert!(grid["value"]["unit"].is_string(), "{grid}");
        assert!(grid["value"]["value"].is_number(), "{grid}");
        let t = read(&mut s, &reader, &format!("seized://object/{}", texts[7].0));
        let content = t["properties"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["key"] == seized_core::text::CONTENT_KEY)
            .unwrap();
        assert_eq!(content["text"], "T7");
        assert_eq!(t["page"], page.0.to_string());
        // A class's schema names types, units and read-only flags.
        let schema = read(&mut s, &reader, "seized://class/page");
        let grid = schema["properties"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["key"] == "grid")
            .unwrap();
        assert_eq!(grid["type"], "quantity (length)");
        assert!(grid["unit"].is_string());
        // Querying 10 000 objects returns them a page at a time.
        let q = |s: &mut AppState, args: J| {
            body(&s.handle_mcp_http(&request(
                Some("R"),
                Some(&reader),
                tool("objects.query", args),
            )))["result"]["structuredContent"]
                .clone()
        };
        let first = q(
            &mut s,
            json!({"class": "text", "limit": 500, "fields": [seized_core::text::CONTENT_KEY]}),
        );
        assert_eq!(first["total"], 10_000);
        assert_eq!(first["items"].as_array().unwrap().len(), 500);
        assert_eq!(first["next_offset"], 500);
        assert!(first["items"][0]["fields"][seized_core::text::CONTENT_KEY]["text"].is_string());
        let last = q(
            &mut s,
            json!({"class": "text", "offset": 9_900, "limit": 500}),
        );
        assert_eq!(last["items"].as_array().unwrap().len(), 100);
        assert!(last["next_offset"].is_null());
        // Filters: a property's value, and text anywhere.
        let one = q(
            &mut s,
            json!({"class": "text", "where": [{"key": seized_core::text::CONTENT_KEY, "equals": "T4711"}]}),
        );
        assert_eq!(one["total"], 1);
        assert_eq!(one["items"][0]["id"], texts[4711].0.to_string());
        let some = q(&mut s, json!({"page": page.0.to_string(), "text": "t999"}));
        assert_eq!(some["total"], 11, "T999 and T9990 to T9999");
        // The templates are listed.
        let t = body(&s.handle_mcp_http(&request(
            Some("R"),
            Some(&reader),
            json!({"jsonrpc": "2.0", "id": 6, "method": "resources/templates/list"}),
        )));
        assert_eq!(
            t["result"]["resourceTemplates"].as_array().unwrap().len(),
            3
        );
    }

    fn pages(s: &AppState) -> usize {
        s.page_index().unwrap().order().len()
    }

    /// The undo history's labels, newest first.
    fn steps(s: &AppState) -> Vec<String> {
        s.session()
            .unwrap()
            .history
            .undo_labels()
            .map(String::from)
            .collect()
    }

    fn finished(s: &AppState) -> J {
        let r = s.mcp_finished.as_ref().unwrap().answered.as_ref().unwrap();
        serde_json::from_slice(&r.body).unwrap()
    }

    #[test]
    fn a_batch_with_a_bad_fourth_operation_changes_nothing_and_its_dry_run_shows_the_diff() {
        // MCP-005 AC: a batch whose fourth of five operations is invalid changes nothing and
        // names operation four; the dry run of the valid batch returns its diff and leaves the
        // project unchanged.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (page, _) = two_clients(&mut s, tmp.path(), 0);
        let writer = session(&mut s, "W");
        let p = page.0.to_string();
        let valid = vec![
            json!({"name": "page.create", "arguments": {"name": "7", "description": "Motor"}}),
            json!({"name": "symbol.place", "arguments": {
                "page": p, "library": "IEC_Symbol", "number": 17, "x": 80, "y": 184,
                "device_identifier": "Q9"}}),
            add_text(&page, 1),
            json!({"name": "object.set_property", "arguments": {"id": p, "key": "grid", "value": "0.5 cm"}}),
            add_text(&page, 2),
        ];
        let call = |s: &mut AppState, args: J| {
            s.handle_mcp_http(&request(Some("W"), Some(&writer), tool("batch", args)))
        };
        let (before, n_pages) = (steps(&s), pages(&s));
        let unchanged = |s: &AppState| {
            assert_eq!(steps(s), before, "no step");
            assert!(!s.session().unwrap().history.can_redo(), "nothing to redo");
            assert_eq!(pages(s), n_pages);
            assert_eq!(texts_on(s, page), 0);
        };

        // Invalid arguments in operation four: refused before anything runs.
        let mut bad = valid.clone();
        bad[3] = json!({"name": "object.set_property", "arguments": {"id": p, "key": "grid"}});
        let r = body(&call(&mut s, json!({"calls": bad})));
        let e = &r["result"]["structuredContent"];
        assert_eq!(r["result"]["isError"], true);
        assert_eq!(e["error"], "invalid_arguments");
        assert_eq!(e["operation"], 4);
        assert_eq!(e["tool"], "object.set_property");
        assert!(
            e["message"].as_str().unwrap().contains("value is missing"),
            "{e}"
        );
        unchanged(&s);

        // Operation four fails while it runs: the three before it are taken back.
        let mut failing = valid.clone();
        failing[3] = json!({"name": "page.set_name", "arguments": {
            "page": seized_core::object::ObjectId::new().0.to_string(), "name": "X"}});
        assert_eq!(call(&mut s, json!({"calls": failing})).status, 0, "running");
        while s.step_mcp() {}
        let e = finished(&s)["result"]["structuredContent"].clone();
        assert_eq!(e["error"], "failed");
        assert_eq!(e["operation"], 4);
        assert_eq!(e["tool"], "page.set_name");
        assert!(
            e["message"]
                .as_str()
                .unwrap()
                .starts_with("Operation 4 (page.set_name)")
        );
        unchanged(&s);

        // The dry run of the valid batch: its diff, and nothing changed.
        let r = body(&call(&mut s, json!({"calls": valid, "dry_run": true})));
        let d = &r["result"]["structuredContent"];
        assert_eq!(r["result"]["isError"], false, "{r}");
        assert_eq!(d["dry_run"], true);
        assert_eq!(d["result"]["calls"], 5);
        let created: Vec<&str> = d["diff"]["created"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["class"].as_str().unwrap())
            .collect();
        for class in ["page", "function", "text"] {
            assert!(created.contains(&class), "{class} in {created:?}");
        }
        assert_eq!(created.iter().filter(|c| **c == "text").count(), 2);
        let grid = d["diff"]["changed"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == p)
            .and_then(|c| {
                c["properties"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|x| x["key"] == "grid")
            })
            .unwrap_or_else(|| panic!("the page's grid changed: {d}"))
            .clone();
        // Given in centimetres, held in the grid's millimetres.
        assert_eq!(grid["after"]["unit"], "mm");
        assert!(
            (grid["after"]["value"].as_f64().unwrap() - 5.0).abs() < 1e-9,
            "{grid}"
        );
        unchanged(&s);

        // Run for real, it lands as one step with the device named as asked.
        assert_eq!(call(&mut s, json!({"calls": valid})).status, 0);
        while s.step_mcp() {}
        let done = finished(&s)["result"]["structuredContent"].clone();
        assert_eq!(done["calls"], 5, "{done}");
        assert!(
            done["results"][1]["device_tag"]
                .as_str()
                .unwrap()
                .ends_with("-Q9"),
            "{done}"
        );
        assert_eq!(pages(&s), n_pages + 1);
        assert_eq!(texts_on(&s, page), 2);
        assert_eq!(steps(&s)[0], "Agent writer: batch");
        assert_eq!(steps(&s)[1..], before[..], "one step");
    }

    #[test]
    fn single_calls_are_checked_and_dry_runs_change_nothing() {
        // MCP-005: arguments are checked against the schema before a tool runs; every editing
        // tool takes `dry_run`; coded errors.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (page, texts) = two_clients(&mut s, tmp.path(), 1);
        let writer = session(&mut s, "W");
        let reader = session(&mut s, "R");
        let call = |s: &mut AppState, token: &str, session: &str, name: &str, args: J| {
            body(&s.handle_mcp_http(&request(Some(token), Some(session), tool(name, args))))
                ["result"]
                .clone()
        };
        let before = steps(&s);
        let mut text = add_text(&page, 1)["arguments"].clone();
        text["dry_run"] = json!(true);
        let r = call(&mut s, "W", &writer, "page.add_text", text.clone());
        assert_eq!(r["isError"], false, "{r}");
        let created = &r["structuredContent"]["diff"]["created"][0];
        assert_eq!(created["class"], "text");
        assert_eq!(created["parent"], page.0.to_string());
        assert_eq!(texts_on(&s, page), 1, "only the one there before");
        assert_eq!(steps(&s), before);
        assert!(!s.session().unwrap().history.can_redo());
        // A changed property shows before and after; deleting shows what went.
        let set =
            json!({"id": page.0.to_string(), "key": "grid", "value": "2 mm", "dry_run": true});
        let r = call(&mut s, "W", &writer, "object.set_property", set);
        let changed = r["structuredContent"]["diff"]["changed"][0]["properties"]
            .as_array()
            .unwrap_or_else(|| panic!("{r}"))
            .iter()
            .find(|p| p["key"] == "grid")
            .unwrap()
            .clone();
        assert!(changed["before"]["value"].is_number(), "{changed}");
        assert_eq!(changed["after"], json!({"value": 2.0, "unit": "mm"}));
        let del = json!({"ids": [texts[0].0.to_string()], "dry_run": true});
        let r = call(&mut s, "W", &writer, "objects.delete", del);
        assert_eq!(
            r["structuredContent"]["diff"]["deleted"][0]["class"], "text",
            "{r}"
        );
        assert_eq!(texts_on(&s, page), 1);
        // An action tool that edits takes it too; one that reaches outside does not offer it.
        let tools = s.tool_list();
        let schema = |name: &str| {
            tools.iter().find(|t| t["name"] == name).unwrap()["inputSchema"]["properties"].clone()
        };
        assert!(schema("page.add_text")["dry_run"].is_object());
        assert!(schema("config.send_mail")["dry_run"].is_null());
        assert!(schema("project.tree")["dry_run"].is_null());
        // Bad arguments are refused with a code, before anything runs.
        let mut extra = add_text(&page, 2)["arguments"].clone();
        extra["colour"] = json!("red");
        let r = call(&mut s, "W", &writer, "page.add_text", extra);
        assert_eq!(r["structuredContent"]["error"], "invalid_arguments");
        assert!(
            r["structuredContent"]["message"]
                .as_str()
                .unwrap()
                .contains("colour")
        );
        let mut typed = add_text(&page, 2)["arguments"].clone();
        typed["x"] = json!("left");
        let r = call(&mut s, "W", &writer, "page.add_text", typed);
        assert_eq!(r["structuredContent"]["error"], "invalid_arguments");
        let r = call(
            &mut s,
            "W",
            &writer,
            "page.create",
            json!({"name": "9", "type": "nonsense"}),
        );
        assert!(
            r["structuredContent"]["message"]
                .as_str()
                .unwrap()
                .contains("one of"),
            "{r}"
        );
        // A read-only session cannot try edits either.
        let r = call(&mut s, "R", &reader, "page.add_text", text);
        assert_eq!(r["structuredContent"]["error"], "permission");
        assert_eq!(steps(&s), before, "nothing ran");
    }

    /// The texts on `page`, by content.
    fn contents(s: &AppState, page: seized_core::object::ObjectId) -> Vec<String> {
        let mut v: Vec<String> = s
            .session()
            .unwrap()
            .doc
            .children(page)
            .filter(|o| o.class == seized_core::props::class::TEXT)
            .map(|o| match o.get(seized_core::text::CONTENT_KEY) {
                Some(Value::MlText(m)) => m.0.values().cloned().collect(),
                _ => String::new(),
            })
            .collect();
        v.sort();
        v
    }

    #[test]
    fn rejecting_two_of_ten_agent_steps_leaves_the_checkpoint_plus_the_eight() {
        // MCP-011 AC: after ten changes past checkpoint "before-motor" the user rejects two and
        // accepts eight, and the project equals the checkpoint plus the eight.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (page, _) = two_clients(&mut s, tmp.path(), 0);
        let writer = session(&mut s, "W");
        let call = |s: &mut AppState, name: &str, args: J| {
            body(&s.handle_mcp_http(&request(Some("W"), Some(&writer), tool(name, args))))["result"]
                .clone()
        };
        let r = call(&mut s, "checkpoint.set", json!({"name": "before-motor"}));
        assert_eq!(r["isError"], false, "{r}");
        for k in 1..=10 {
            call(
                &mut s,
                "page.add_text",
                add_text(&page, k)["arguments"].clone(),
            );
        }
        let d = call(&mut s, "checkpoint.diff", json!({"name": "before-motor"}));
        assert_eq!(
            d["structuredContent"]["steps"].as_array().unwrap().len(),
            10
        );
        assert_eq!(
            d["structuredContent"]["diff"]["created"]
                .as_array()
                .unwrap()
                .len(),
            10
        );
        // The user reviews: ten agent steps; rejects the third and the seventh.
        assert_eq!(
            s.latest_checkpoint(),
            Some(("writer".to_string(), "before-motor".to_string()))
        );
        s.open_review("writer", "before-motor").unwrap();
        let rows = s.review_rows();
        assert_eq!(rows.len(), 10);
        assert!(
            rows.iter()
                .all(|r| r.label == "Agent writer: page.add_text" && r.objects == 1)
        );
        s.reject_step(rows[2].seq).unwrap();
        s.reject_step(rows[6].seq).unwrap();
        for r in &rows {
            if r.seq != rows[2].seq && r.seq != rows[6].seq {
                s.accept_step(r.seq);
            }
        }
        assert!(s.review_rows().is_empty(), "all decided");
        let want: Vec<String> = {
            let mut v: Vec<String> = [1, 2, 4, 5, 6, 8, 9, 10]
                .iter()
                .map(|k| format!("Device {k}"))
                .collect();
            v.sort();
            v
        };
        assert_eq!(contents(&s, page), want);
        // Against the checkpoint: exactly the eight created, nothing else.
        let d = s.checkpoint_diff("writer", "before-motor").unwrap();
        assert_eq!(d["diff"]["created"].as_array().unwrap().len(), 8);
        assert!(d["diff"]["changed"].as_array().unwrap().is_empty());
        assert!(d["diff"]["deleted"].as_array().unwrap().is_empty());
        // Each rejection is a step of its own, so the user can take it back.
        assert!(steps(&s)[0].starts_with("Reject: Agent writer"));
        // A dry run of the revert shows the eight going; the revert takes them back as one step.
        let r = call(
            &mut s,
            "checkpoint.revert",
            json!({"name": "before-motor", "dry_run": true}),
        );
        assert_eq!(
            r["structuredContent"]["diff"]["deleted"]
                .as_array()
                .unwrap()
                .len(),
            8,
            "{r}"
        );
        assert_eq!(contents(&s, page).len(), 8);
        let r = call(&mut s, "checkpoint.revert", json!({"name": "before-motor"}));
        assert_eq!(r["isError"], false, "{r}");
        assert!(contents(&s, page).is_empty());
        assert_eq!(steps(&s)[0], "Agent writer: checkpoint.revert");
        let list = call(&mut s, "checkpoint.list", json!({}));
        assert_eq!(
            list["structuredContent"]["checkpoints"][0]["client"],
            "writer"
        );
    }

    #[test]
    fn agents_undo_only_their_own_steps_and_reverts_over_the_users_work_ask() {
        // MCP-011: undo and redo are limited to the session's own steps; rejecting a step a
        // later one built on is refused; a revert taking back the user's steps asks first.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (page, _) = two_clients(&mut s, tmp.path(), 0);
        let writer = session(&mut s, "W");
        let call = |s: &mut AppState, name: &str, args: J| {
            body(&s.handle_mcp_http(&request(Some("W"), Some(&writer), tool(name, args))))["result"]
                .clone()
        };
        call(&mut s, "checkpoint.set", json!({"name": "cp"}));
        let t = call(
            &mut s,
            "page.add_text",
            add_text(&page, 1)["arguments"].clone(),
        );
        let id = t["structuredContent"]["id"].as_str().unwrap().to_string();
        let r = call(&mut s, "history.undo", json!({}));
        assert_eq!(
            r["structuredContent"]["undone"], "Agent writer: page.add_text",
            "{r}"
        );
        assert_eq!(texts_on(&s, page), 0);
        let r = call(&mut s, "history.redo", json!({}));
        assert_eq!(r["isError"], false, "{r}");
        assert_eq!(texts_on(&s, page), 1);
        // The user's own step is not the agent's to undo.
        let lang = s.lang.clone();
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("Move", {
                let (_, c) = seized_core::text::new_text(
                    page,
                    seized_geom::pt(1.0, 1.0),
                    [(
                        seized_core::text::CONTENT_KEY,
                        Value::MlText(seized_core::value::MlText::single(lang, "mine")),
                    )],
                );
                vec![c]
            })
            .unwrap();
        let r = call(&mut s, "history.undo", json!({}));
        assert_eq!(r["isError"], true);
        assert!(
            r["structuredContent"]["message"]
                .as_str()
                .unwrap()
                .contains("Move")
        );
        // Nor can undo run inside a batch.
        let r = call(
            &mut s,
            "batch",
            json!({"calls": [{"name": "history.undo"}]}),
        );
        assert_eq!(r["structuredContent"]["error"], "unknown_tool");
        // A later step changed the text: rejecting its creation alone is refused.
        let r = call(
            &mut s,
            "object.set_property",
            json!({"id": id, "key": seized_core::text::CONTENT_KEY, "value": "changed"}),
        );
        assert_eq!(r["isError"], false, "{r}");
        s.open_review("writer", "cp").unwrap();
        let rows = s.review_rows();
        let first = rows
            .iter()
            .find(|r| r.label.ends_with("page.add_text"))
            .unwrap();
        let e = s.reject_step(first.seq).unwrap_err();
        assert!(e.contains("object.set_property"), "{e}");
        // The later one alone can go.
        let later = rows
            .iter()
            .find(|r| r.label.ends_with("object.set_property"))
            .unwrap();
        s.reject_step(later.seq).unwrap();
        assert!(contents(&s, page).contains(&"Device 1".to_string()));
        // Reverting would take back the user's step: held for the user.
        let before = steps(&s);
        let r = s.handle_mcp_http(&request(
            Some("W"),
            Some(&writer),
            tool("checkpoint.revert", json!({"name": "cp"})),
        ));
        assert_eq!(r.status, 0, "held");
        assert_eq!(s.mcp.as_ref().unwrap().pending.len(), 1);
        assert_eq!(steps(&s), before);
        s.answer_mcp(false);
        assert_eq!(steps(&s), before, "refused: nothing changed");
        // A checkpoint undone past is gone from the history.
        s.undo(10).unwrap();
        let r = call(&mut s, "checkpoint.diff", json!({"name": "cp"}));
        assert!(
            r["structuredContent"]["message"]
                .as_str()
                .unwrap()
                .contains("no longer"),
            "{r}"
        );
    }

    /// A tool's answer split into its image (decoded) and its structured content.
    fn image_answer(r: &J) -> (image::RgbaImage, J) {
        let content = r["result"]["content"].as_array().unwrap();
        assert_eq!(content[0]["type"], "image", "{r}");
        assert_eq!(content[0]["mimeType"], "image/png");
        let png = seized_core::base64::decode(content[0]["data"].as_str().unwrap()).unwrap();
        let img = image::load_from_memory(&png).unwrap().to_rgba8();
        let meta = r["result"]["structuredContent"].clone();
        assert!(
            meta.get(crate::mcp_view::IMAGE).is_none(),
            "the image is not repeated"
        );
        (img, meta)
    }

    #[test]
    fn an_agent_sees_the_page_moves_a_device_it_picked_and_sees_it_moved() {
        // MCP-006 AC: an agent renders a page with identifiers, moves a device it picked from
        // the image, renders again and sees it moved; the user's view showed the page it
        // pointed at. The rendering is deterministic: a golden image.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.fonts = crate::fonts::FontLibrary::new(Box::new(crate::fonts::testing::TestFonts));
        let (page, _) = two_clients(&mut s, tmp.path(), 0);
        let writer = session(&mut s, "W");
        let call = |s: &mut AppState, name: &str, args: J| {
            body(&s.handle_mcp_http(&request(Some("W"), Some(&writer), tool(name, args))))
        };
        let p = page.0.to_string();
        for (n, x) in [("Q1", 80), ("K1", 140)] {
            let r = call(
                &mut s,
                "symbol.place",
                json!({"page": p, "library": "IEC_Symbol",
                "number": 17, "x": x, "y": 180, "device_identifier": n}),
            );
            assert_eq!(r["result"]["isError"], false, "{r}");
        }
        let render = |s: &mut AppState| {
            image_answer(&call(s, "page.render", json!({"page": p, "width": 1200})))
        };
        let (img, meta) = render(&mut s);
        assert_eq!((img.width(), meta["width"].as_u64().unwrap()), (1200, 1200));
        let devices = meta["devices"].as_array().unwrap().clone();
        assert_eq!(devices.len(), 2, "{meta}");
        // The agent picks -K1 by its number in the image; its box is drawn there.
        let k1 = devices
            .iter()
            .find(|d| d["device_tag"].as_str().unwrap().ends_with("-K1"))
            .unwrap()
            .clone();
        let bx = |d: &J, i: usize| d["box_px"][i].as_f64().unwrap();
        let (x0, y0) = (bx(&k1, 0) as u32 + 1, (bx(&k1, 1) + bx(&k1, 3)) as u32 / 2);
        assert_eq!(
            img.get_pixel(x0, y0).0,
            [200, 0, 160, 255],
            "the box's left edge"
        );
        // It moves it 40 mm right and renders again.
        let r = call(
            &mut s,
            "objects.move",
            json!({"ids": [k1["id"]], "dx": 40, "dy": 0}),
        );
        assert_eq!(r["result"]["isError"], false, "{r}");
        let (_, after) = render(&mut s);
        let moved = after["devices"]
            .as_array()
            .unwrap()
            .iter()
            .find(|d| d["id"] == k1["id"])
            .unwrap()
            .clone();
        let k = meta["px_per_mm"].as_f64().unwrap();
        assert!(
            (bx(&moved, 0) - bx(&k1, 0) - 40.0 * k).abs() < 2.0,
            "{k1} moved to {moved}"
        );
        assert!((bx(&moved, 1) - bx(&k1, 1)).abs() < 1.0);
        // A region: only part of the page, at the pixels asked for, boxes relative to it.
        let r = call(
            &mut s,
            "page.render",
            json!({"page": p, "width": 400,
            "region": {"x": 60, "y": 150, "width": 60, "height": 60}}),
        );
        let (part, m) = image_answer(&r);
        assert_eq!(part.width(), 400);
        assert_eq!(
            m["devices"].as_array().unwrap().len(),
            1,
            "only -Q1 is in it: {m}"
        );
        // It points the user's view at the page and the device.
        s.selected_page = None;
        let r = call(&mut s, "view.show", json!({"page": p, "ids": [k1["id"]]}));
        assert_eq!(r["result"]["isError"], false, "{r}");
        assert_eq!(s.selected_page, Some(page));
        assert_eq!(s.agent_marks.as_ref().unwrap().0.len(), 1);
        // Deterministic: the same page renders to the same pixels, those of the golden image
        // (the drawing area: the title block holds the time the page was changed).
        let drawing = |s: &mut AppState| {
            image_answer(&call(
                s,
                "page.render",
                json!({"page": p, "width": 800,
                "region": {"x": 40, "y": 140, "width": 200, "height": 60}}),
            ))
            .0
        };
        let (again, now) = (drawing(&mut s), drawing(&mut s));
        assert_eq!(again.as_raw(), now.as_raw());
        let golden = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/mcp-page.png");
        if std::env::var_os("SEIZED_BLESS").is_some() {
            std::fs::create_dir_all(std::path::Path::new(golden).parent().unwrap()).unwrap();
            now.save(golden).unwrap();
        }
        let want = image::open(golden)
            .expect("run SEIZED_BLESS=1 cargo test -p seized-schematic an_agent_sees")
            .to_rgba8();
        assert!(
            want.as_raw() == now.as_raw(),
            "the page renders differently from tests/golden/mcp-page.png; look at it and bless with SEIZED_BLESS=1"
        );
    }

    #[test]
    fn a_duplicate_device_tag_is_an_error_naming_both_and_values_are_explained() {
        // MCP-007 AC: a duplicate device tag an agent created is an error naming both
        // objects; explaining a generated value returns its formula and the parameters it read.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (page, _) = two_clients(&mut s, tmp.path(), 0);
        let writer = session(&mut s, "W");
        let call = |s: &mut AppState, name: &str, args: J| {
            body(&s.handle_mcp_http(&request(Some("W"), Some(&writer), tool(name, args))))["result"]
                .clone()
        };
        let p = page.0.to_string();
        // A clean page first, then a checkpoint, then the agent's mistake.
        let first = call(
            &mut s,
            "symbol.place",
            json!({"page": p, "library": "IEC_Symbol",
            "number": 17, "x": 80, "y": 180, "device_identifier": "Q1"}),
        );
        let first = first["structuredContent"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let clean = call(&mut s, "checks.run", json!({"numbers": [15001]}));
        assert_eq!(clean["structuredContent"]["errors"], 0, "{clean}");
        call(&mut s, "checkpoint.set", json!({"name": "before"}));
        let second = call(
            &mut s,
            "symbol.place",
            json!({"page": p, "library": "IEC_Symbol",
            "number": 17, "x": 140, "y": 180, "device_identifier": "Q1"}),
        );
        let second = second["structuredContent"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let messages_before = s
            .session()
            .unwrap()
            .doc
            .of_class(seized_core::check::MESSAGE_CLASS)
            .count();
        for args in [
            json!({}),
            json!({"scope": "since_checkpoint", "checkpoint": "before"}),
            json!({"scope": "pages", "pages": [p]}),
        ] {
            let r = call(&mut s, "checks.run", args.clone());
            let c = &r["structuredContent"];
            let dup: Vec<&J> = c["messages"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|m| m["number"] == 15001)
                .collect();
            assert_eq!(dup.len(), 1, "{args}: {c}");
            let m = dup[0];
            assert_eq!(m["category"], "error");
            assert!(m["text"].as_str().unwrap().contains("-Q1"), "{m}");
            assert!(m["fix"].as_str().unwrap().contains("another device tag"));
            let mut named = vec![m["object"].as_str().unwrap().to_string()];
            named.extend(
                m["related"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|x| x.as_str().unwrap().to_string()),
            );
            named.sort();
            let mut both = vec![first.clone(), second.clone()];
            both.sort();
            assert_eq!(named, both, "both devices are named");
            assert_eq!(m["page"], p);
        }
        // Nothing was stored: the user's message list is theirs.
        assert_eq!(
            s.session()
                .unwrap()
                .doc
                .of_class(seized_core::check::MESSAGE_CLASS)
                .count(),
            messages_before
        );
        // Another page holds no error.
        let other = call(&mut s, "page.create", json!({"name": "2"}));
        let other = other["structuredContent"]["id"].clone();
        let r = call(
            &mut s,
            "checks.run",
            json!({"scope": "pages", "pages": [other], "numbers": [15001]}),
        );
        assert_eq!(r["structuredContent"]["errors"], 0, "{r}");
        // The device explained: its tag, block by block, and its (empty) connections.
        let e = call(&mut s, "explain", json!({"id": second}));
        let d = &e["structuredContent"];
        assert!(
            d["device_tag"]["full"].as_str().unwrap().ends_with("-Q1"),
            "{d}"
        );
        assert!(
            d["device_tag"]["own_blocks"]
                .as_array()
                .unwrap()
                .iter()
                .any(|b| b["block"] == "Device" && b["value"] == "Q1"),
            "{d}"
        );
        assert!(d["cross_reference"]["refers_to"].is_array());
        assert!(d["connections"].as_array().unwrap().is_empty());
        // A configurator value explained: its formula and what it read.
        let model = tmp.path().join("m.sscm");
        crate::config_jobs::tests::model_file(&model);
        s.open_config_model(&model).unwrap();
        let class = seized_core::config_action::named(s.config_doc().unwrap(), "L.Motor")
            .unwrap()
            .id;
        let (_, c) = seized_core::config_component::add_parameter(
            s.config_doc().unwrap(),
            class,
            "Sum",
            "Integer",
            "",
            "=$A + $B + 1",
        )
        .unwrap();
        s.config_commit("Parameter", vec![c]).unwrap();
        let e = call(
            &mut s,
            "explain",
            json!({"component": "P.M1", "parameter": "Sum"}),
        );
        let v = &e["structuredContent"];
        assert_eq!(v["value"], 1, "{e}");
        assert!(v["formula"].as_str().unwrap().contains("$A"), "{v}");
        let read: Vec<&str> = v["reads"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["parameter"].as_str().unwrap())
            .collect();
        assert_eq!(read, ["A", "B"]);
        assert!(
            v["reads"]
                .as_array()
                .unwrap()
                .iter()
                .all(|r| r["value"] == 0)
        );
        let bad = call(
            &mut s,
            "explain",
            json!({"component": "P.M1", "parameter": "Nope"}),
        );
        assert_eq!(bad["isError"], true);
    }

    #[test]
    fn an_agent_configures_a_feeder_and_generates_the_schematic() {
        // MCP-008 AC: an agent instantiates a feeder, switches its inspect option on,
        // generates the schematic and reports the pages; the option evaluates to true with its
        // trace. The feeder has no page components of its own: its configurator project also
        // holds the machine whose page and fragments generate the schematic.
        use seized_core::config_examples as ce;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (line, _) = crate::config_generate_ui::tests::machine_line(&mut s, tmp.path());
        s.add_feeder_sample().unwrap();
        s.open_config_editor(line).unwrap();
        s.workbench()
            .unwrap()
            .assemblies
            .get_mut(&line)
            .unwrap()
            .imports = vec!["L".into(), ce::MECHATRONIC.into()];
        s.save_config_assembly(line).unwrap();
        s.settings.set(ENABLED_SETTING, Value::Bool(true)).unwrap();
        s.settings
            .set(TOKENS_SETTING, Value::Text("writer W external\n".into()))
            .unwrap();
        s.poll_mcp();
        let writer = session(&mut s, "W");
        let call = |s: &mut AppState, name: &str, args: J| {
            body(&s.handle_mcp_http(&request(Some("W"), Some(&writer), tool(name, args))))["result"]
                .clone()
        };
        let class = ce::class_name(s.config_doc().unwrap(), "Feeder").unwrap();
        let r = call(
            &mut s,
            "config.instantiate",
            json!({"class": class, "into": "Line"}),
        );
        assert_eq!(r["isError"], false, "{r}");
        let feeder = r["structuredContent"]["id"].as_str().unwrap().to_string();
        assert_eq!(
            r["structuredContent"]["parameters"][ce::INSPECT_OPTION],
            false
        );
        let inspect = |s: &AppState| {
            let doc = s.config_doc().unwrap();
            let f = seized_core::object::ObjectId::parse(&feeder).unwrap();
            let unit = doc
                .children(f)
                .find(|o| seized_core::config_model::name(o) == "Inspect")
                .unwrap()
                .id;
            seized_core::config_component::is_enabled(doc, unit).0
        };
        assert!(!inspect(&s), "the inspection unit is off with the option");
        // The option switched on: one step in the model's history, named after the agent.
        let r = call(
            &mut s,
            "config.set_value",
            json!({"component": feeder,
            "parameter": ce::INSPECT_OPTION, "value": "true"}),
        );
        assert_eq!(
            r["structuredContent"]["parameters"][ce::INSPECT_OPTION],
            true,
            "{r}"
        );
        assert!(inspect(&s), "the inspection unit is on");
        let labels: Vec<String> = s
            .config_workbench
            .as_ref()
            .unwrap()
            .model
            .as_ref()
            .unwrap()
            .session
            .history
            .undo_labels()
            .map(String::from)
            .collect();
        assert_eq!(labels[0], "Agent writer: config.set_value");
        assert_eq!(labels[1], "Agent writer: config.instantiate");
        // The option evaluates to true, with its trace.
        let r = call(
            &mut s,
            "config.evaluate",
            json!({"component": feeder,
            "formula": format!("=${}", ce::INSPECT_OPTION)}),
        );
        let e = &r["structuredContent"];
        assert_eq!(e["value"], true, "{e}");
        let trace = e["trace"].as_array().unwrap();
        assert_eq!(trace[0]["expr"], format!("${}", ce::INSPECT_OPTION), "{e}");
        assert_eq!(trace[0]["result"], true);
        // The inspection unit's disabler, read through its parent: a trace of two levels.
        let r = call(
            &mut s,
            "config.evaluate",
            json!({"component": "Line.Feeder1.Inspect",
            "formula": format!("=not mc.${}", ce::INSPECT_OPTION)}),
        );
        let e = &r["structuredContent"];
        assert_eq!(e["value"], false, "{e}");
        assert!(e["trace"].as_array().unwrap().len() >= 2, "{e}");
        // Switching a component off and on again.
        let r = call(
            &mut s,
            "config.enable",
            json!({"component": "Line.Feeder1.Store", "enabled": false}),
        );
        assert_eq!(r["structuredContent"]["enabled"], false, "{r}");
        let r = call(
            &mut s,
            "config.enable",
            json!({"component": "Line.Feeder1.Store", "enabled": true}),
        );
        assert_eq!(r["structuredContent"]["enabled"], true, "{r}");
        // A failing call leaves the model as it was.
        let before = s.config_doc().unwrap().clone();
        let r = call(
            &mut s,
            "config.set_value",
            json!({"component": feeder,
            "parameter": "Nonsense", "value": "1"}),
        );
        assert_eq!(r["isError"], true);
        assert_eq!(
            s.config_doc().unwrap().iter().count(),
            before.iter().count()
        );
        // Generating switches the open project: the user is asked; allowed, it answers the
        // generated pages.
        let out = tmp.path().join("out");
        std::fs::create_dir_all(&out).unwrap();
        let held = s.handle_mcp_http(&request(
            Some("W"),
            Some(&writer),
            tool(
                "config.generate_schematic",
                json!({"project": "Line",
                "folder": out.display().to_string(), "name": "FeederLine"}),
            ),
        ));
        assert_eq!(held.status, 0, "held for the user");
        let answer = s.answer_mcp(true).unwrap();
        let g: J = serde_json::from_slice(&answer.body).unwrap();
        let g = &g["result"]["structuredContent"];
        assert!(g["path"].as_str().unwrap().contains("FeederLine"), "{g}");
        assert!(g["messages"].as_array().unwrap().is_empty(), "{g}");
        assert!(!g["pages"].as_array().unwrap().is_empty(), "{g}");
        assert_eq!(s.project_tree()["project"], "FeederLine");
    }

    #[test]
    fn a_subscribed_agent_is_told_when_the_user_moves_a_device_and_reads_the_selection() {
        // MCP-009 AC: a subscribed agent is told when the user moves a device on the page; the
        // selection resource returns the two terminals the user selected.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (page, _) = two_clients(&mut s, tmp.path(), 0);
        let writer = session(&mut s, "W");
        let rpc = |s: &mut AppState, method: &str, params: J| {
            body(&s.handle_mcp_http(&request(
                Some("W"),
                Some(&writer),
                json!({"jsonrpc": "2.0", "id": 3, "method": method, "params": params}),
            )))
        };
        let call = |s: &mut AppState, name: &str, args: J| {
            rpc(s, "tools/call", json!({"name": name, "arguments": args}))["result"]
                ["structuredContent"]
                .clone()
        };
        let p = page.0.to_string();
        let place = |s: &mut AppState, number: u32, x: i32, dt: &str| {
            call(
                s,
                "symbol.place",
                json!({"page": p, "library": "IEC_Symbol", "number": number,
                "x": x, "y": 180, "device_identifier": dt}),
            )["id"]
                .as_str()
                .unwrap()
                .to_string()
        };
        let motor = place(&mut s, 17, 80, "Q1");
        let x1 = place(&mut s, 23, 140, "X1");
        let x2 = place(&mut s, 23, 160, "X1");
        // The server offers subscriptions; the agent subscribes to the page and the selection.
        let init = body(&s.handle_mcp_http(&request(
            Some("W"),
            None,
            json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {
                "protocolVersion": PROTOCOL, "capabilities": {}, "clientInfo": {"name": "W", "version": "1"}}}),
        )));
        assert_eq!(
            init["result"]["capabilities"]["resources"]["subscribe"],
            true
        );
        for uri in [
            format!("seized://page/{p}"),
            crate::mcp_live::SELECTION_URI.to_string(),
        ] {
            let r = rpc(&mut s, "resources/subscribe", json!({"uri": uri}));
            assert!(r.get("error").is_none(), "{r}");
        }
        let r = rpc(
            &mut s,
            "resources/subscribe",
            json!({"uri": "seized://nowhere"}),
        );
        assert_eq!(r["error"]["code"], -32602);
        let position = call(&mut s, "changes.since", json!({}))["position"]
            .as_u64()
            .unwrap();
        s.publish_mcp_changes();
        assert!(
            s.take_notifications(&writer).is_empty(),
            "nothing changed yet"
        );
        // The user moves the motor protection switch: the agent is told the page changed.
        let id = seized_core::object::ObjectId::parse(&motor).unwrap();
        s.move_elements(&[id], seized_geom::pt(10.0, 0.0)).unwrap();
        s.element_selection.ids.clear();
        s.element_selection.page = None;
        s.publish_mcp_changes();
        let told = s.take_notifications(&writer);
        let uris: Vec<&str> = told
            .iter()
            .map(|n| {
                assert_eq!(n["method"], "notifications/resources/updated");
                n["params"]["uri"].as_str().unwrap()
            })
            .collect();
        assert!(
            uris.contains(&format!("seized://page/{p}").as_str()),
            "{told:?}"
        );
        // The change feed names what moved, from the position the agent had.
        let feed = call(&mut s, "changes.since", json!({"position": position}));
        assert!(
            feed["changed"]
                .as_array()
                .unwrap()
                .iter()
                .any(|c| c["id"] == motor),
            "{feed}"
        );
        assert!(feed["position"].as_u64().unwrap() > position);
        // The user selects the two terminals: the agent is told, and reads them.
        s.element_selection.page = Some(page);
        s.element_selection.ids = [x1.clone(), x2.clone()]
            .iter()
            .map(|t| seized_core::object::ObjectId::parse(t).unwrap())
            .collect();
        s.publish_mcp_changes();
        let told = s.take_notifications(&writer);
        assert!(
            told.iter()
                .any(|n| n["params"]["uri"] == crate::mcp_live::SELECTION_URI),
            "{told:?}"
        );
        let sel = rpc(
            &mut s,
            "resources/read",
            json!({"uri": crate::mcp_live::SELECTION_URI}),
        );
        let sel: J =
            serde_json::from_str(sel["result"]["contents"][0]["text"].as_str().unwrap()).unwrap();
        let mut got: Vec<&str> = sel["objects"]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| {
                assert_eq!(o["terminal"], true, "{o}");
                assert!(o["device_tag"].as_str().unwrap().ends_with("-X1"), "{o}");
                o["id"].as_str().unwrap()
            })
            .collect();
        got.sort_unstable();
        let mut want = vec![x1.as_str(), x2.as_str()];
        want.sort_unstable();
        assert_eq!(got, want);
        assert_eq!(sel["page"], p);
        // The view: the page the user looks at.
        let view = rpc(
            &mut s,
            "resources/read",
            json!({"uri": crate::mcp_live::VIEW_URI}),
        );
        assert!(
            view["result"]["contents"][0]["text"]
                .as_str()
                .unwrap()
                .contains(&p)
        );
        // Unsubscribed, the agent is told nothing more of the page.
        rpc(
            &mut s,
            "resources/unsubscribe",
            json!({"uri": format!("seized://page/{p}")}),
        );
        s.move_elements(&[id], seized_geom::pt(10.0, 0.0)).unwrap();
        s.publish_mcp_changes();
        assert!(
            !s.take_notifications(&writer)
                .iter()
                .any(|n| n["params"]["uri"] == format!("seized://page/{p}")),
        );
        // The stream of notifications is a GET on the session; without one it is refused.
        let get = |session: Option<&str>| {
            let mut r = request(Some("W"), session, json!({}));
            r.method = "GET".into();
            r
        };
        assert_eq!(
            s.handle_mcp_http(&get(Some(&writer))).content_type,
            "text/event-stream"
        );
        assert_eq!(s.handle_mcp_http(&get(None)).status, 400);
        // Stop all agents ends the subscriptions.
        s.stop_mcp_agents();
        assert!(s.mcp_subscribers.is_empty());
    }

    #[test]
    fn a_stdio_client_gets_its_notifications_after_each_answer() {
        // MCP-009 over stdio: notifications follow the answer that caused them.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (page, _) = two_clients(&mut s, tmp.path(), 0);
        let p = page.0.to_string();
        let lines = [
            json!({"jsonrpc": "2.0", "id": 1, "method": "resources/subscribe", "params": {"uri": format!("seized://page/{p}")}}),
            tool("page.add_text", add_text(&page, 1)["arguments"].clone()),
        ]
        .iter()
        .map(J::to_string)
        .collect::<Vec<_>>()
        .join("\n");
        let mut out = Vec::new();
        serve_stdio(&mut s, lines.as_bytes(), &mut out).unwrap();
        let out: Vec<J> = String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(out.len(), 3, "{out:?}");
        assert_eq!(out[0]["id"], 1);
        assert_eq!(out[1]["id"], 9, "the call's answer first");
        assert_eq!(out[2]["method"], "notifications/resources/updated");
        assert_eq!(out[2]["params"]["uri"], format!("seized://page/{p}"));
    }

    #[test]
    fn prompts_name_the_projects_macros_and_a_long_check_reports_progress_and_cancels() {
        // MCP-012 AC: the motor-starter prompt refers to the project's own macros; a full check
        // reports progress and cancels cleanly.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (page, _) = two_clients(&mut s, tmp.path(), 0);
        s.macros_dir = tmp.path().join("macros");
        std::fs::create_dir_all(s.macros_dir.join("Starters")).unwrap();
        std::fs::write(s.macros_dir.join("Starters").join("DOL_400V.sschwm"), "").unwrap();
        std::fs::write(s.macros_dir.join("notes.txt"), "").unwrap();
        let writer = session(&mut s, "W");
        let rpc = |s: &mut AppState, method: &str, params: J| {
            body(&s.handle_mcp_http(&request(
                Some("W"),
                Some(&writer),
                json!({"jsonrpc": "2.0", "id": 7, "method": method, "params": params}),
            )))
        };
        // The prompts, and the motor starter written against this project's macros.
        let list = rpc(&mut s, "prompts/list", json!({}));
        let names: Vec<&str> = list["result"]["prompts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            [
                "motor_starter",
                "plc_documentation",
                "check_and_fix",
                "configurator_form"
            ]
        );
        let p = rpc(
            &mut s,
            "prompts/get",
            json!({"name": "motor_starter", "arguments": {"motor": "M3"}}),
        );
        let text = p["result"]["messages"][0]["content"]["text"]
            .as_str()
            .unwrap();
        assert!(text.contains("Starters/DOL_400V.sschwm"), "{text}");
        assert!(!text.contains("notes.txt"));
        assert!(text.contains("-M3") && text.contains("Plant"), "{text}");
        let missing = rpc(
            &mut s,
            "prompts/get",
            json!({"name": "plc_documentation", "arguments": {}}),
        );
        assert_eq!(missing["error"]["code"], -32602);
        // The guidance resources.
        let list = rpc(&mut s, "resources/list", json!({}));
        let uris: Vec<&str> = list["result"]["resources"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["uri"].as_str().unwrap())
            .collect();
        for u in [
            crate::mcp_prompts::CONVENTIONS_URI,
            crate::mcp_prompts::LIBRARIES_URI,
            crate::mcp_prompts::PROPERTIES_URI,
        ] {
            assert!(uris.contains(&u), "{u}");
        }
        let read = |s: &mut AppState, uri: &str| -> J {
            let r = rpc(s, "resources/read", json!({"uri": uri}));
            serde_json::from_str(r["result"]["contents"][0]["text"].as_str().unwrap()).unwrap()
        };
        let c = read(&mut s, crate::mcp_prompts::CONVENTIONS_URI);
        assert!(
            c["device_tag_example"].as_str().unwrap().contains("-Q1"),
            "{c}"
        );
        let l = read(&mut s, crate::mcp_prompts::LIBRARIES_URI);
        assert!(
            l["symbol_libraries"]
                .as_array()
                .unwrap()
                .iter()
                .any(|x| x["name"] == "IEC_Symbol")
        );
        assert_eq!(l["macro_files"], json!(["Starters/DOL_400V.sschwm"]));
        let props = read(&mut s, crate::mcp_prompts::PROPERTIES_URI);
        assert!(props["classes"]["page"].as_array().unwrap().len() > 3);
        // A duplicate device tag for the checks to find.
        for x in [80, 140] {
            rpc(
                &mut s,
                "tools/call",
                json!({"name": "symbol.place", "arguments": {"page": page.0.to_string(),
                "library": "IEC_Symbol", "number": 17, "x": x, "y": 180, "device_identifier": "Q1"}}),
            );
        }
        let direct = rpc(
            &mut s,
            "tools/call",
            json!({"name": "checks.run", "arguments": {}}),
        );
        let direct = direct["result"]["structuredContent"].clone();
        let steps_before = steps(&s);
        // With a progress token the check runs class by class and reports each.
        let long = json!({"jsonrpc": "2.0", "id": 21, "method": "tools/call", "params": {
            "name": "checks.run", "arguments": {}, "_meta": {"progressToken": "full-check"}}});
        assert_eq!(
            s.handle_mcp_http(&request(Some("W"), Some(&writer), long.clone()))
                .status,
            0
        );
        let total = s.mcp_running.as_ref().unwrap().progress().1;
        assert!(total > 3, "one step per check class: {total}");
        let mut reported = Vec::new();
        while s.step_mcp() {
            reported.extend(s.take_notifications(&writer));
        }
        let progress: Vec<u64> = reported
            .iter()
            .filter(|n| n["method"] == "notifications/progress")
            .map(|n| {
                assert_eq!(n["params"]["progressToken"], "full-check");
                assert_eq!(n["params"]["total"], total);
                n["params"]["progress"].as_u64().unwrap()
            })
            .collect();
        assert_eq!(progress, (1..=total as u64).collect::<Vec<_>>());
        let answer = finished(&s);
        let merged = &answer["result"]["structuredContent"];
        assert_eq!(merged["errors"], direct["errors"], "{merged}");
        assert_eq!(merged["warnings"], direct["warnings"]);
        assert_eq!(
            merged["messages"].as_array().unwrap().len(),
            direct["messages"].as_array().unwrap().len()
        );
        assert!(
            merged["messages"]
                .as_array()
                .unwrap()
                .iter()
                .any(|m| m["number"] == 15001)
        );
        assert_eq!(steps(&s), steps_before, "a check changes nothing");
        // Cancelled by the agent after two classes: a clean cancellation, nothing changed.
        s.handle_mcp_http(&request(Some("W"), Some(&writer), long));
        s.step_mcp();
        s.step_mcp();
        let cancel = json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": 21}});
        s.handle_mcp_http(&request(Some("W"), Some(&writer), cancel));
        assert!(s.mcp_running.is_none());
        let answer = finished(&s);
        assert_eq!(
            answer["result"]["structuredContent"]["error"], "cancelled",
            "{answer}"
        );
        assert_eq!(answer["result"]["structuredContent"]["done"], 2);
        assert_eq!(steps(&s), steps_before);
        // A batch with a progress token reports its calls too.
        let batch = json!({"jsonrpc": "2.0", "id": 22, "method": "tools/call", "params": {
            "name": "batch", "arguments": {"calls": [add_text(&page, 1), add_text(&page, 2)]},
            "_meta": {"progressToken": 5}}});
        s.handle_mcp_http(&request(Some("W"), Some(&writer), batch));
        while s.step_mcp() {}
        let told = s.take_notifications(&writer);
        assert_eq!(
            told.iter()
                .filter(|n| n["method"] == "notifications/progress"
                    && n["params"]["progressToken"] == 5)
                .count(),
            2
        );
    }

    #[test]
    fn two_agents_edit_their_pages_with_their_own_names_and_checkpoints() {
        // MCP-013 AC: two sessions edit different pages and the undo history names each; each
        // agent's checkpoints are its own.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (first, _) = two_clients(&mut s, tmp.path(), 0);
        s.settings
            .set(
                TOKENS_SETTING,
                Value::Text("alice A edit\nbob B edit\n".into()),
            )
            .unwrap();
        let (a, b) = (session(&mut s, "A"), session(&mut s, "B"));
        let call = |s: &mut AppState, token: &str, session: &str, name: &str, args: J| {
            body(&s.handle_mcp_http(&request(Some(token), Some(session), tool(name, args))))
                ["result"]
                .clone()
        };
        let second = call(&mut s, "B", &b, "page.create", json!({"name": "2"}));
        let second = second["structuredContent"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        for (token, session) in [("A", &a), ("B", &b)] {
            let r = call(
                &mut s,
                token,
                session,
                "checkpoint.set",
                json!({"name": "before"}),
            );
            assert_eq!(r["isError"], false, "{r}");
        }
        // Interleaved, each on its page.
        for k in 1..=2 {
            call(
                &mut s,
                "A",
                &a,
                "page.add_text",
                add_text(&first, k)["arguments"].clone(),
            );
            let mut on_second = add_text(&first, k)["arguments"].clone();
            on_second["page"] = json!(second);
            call(&mut s, "B", &b, "page.add_text", on_second);
        }
        let labels = steps(&s);
        assert_eq!(
            labels[..4],
            [
                "Agent bob: page.add_text",
                "Agent alice: page.add_text",
                "Agent bob: page.add_text",
                "Agent alice: page.add_text",
            ]
        );
        // Each agent's checkpoint of the same name is its own; each lists only its own.
        let list = call(&mut s, "A", &a, "checkpoint.list", json!({}));
        let cps = list["structuredContent"]["checkpoints"]
            .as_array()
            .unwrap()
            .clone();
        assert_eq!(cps.len(), 1);
        assert_eq!(cps[0]["client"], "alice");
        // Bob's page was created before his checkpoint, Alice's before hers: both see the
        // four texts since; neither reads the other's checkpoint.
        assert!(s.checkpoint("alice", "before").is_ok() && s.checkpoint("bob", "before").is_ok());
        assert!(s.checkpoint("carol", "before").is_err());
        let d = call(
            &mut s,
            "B",
            &b,
            "checkpoint.diff",
            json!({"name": "before"}),
        );
        assert_eq!(
            d["structuredContent"]["diff"]["created"]
                .as_array()
                .unwrap()
                .len(),
            4
        );
        // Undo is each agent's own: Bob cannot undo Alice's last step.
        let r = call(&mut s, "B", &b, "history.undo", json!({}));
        assert_eq!(
            r["structuredContent"]["undone"], "Agent bob: page.add_text",
            "{r}"
        );
        let r = call(&mut s, "B", &b, "history.undo", json!({}));
        assert_eq!(r["isError"], true, "the top is Alice's now");
    }

    #[test]
    fn a_headless_agent_opens_edits_checks_renders_and_saves() {
        // MCP-013 AC: a scripted headless agent opens, edits, checks and saves with no window;
        // rendering works headless too.
        assert_eq!(
            stdio_args(&["--mcp".into(), "--headless".into(), "p.ssch".into()]),
            (true, Some("p.ssch"))
        );
        assert_eq!(
            stdio_args(&["--mcp".into(), "p.ssch".into()]),
            (false, Some("p.ssch"))
        );
        assert_eq!(stdio_args(&["--mcp".into()]), (false, None));
        let tmp = tempfile::tempdir().unwrap();
        let path = {
            let mut s = test_state(tmp.path());
            plant(&mut s, tmp.path());
            s.project.as_ref().unwrap().path.clone()
        };
        // The pipeline's instance: no window, the project opened from the command line.
        let mut s = test_state(tmp.path());
        s.fonts = crate::fonts::FontLibrary::new(Box::new(crate::fonts::testing::TestFonts));
        s.open_project(&path, seized_store::project_file::OpenMode::Default)
            .unwrap();
        let page = s.page_index().unwrap().order()[0].0.to_string();
        let script = [
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": PROTOCOL, "capabilities": {}, "clientInfo": {"name": "ci", "version": "1"}}}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "page.add_text", "arguments": {"page": page, "text": "from CI", "x": 20, "y": 20}}}),
            json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "checks.run", "arguments": {}}}),
            json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "page.render", "arguments": {"page": page, "width": 300}}}),
        ]
        .iter()
        .map(J::to_string)
        .collect::<Vec<_>>()
        .join("\n");
        let mut out = Vec::new();
        serve_stdio(&mut s, script.as_bytes(), &mut out).unwrap();
        let answers: Vec<J> = String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(answers.len(), 4, "{answers:?}");
        for a in &answers[1..] {
            assert_eq!(a["result"]["isError"], false, "{a}");
        }
        assert!(answers[2]["result"]["structuredContent"]["errors"].is_number());
        assert_eq!(answers[3]["result"]["content"][0]["type"], "image");
        drop(s);
        // Saved: another instance opening the project finds the text.
        let mut again = test_state(tmp.path());
        again
            .open_project(&path, seized_store::project_file::OpenMode::Default)
            .unwrap();
        let found = again.query_objects(&json!({"text": "from CI"})).unwrap();
        assert_eq!(found["total"], 1, "{found}");
    }

    #[test]
    fn tokens_are_named_and_unique() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let a = s.new_mcp_token("a").unwrap();
        assert_eq!(a.len(), 64);
        assert!(s.new_mcp_token("a").is_err());
        assert!(s.new_mcp_token("two words").is_err());
        s.new_mcp_token("b").unwrap();
        assert_eq!(tokens(&s.settings.text(TOKENS_SETTING)).len(), 2);
    }
}
