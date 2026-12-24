//! MCP over standard input and output (MCP-001, ADR-0194): `seized-schematic --mcp` answers
//! an agent's messages line by line, either as a bridge to the instance the user has open or
//! as a headless instance of its own. Both pass on what the server says unasked: progress,
//! updates of subscribed resources, and a headless instance's questions (ADR-0298).

use std::cell::RefCell;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

use seized_remote::registry;
use serde_json::{Value as J, json};

use crate::mcp::{Caller, Reply, STDIO_SESSION, error};
use crate::mcp_progress::{CANCELLED, Pipe};
use crate::state::AppState;

/// The folder below remote control's in which a running MCP server announces itself.
const ANNOUNCED: &str = "agents";

/// Where the MCP servers of this user's instances announce themselves (ADR-0298): beside
/// those of remote control, in the user's own data folder.
pub fn announcements(remote: &Path) -> PathBuf {
    remote.join(ANNOUNCED)
}

/// The running instance's server announced in `dir`: its port and the bridge's token. Of
/// several the one started last that still takes connections.
pub(crate) fn discovered(dir: &Path) -> Option<Instance> {
    let mut servers = registry::announced(dir);
    servers.sort_by_key(|s| {
        std::cmp::Reverse(
            std::fs::metadata(registry::server_file(dir, s.port))
                .and_then(|m| m.modified())
                .ok(),
        )
    });
    servers
        .into_iter()
        .find(|s| std::net::TcpStream::connect(("127.0.0.1", s.port)).is_ok())
        .map(|s| Instance {
            port: s.port,
            token: s.token,
        })
}

/// What `--mcp` asks for (MCP-013): whether to run headless even when an instance of this
/// user runs (`--headless`, for pipelines), and the project to open.
pub fn stdio_args(args: &[String]) -> (bool, Option<&str>) {
    let rest: Vec<&str> = args.iter().skip(1).map(String::as_str).collect();
    let headless = rest.contains(&"--headless");
    let project = rest.into_iter().find(|a| *a != "--headless");
    (headless, project)
}

/// Whether the client answers questions put to its user: the `elicitation` capability of its
/// `initialize`.
fn elicits(msg: &J) -> Option<bool> {
    (msg["method"] == "initialize")
        .then(|| msg.pointer("/params/capabilities/elicitation").is_some())
}

/// The lines of `input`, read by a thread of their own: a cancellation is seen while the call
/// it names still runs (MCP-012). The thread ends with the input.
pub fn lines_of(input: impl BufRead + Send + 'static) -> mpsc::Receiver<std::io::Result<String>> {
    let (send, lines) = mpsc::channel();
    std::thread::spawn(move || {
        for line in input.lines() {
            if send.send(line).is_err() {
                break;
            }
        }
    });
    lines
}

/// Asks the client's user `question` about its request `call` (`elicitation/create`) and waits
/// for the answer: whether they accept. What the client sends meanwhile is answered later, but
/// cancelling the request declines.
fn elicit(pipe: &mut Pipe, question: &str, call: &J) -> std::io::Result<bool> {
    // Request ids are the client's own, so the question's cannot be mistaken for another's.
    let id = format!("ask-{}", call["id"].to_string().trim_matches('"'));
    let ask = json!({"jsonrpc": "2.0", "id": id, "method": "elicitation/create", "params": {
        "message": question,
        "requestedSchema": {
            "type": "object",
            "properties": {"allow": {"type": "boolean", "title": "Allow", "description": question}},
            "required": ["allow"]
        }
    }});
    pipe.send(&ask)?;
    let mut later = Vec::new();
    let mut allowed = false;
    while let Ok(line) = pipe.input.recv() {
        let line = line?;
        let msg: J = serde_json::from_str(&line).unwrap_or_default();
        if msg["id"] == id.as_str() && msg.get("method").is_none() {
            let r = &msg["result"];
            allowed = r["action"] == "accept" && r["content"]["allow"] == true;
            break;
        }
        if msg["method"] == "notifications/cancelled" && msg["params"]["requestId"] == call["id"] {
            break;
        }
        later.push(line);
    }
    pipe.back.extend(later);
    Ok(allowed)
}

