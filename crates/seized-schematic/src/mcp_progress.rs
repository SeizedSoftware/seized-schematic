//! Long operations told as they run (MCP-012, ADR-0300): generation, reports and exports take
//! a [`Progress`] and report a step after each page, report or file. For an agent's call each
//! step is a progress notification and the place where the agent can cancel; everywhere else
//! it is nothing. A cancelled operation fails like any other and is taken back like it.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::io::Write;
use std::rc::Rc;
use std::sync::mpsc::Receiver;

use serde_json::{Value as J, json};

use crate::listener::{Incoming, Listener};
use crate::mcp::{Caller, STDIO_SESSION};
use crate::state::AppState;

/// What a cancelled call says.
pub const CANCELLED: &str = "cancelled by the agent";

/// A stdio client: its lines, read by a thread so that a cancellation is seen while a call
/// runs, and the way back.
pub(crate) struct Pipe {
    pub input: Receiver<std::io::Result<String>>,
    /// Lines read while something ran, answered next.
    pub back: VecDeque<String>,
    pub output: Box<dyn Write>,
}

impl Pipe {
    /// The next line, waiting for it; none once the input ended.
    pub fn next(&mut self) -> Option<std::io::Result<String>> {
        self.back
            .pop_front()
            .map(Ok)
            .or_else(|| self.input.recv().ok())
    }

    pub fn send(&mut self, msg: &J) -> std::io::Result<()> {
        writeln!(self.output, "{msg}")?;
        self.output.flush()
    }

    /// Whether the client has cancelled request `id`.
    pub fn cancelled(&mut self, id: &J) -> bool {
        // A broken line ends the input; the loop reading it says so.
        while let Ok(Ok(line)) = self.input.try_recv() {
            self.back.push_back(line);
        }
        let at = self
            .back
            .iter()
            .position(|l| serde_json::from_str(l).is_ok_and(|m| cancels(&m, id)));
        at.and_then(|k| self.back.remove(k)).is_some()
    }
}

/// Whether `msg` cancels request `id`.
fn cancels(msg: &J, id: &J) -> bool {
    msg["method"] == "notifications/cancelled" && msg.pointer("/params/requestId") == Some(id)
}

/// Requests that came over HTTP while a call ran, handled once it ended.
pub(crate) type Waiting = Rc<RefCell<VecDeque<Incoming>>>;

/// Where the agent of a running call is.
enum Client {
    Http {
        listener: Rc<Listener>,
        waiting: Waiting,
        session: String,
        /// Its open stream of notifications.
        stream: Option<std::net::TcpStream>,
    },
    Stdio(Rc<RefCell<Pipe>>),
}

impl Client {
    /// Sends notification `n` now, if there is a way.
    fn send(&mut self, n: &J) -> bool {
        match self {
            Client::Http { stream, .. } => stream.as_mut().is_some_and(|s| {
                s.write_all(event(n).as_bytes())
                    .and_then(|()| s.flush())
                    .is_ok()
            }),
            Client::Stdio(pipe) => pipe.borrow_mut().send(n).is_ok(),
        }
    }

    fn cancelled(&mut self, id: &J) -> bool {
        match self {
            Client::Http {
                listener,
                waiting,
                session,
                ..
            } => {
                let mut found = false;
                while let Some(i) = listener.next() {
                    // The session's id is known to its own client only; the request itself is
                    // answered, and its token checked, once the call ended.
                    found |= i.request.as_ref().is_ok_and(|r| {
                        r.header("mcp-session-id") == Some(session.as_str())
                            && serde_json::from_slice(&r.body).is_ok_and(|m| cancels(&m, id))
                    });
                    waiting.borrow_mut().push_back(i);
                }
                found
            }
            Client::Stdio(pipe) => pipe.borrow_mut().cancelled(id),
        }
    }
}

/// `n` as an event of a stream (MCP-009).
pub(crate) fn event(n: &J) -> String {
    format!("event: message\ndata: {n}\n\n")
}

struct Watch {
    /// The call's request.
    id: J,
    token: Option<J>,
    client: Option<Client>,
    done: usize,
    total: usize,
    /// Notifications that had no way out yet.
    unsent: Vec<J>,
    cancelled: bool,
}

/// How far a long operation is, and whether its agent still wants it.
#[derive(Clone, Default)]
pub struct Progress(Option<Rc<RefCell<Watch>>>);

impl Progress {
    /// `steps` more are to come.
    pub fn expect(&self, steps: usize) {
        if let Some(w) = &self.0 {
            w.borrow_mut().total += steps;
        }
    }

    /// One more step is done, `what` of it; an error once the agent has cancelled.
    pub fn step(&self, what: &str) -> Result<(), String> {
        let Some(w) = &self.0 else { return Ok(()) };
        let mut w = w.borrow_mut();
        w.done += 1;
        w.total = w.total.max(w.done);
        if let Some(token) = &w.token {
            let n = json!({"jsonrpc": "2.0", "method": "notifications/progress", "params": {
                "progressToken": token, "progress": w.done, "total": w.total, "message": what,
            }});
            if !w.client.as_mut().is_some_and(|c| c.send(&n)) {
                w.unsent.push(n);
            }
        }
        let id = w.id.clone();
        w.cancelled |= w.client.as_mut().is_some_and(|c| c.cancelled(&id));
        if w.cancelled {
            Err(CANCELLED.into())
        } else {
            Ok(())
        }
    }
}

impl AppState {
    /// Runs `f`, a call of `caller` with request `id`: its long operations report to progress
    /// token `token` and stop when the agent cancels. Answers whether it did.
    pub(crate) fn watched<T>(
        &mut self,
        caller: &Caller,
        id: &J,
        token: Option<J>,
        f: impl FnOnce(&mut AppState) -> T,
    ) -> (T, bool) {
        let client = if caller.session == STDIO_SESSION {
            self.mcp_pipe.clone().map(Client::Stdio)
        } else {
            self.mcp.as_ref().map(|m| m.client(&caller.session)).map(
                |(listener, waiting, stream)| Client::Http {
                    listener,
                    waiting,
                    session: caller.session.clone(),
                    stream,
                },
            )
        };
        let watch = Rc::new(RefCell::new(Watch {
            id: id.clone(),
            token,
            client,
            done: 0,
            total: 0,
            unsent: Vec::new(),
            cancelled: false,
        }));
        let outer = std::mem::replace(&mut self.progress, Progress(Some(watch.clone())));
        let r = f(self);
        self.progress = outer;
        let (unsent, cancelled) = {
            let mut w = watch.borrow_mut();
            (std::mem::take(&mut w.unsent), w.cancelled)
        };
        for n in unsent {
            self.notify(&caller.session, n);
        }
        (r, cancelled)
    }
}