/// What a stdio client that sends all of `text` at once is answered.
#[cfg(test)]
pub(crate) fn serve_text(state: &mut AppState, text: &str) -> Vec<J> {
    /// The answers, kept after the server is done with them.
    #[derive(Clone, Default)]
    struct Out(Rc<RefCell<Vec<u8>>>);
    impl Write for Out {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.borrow_mut().write(b)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let (send, lines) = mpsc::channel();
    for l in text.lines() {
        send.send(Ok(l.to_string())).unwrap();
    }
    drop(send);
    let out = Out::default();
    serve_stdio(state, lines, Box::new(out.clone())).unwrap();
    String::from_utf8(out.0.take())
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

/// Answers the stdio transport in-process (a headless instance): one message per line of
/// `input`, one answer per line on `output`, until the input ends.
pub fn serve_stdio(
    state: &mut AppState,
    input: mpsc::Receiver<std::io::Result<String>>,
    output: Box<dyn Write>,
) -> std::io::Result<()> {
    let pipe = Rc::new(RefCell::new(Pipe {
        input,
        back: VecDeque::new(),
        output,
    }));
    state.mcp_pipe = Some(pipe.clone());
    let r = serve(state, &pipe);
    state.mcp_pipe = None;
    r
}

fn serve(state: &mut AppState, pipe: &RefCell<Pipe>) -> std::io::Result<()> {
    loop {
        let Some(line) = pipe.borrow_mut().next() else {
            return Ok(());
        };
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let msg = serde_json::from_str::<J>(&line);
        if let Some(yes) = msg.as_ref().ok().and_then(elicits) {
            state.mcp_stdio_elicits = yes;
        }
        // ADR-0197: a headless instance has nobody at the window. ADR-0298: the client may be
        // able to ask its own user.
        let caller = Caller {
            client: "stdio".into(),
            session: STDIO_SESSION.into(),
            profile: state.stdio_profile(),
            can_ask: state.mcp_stdio_elicits,
        };
        let answer = match msg {
            Ok(msg) => {
                let mut reply = state.mcp_message(&caller, &msg);
                if let Reply::Ask(held) = reply {
                    let allow = elicit(&mut pipe.borrow_mut(), &held.question, &msg)?;
                    reply = state.answer_held(&held, allow);
                }
                match reply {
                    Reply::Answer(a) => Some(a),
                    // Without frames running work goes to its end at once.
                    Reply::Running => {
                        // ADR-0207: the steps' progress goes out as they run, the answer after.
                        while state.step_mcp() {
                            for n in state.take_notifications(STDIO_SESSION) {
                                pipe.borrow_mut().send(&n)?;
                            }
                            if pipe.borrow_mut().cancelled(&msg["id"]) {
                                state.end_batch(Err(CANCELLED.into()));
                            }
                        }
                        state
                            .mcp_finished
                            .as_ref()
                            .and_then(|r| r.answered.as_ref())
                            .and_then(|r| serde_json::from_slice(&r.body).ok())
                    }
                    Reply::Nothing | Reply::Ask(_) | Reply::Later(_) => None,
                }
            }
            Err(e) => Some(error(&J::Null, -32700, &e.to_string())),
        };
        if let Some(a) = answer {
            pipe.borrow_mut().send(&a)?;
        }
        // MCP-009: what the subscriptions are owed, after the answer.
        state.publish_mcp_changes();
        for n in state.take_notifications(STDIO_SESSION) {
            pipe.borrow_mut().send(&n)?;
        }
    }
}

/// The running instance the bridge talks to.
#[derive(Clone)]
pub(crate) struct Instance {
    pub port: u16,
    pub token: String,
}

impl Instance {
    fn connect(
        &self,
        method: &str,
        session: Option<&str>,
        body: &str,
    ) -> std::io::Result<std::net::TcpStream> {
        let mut s = std::net::TcpStream::connect(("127.0.0.1", self.port))?;
        let mut head = format!(
            "{method} /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\nContent-Length: {}\r\n",
            self.token,
            body.len()
        );
        if let Some(id) = session {
            head.push_str(&format!("Mcp-Session-Id: {id}\r\n"));
        }
        head.push_str("Connection: close\r\n\r\n");
        s.write_all(head.as_bytes())?;
        s.write_all(body.as_bytes())?;
        Ok(s)
    }

    /// Posts message `body`; the status, the session header and the answer.
    pub(crate) fn post(
        &self,
        session: Option<&str>,
        body: &str,
    ) -> std::io::Result<(u16, Option<String>, String)> {
        use std::io::Read;
        let mut raw = String::new();
        self.connect("POST", session, body)?
            .read_to_string(&mut raw)?;
        let (head, answer) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
        let session = head.lines().find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim()
                .eq_ignore_ascii_case("mcp-session-id")
                .then(|| v.trim().to_string())
        });
        Ok((status(head), session, answer.to_string()))
    }

    /// Reads session `session`'s stream of notifications, each given to `each` as it comes,
    /// until the server ends it or `each` says to stop; whether the server had the session.
    pub(crate) fn listen(
        &self,
        session: &str,
        mut each: impl FnMut(String) -> bool,
    ) -> std::io::Result<bool> {
        let mut lines = BufReader::new(self.connect("GET", Some(session), "")?).lines();
        if status(&lines.next().transpose()?.unwrap_or_default()) != 200 {
            return Ok(false);
        }
        for line in lines {
            if let Some(data) = line?.strip_prefix("data: ")
                && !each(data.to_string())
            {
                break;
            }
        }
        Ok(true)
    }
}

fn status(head: &str) -> u16 {
    head.split_whitespace()
        .nth(1)
        .and_then(|c| c.parse().ok())
        .unwrap_or(0)
}

/// What the bridge waits for.
enum Event {
    /// A line of the client.
    Line(std::io::Result<String>),
    /// The client has ended.
    End,
    /// The instance's answer to the message sent last.
    Answer(std::io::Result<(u16, Option<String>, String)>),
    /// A notification from the session's stream.
    Told(String),
}

/// The stdio bridge (ADR-0194, ADR-0298): each line of `input` is posted to the running
/// instance, each answer written as a line, and so is what the instance says on the session's
/// stream. Messages go one after the other, except a cancellation, which overtakes the request
/// it is about.
pub(crate) fn bridge(
    instance: &Instance,
    input: impl BufRead + Send + 'static,
    mut output: impl Write,
) -> std::io::Result<()> {
    let (send, events) = mpsc::channel();
    let lines = send.clone();
    std::thread::spawn(move || {
        for line in input.lines() {
            if lines.send(Event::Line(line)).is_err() {
                return;
            }
        }
        let _ = lines.send(Event::End);
    });
    let mut session: Option<String> = None;
    let mut waiting: VecDeque<String> = VecDeque::new();
    let (mut asked, mut ended) = (false, false);
    loop {
        if !asked {
            if let Some(line) = waiting.pop_front() {
                asked = true;
                let (send, instance, session) = (send.clone(), instance.clone(), session.clone());
                std::thread::spawn(move || {
                    let _ = send.send(Event::Answer(instance.post(session.as_deref(), &line)));
                });
            } else if ended {
                // The user's list of connected agents says who still is.
                // Closed before the instance has read it, the request could be lost.
                if let Some(id) = session
                    && let Ok(mut c) = instance.connect("DELETE", Some(&id), "")
                    && c.set_read_timeout(Some(Duration::from_secs(2))).is_ok()
                {
                    let _ = std::io::copy(&mut c, &mut std::io::sink());
                }
                return Ok(());
            }
        }
        match events.recv().map_err(std::io::Error::other)? {
            Event::End => ended = true,
            Event::Line(line) => {
                let line = line?;
                if line.trim().is_empty() {
                    continue;
                }
                let cancels = asked
                    && serde_json::from_str::<J>(&line)
                        .is_ok_and(|m| m["method"] == "notifications/cancelled");
                if cancels {
                    instance.post(session.as_deref(), &line)?;
                } else {
                    waiting.push_back(line);
                }
            }
            Event::Answer(r) => {
                asked = false;
                let (status, id, answer) = r?;
                if let Some(id) = id.filter(|id| session.as_ref() != Some(id)) {
                    follow(instance.clone(), id.clone(), send.clone());
                    session = Some(id);
                }
                // A notification is accepted without an answer; everything else, errors
                // included, goes back to the client.
                if status != 202 && !(status == 200 && answer.is_empty()) {
                    writeln!(output, "{answer}")?;
                    output.flush()?;
                }
            }
            Event::Told(n) => {
                writeln!(output, "{n}")?;
                output.flush()?;
            }
        }
    }
}

/// Passes on session `session`'s notifications for as long as the instance knows it.
fn follow(instance: Instance, session: String, send: mpsc::Sender<Event>) {
    std::thread::spawn(move || {
        while let Ok(true) = instance.listen(&session, |n| send.send(Event::Told(n)).is_ok()) {
            std::thread::sleep(Duration::from_secs(1));
        }
    });
}
