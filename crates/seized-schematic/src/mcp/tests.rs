//! Tests of the MCP server: its messages, tools, permissions and transactions.

use super::*;
use crate::actions::tests::test_state;
use crate::mcp_offer::offered_to_agents;
use crate::mcp_stdio::{announcements, bridge, discovered, serve_text, stdio_args};
use crate::mcp_tools::action_tool;
use seized_core::value::Value;

mod fixes;
mod model;
mod progress;
mod review;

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
    let port = discovered(&announcements(s.remote_dir.as_deref().unwrap()))
        .map(|i| i.port)
        .expect("announced for the stdio bridge");
    assert!(s.mcp_status().unwrap().contains(&port.to_string()));
    s.settings.set(ENABLED_SETTING, Value::Bool(false)).unwrap();
    s.poll_mcp();
    assert!(
        s.mcp.is_none() && discovered(&announcements(s.remote_dir.as_deref().unwrap())).is_none()
    );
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
    let lines = serve_text(&mut s, &input);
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
    let answer = serve_text(&mut s, &batch.to_string()).remove(0);
    assert_eq!(answer["result"]["structuredContent"]["calls"], 2);
    assert_eq!(texts_on(&s, page), 2);
    // A line that is no JSON is a parse error.
    let answer = serve_text(&mut s, "{nope").remove(0);
    assert_eq!(answer["error"]["code"], -32700);
}

/// The real listener and the stdio bridge over loopback sockets.
#[test]
fn loopback_http_and_the_stdio_bridge() {
    let tmp = tempfile::tempdir().unwrap();
    let mut s = test_state(tmp.path());
    plant(&mut s, tmp.path());
    s.settings.set(ENABLED_SETTING, Value::Bool(true)).unwrap();
    s.poll_mcp();
    let instance = discovered(&announcements(s.remote_dir.as_deref().unwrap())).unwrap();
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
        bridge(&instance, std::io::Cursor::new(input), &mut out).unwrap();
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
    s.poll_mcp();
    assert!(!s.mcp_status().unwrap().contains("stdio"), "it has left");
    // MCP-009: a session's event stream carries the notification of a change.
    let instance = discovered(&announcements(s.remote_dir.as_deref().unwrap())).unwrap();
    let page = s.page_index().unwrap().order()[0];
    let (ready_tx, ready) = std::sync::mpsc::channel();
    let client = std::thread::spawn(move || {
        use std::io::{BufRead, BufReader, Write};
        let init = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": PROTOCOL, "capabilities": {}, "clientInfo": {"name": "sse", "version": "1"}}});
        let (_, id, _) = instance.post(None, &init.to_string()).unwrap();
        let id = id.unwrap();
        let sub = json!({"jsonrpc": "2.0", "id": 2, "method": "resources/subscribe", "params": {"uri": format!("seized://page/{}", page.0)}});
        instance.post(Some(&id), &sub.to_string()).unwrap();
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", instance.port)).unwrap();
        write!(
            stream,
            "GET /mcp HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {}\r\nMcp-Session-Id: {id}\r\nAccept: text/event-stream\r\n\r\n",
            instance.token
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
    assert!(text.starts_with("at,session,client,tool,arguments,outcome,message,ms,undo_step\n"));
    let deleted = s.audit_entries().pop().unwrap();
    assert_eq!(deleted["session"], writer.as_str());
    assert_eq!(
        deleted["undo_step"],
        s.session().unwrap().history.top_seq(),
        "the log leads to the step in the undo list"
    );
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
    // Calls of other agents meanwhile wait for its end; reading goes on.
    let reader = session(&mut s, "R");
    let waits = s.handle_mcp_http(&request(
        Some("R"),
        Some(&reader),
        tool("project.tree", json!({})),
    ));
    assert_eq!(waits.status, 0, "not answered yet");
    let ping = json!({"jsonrpc": "2.0", "id": 8, "method": "ping"});
    assert_eq!(
        s.handle_mcp_http(&request(Some("R"), Some(&reader), ping))
            .status,
        200
    );
    assert!(s.run_queued().is_empty(), "not while the batch runs");
    for k in 1..=3 {
        assert!(s.step_mcp());
        assert_eq!(texts_on(&s, page), k, "frame {k} shows the element at once");
    }
    assert!(!s.step_mcp(), "ended");
    let answer = finished(&s);
    assert_eq!(answer["result"]["structuredContent"]["calls"], 3);
    let turn = s.run_queued();
    assert_eq!(turn.len(), 1);
    assert_eq!(
        body(&turn[0])["result"]["structuredContent"]["project"],
        "Plant"
    );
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
    let cancel =
        json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": 9}});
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
    if props.contains_key(crate::mcp_edit::DRY_RUN) != (crate::mcp_offer::effect(d) == Effect::Edit)
    {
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
    let bad = seized_core::action::ActionDef::new("test.bad", "Bad", "A test").params(UNDESCRIBED);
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
    s.take_notifications(&writer);
    s.publish_mcp_changes();
    assert!(s.take_notifications(&writer).is_empty());
    s.load_script(&script, false).unwrap();
    s.publish_mcp_changes();
    let told = s.take_notifications(&writer);
    assert_eq!(told.len(), 1);
    assert_eq!(told[0]["method"], "notifications/tools/list_changed");
    assert!(
        list(&mut s).contains(&"AgentEcho".to_string()),
        "the same session sees it"
    );
    // ADR-0298: a script's action may do anything, so it needs the external profile.
    let echo = tool("AgentEcho", json!({"text": "hi"}));
    let r = body(&s.handle_mcp_http(&request(Some("W"), Some(&writer), echo.clone())));
    assert_eq!(r["result"]["structuredContent"]["needs"], "external");
    s.settings
        .set(
            TOKENS_SETTING,
            Value::Text("writer W edit\ntrusted T external\n".into()),
        )
        .unwrap();
    s.poll_mcp();
    let trusted = session(&mut s, "T");
    let r = body(&s.handle_mcp_http(&request(Some("T"), Some(&trusted), echo)));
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
    let o = read(
        &mut s,
        &reader,
        &format!("seized://project/object/{}", page.0),
    );
    let grid = o["properties"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["key"] == "grid")
        .unwrap();
    assert!(grid["value"]["unit"].is_string(), "{grid}");
    assert!(grid["value"]["value"].is_number(), "{grid}");
    let t = read(
        &mut s,
        &reader,
        &format!("seized://project/object/{}", texts[7].0),
    );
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
        4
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
    let selected = s.selected_page;
    let dry = json!({"calls": valid, "dry_run": true});
    assert_eq!(call(&mut s, dry).status, 0, "running, too");
    while s.step_mcp() {}
    let r = finished(&s);
    assert_eq!(s.selected_page, selected, "the user's selection stays");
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
        body(&s.handle_mcp_http(&request(Some(token), Some(session), tool(name, args))))["result"]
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
    let set = json!({"id": page.0.to_string(), "key": "grid", "value": "2 mm", "dry_run": true});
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
    s.reject_steps(&[rows[2].seq]).unwrap();
    s.reject_steps(&[rows[6].seq]).unwrap();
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
    // Against the checkpoint: exactly the eight texts created, none changed or deleted.
    let d = s.checkpoint_diff("writer", "before-motor").unwrap();
    assert_eq!(d["diff"]["created"].as_array().unwrap().len(), 8);
    // The page may be, by its modification date.
    let changed = d["diff"]["changed"].as_array().unwrap();
    assert!(changed.iter().all(|o| o["class"] == "page"), "{d}");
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
    // A later step changed the text; that one alone can go.
    let r = call(
        &mut s,
        "object.set_property",
        json!({"id": id, "key": seized_core::text::CONTENT_KEY, "value": "changed"}),
    );
    assert_eq!(r["isError"], false, "{r}");
    s.open_review("writer", "cp").unwrap();
    let later = s.review_rows().pop().unwrap();
    assert!(later.label.ends_with("object.set_property"));
    s.reject_steps(&[later.seq]).unwrap();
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
    // Undone past the checkpoint, its copy still says what differs: the page undone too.
    s.undo(10).unwrap();
    let r = call(&mut s, "checkpoint.diff", json!({"name": "cp"}));
    assert_eq!(r["structuredContent"]["diff"]["created"], json!([]), "{r}");
    let deleted = r["structuredContent"]["diff"]["deleted"]
        .as_array()
        .unwrap();
    assert_eq!(deleted.len(), 1, "{r}");
    assert_eq!(deleted[0]["class"], "page", "{r}");
}

#[test]
fn an_agent_picks_texts_graphics_and_connections_from_the_image() {
    // MCP-006: everything on the page can be numbered, each with its exact box.
    let tmp = tempfile::tempdir().unwrap();
    let mut s = test_state(tmp.path());
    s.fonts = crate::fonts::FontLibrary::new(Box::new(crate::fonts::testing::TestFonts));
    let (page, _) = two_clients(&mut s, tmp.path(), 0);
    let writer = session(&mut s, "W");
    let call = |s: &mut AppState, name: &str, args: J| {
        body(&s.handle_mcp_http(&request(Some("W"), Some(&writer), tool(name, args))))
    };
    let p = page.0.to_string();
    for (n, y) in [("Q1", 200), ("K1", 140)] {
        let r = call(
            &mut s,
            "symbol.place",
            json!({"page": p, "library": "IEC_Symbol",
            "number": 1, "x": 80, "y": y, "device_identifier": n}),
        );
        assert_eq!(r["result"]["isError"], false, "{r}");
    }
    call(
        &mut s,
        "page.add_text",
        json!({"page": p, "x": 200, "y": 100, "text": "Pump"}),
    );
    let (line, change) = seized_core::graphics::new_element(
        page,
        seized_geom::Shape::Line {
            a: seized_geom::Point::new(200.0, 60.0),
            b: seized_geom::Point::new(260.0, 60.0),
        },
    );
    s.commit_on_page(page, "Line".into(), vec![change]).unwrap();
    call(&mut s, "connections.update", json!({}));
    let all = json!(["devices", "texts", "graphics", "connections"]);
    let (img, m) = image_answer(&call(
        &mut s,
        "page.render",
        json!({"page": p, "width": 1600, "identifiers": all}),
    ));
    if let Some(dir) = std::env::var_os("SEIZED_LOOK") {
        img.save(std::path::Path::new(&dir).join("page.png"))
            .unwrap();
    }
    let list = |k: &str| m[k].as_array().unwrap().clone();
    assert_eq!(list("devices").len(), 2, "{m}");
    // The text's box is around its letters, not a guess from their number.
    let texts = list("texts");
    assert_eq!((texts.len(), &texts[0]["text"]), (1, &json!("Pump")), "{m}");
    let b = |d: &J, i: usize| d["box_mm"][i].as_f64().unwrap();
    assert!((b(&texts[0], 0) - 200.0).abs() < 1.0, "{texts:?}");
    let width = b(&texts[0], 2) - b(&texts[0], 0);
    assert!((3.0..15.0).contains(&width), "{texts:?}");
    let graphics = list("graphics");
    assert_eq!(graphics.len(), 1, "{m}");
    assert_eq!(graphics[0]["id"], line.0.to_string());
    assert!((b(&graphics[0], 0) - 200.0).abs() < 0.5 && (b(&graphics[0], 2) - 260.0).abs() < 0.5);
    // The connection between the two devices, numbered at the middle of its line.
    let connections = list("connections");
    assert_eq!(connections.len(), 1, "{m}");
    let ends = connections[0].to_string();
    assert!(ends.contains("-Q1") && ends.contains("-K1"), "{ends}");
    let at = |i: usize| connections[0]["at_px"][i].as_f64().unwrap() as u32;
    let near = (at(0)..at(0) + 14)
        .flat_map(|x| (at(1) - 6..at(1) + 6).map(move |y| (x, y)))
        .any(|(x, y)| img.get_pixel(x, y).0 == [200, 0, 160, 255]);
    assert!(near, "the number stands beside the line");
    // One number each, counted through all kinds.
    let mut numbers: Vec<u64> = ["devices", "texts", "graphics", "connections"]
        .iter()
        .flat_map(|k| list(k))
        .map(|d| d["n"].as_u64().unwrap())
        .collect();
    numbers.sort_unstable();
    assert_eq!(numbers, [1, 2, 3, 4, 5]);
    // Nothing asked for, nothing drawn over the page.
    let (plain, m) = image_answer(&call(
        &mut s,
        "page.render",
        json!({"page": p, "width": 1600, "identifiers": []}),
    ));
    assert!(m.get("devices").is_none());
    assert!(!plain.pixels().any(|c| c.0 == [200, 0, 160, 255]));
}

#[test]
fn an_agent_sees_a_layout_space_while_the_user_sees_their_own() {
    // MCP-006: a 3D view from a viewpoint, its items numbered.
    let tmp = tempfile::tempdir().unwrap();
    let (mut s, _, _) = crate::routing3d_ui::routing_tests::wired(tmp.path());
    let space = s.view3d.layout_space.unwrap();
    s.sync_view3d();
    let (scene, view) = (s.view3d.scene.clone(), s.view3d.camera.view);
    let mut render = |args: J| {
        let mut a = json!({"space": space.0.to_string(), "width": 600, "height": 500});
        a.as_object_mut()
            .unwrap()
            .extend(args.as_object().unwrap().clone());
        let r = crate::mcp_view3d::render(&mut s, &a)?;
        let png = seized_core::base64::decode(r[crate::mcp_view::IMAGE].as_str().unwrap()).unwrap();
        Ok::<_, String>((image::load_from_memory(&png).unwrap().to_rgba8(), r))
    };
    let (front, m) = render(json!({"viewpoint": "front"})).unwrap();
    if let Some(dir) = std::env::var_os("SEIZED_LOOK") {
        let (sw, _) = render(json!({})).unwrap();
        sw.save(std::path::Path::new(&dir).join("3d.png")).unwrap();
    }
    assert_eq!((front.width(), front.height()), (600, 500));
    let items = m["items"].as_array().unwrap().clone();
    assert!(items.len() >= 3, "the panel and its devices: {m}");
    // What is told is in the picture, and a device is smaller than its panel.
    let size = |d: &J| {
        let b: Vec<f64> = (0..4).map(|i| d["box_px"][i].as_f64().unwrap()).collect();
        assert!(
            b[0] >= 0.0 && b[1] >= 0.0 && b[2] <= 600.0 && b[3] <= 500.0,
            "{d}"
        );
        (b[2] - b[0]) * (b[3] - b[1])
    };
    let device = items
        .iter()
        .find(|d| d["device_tag"].as_str().is_some_and(|t| !t.is_empty()))
        .unwrap();
    let largest = items.iter().map(size).fold(0.0, f64::max);
    assert!(size(device) < largest, "{m}");
    // Fitted to one device it is larger; from the top it looks different.
    let (_, near) = render(json!({"viewpoint": "front", "ids": [device["id"]]})).unwrap();
    assert!(near["px_per_mm"].as_f64().unwrap() > 2.0 * m["px_per_mm"].as_f64().unwrap());
    let (top, _) = render(json!({"viewpoint": "top"})).unwrap();
    assert_ne!(top.as_raw(), front.as_raw());
    let e = render(json!({"space": "Nowhere"})).unwrap_err();
    assert!(e.contains("there are:"), "{e}");
    // The user's view is as it was.
    assert_eq!(s.view3d.layout_space, Some(space));
    assert_eq!(s.view3d.camera.view, view);
    assert!(std::sync::Arc::ptr_eq(&s.view3d.scene, &scene));
}

#[test]
fn an_agent_sees_a_form_page_as_the_editor_shows_it() {
    // MCP-006: a form page as an image, through the server ("config.render_form").
    let tmp = tempfile::tempdir().unwrap();
    let mut s = test_state(tmp.path());
    let m1 = crate::config_form_ui::tests::model(&mut s, tmp.path());
    s.settings.set(ENABLED_SETTING, Value::Bool(true)).unwrap();
    s.settings
        .set(TOKENS_SETTING, Value::Text("reader R read\n".into()))
        .unwrap();
    s.poll_mcp();
    let reader = session(&mut s, "R");
    let render = |s: &mut AppState, args: J| {
        body(&s.handle_mcp_http(&request(
            Some("R"),
            Some(&reader),
            tool("config.render_form", args),
        )))
    };
    let r = render(&mut s, json!({"component": m1.0.to_string(), "width": 600}));
    let (first, m) = image_answer(&r);
    assert_eq!(m["page"], "main");
    assert_eq!(m["pages"], json!(["main", "hidden"]));
    assert_eq!(first.width(), 600);
    assert!(
        first.height() < 600,
        "it ends with the page: {}",
        first.height()
    );
    if let Some(dir) = std::env::var_os("SEIZED_LOOK") {
        first
            .save(std::path::Path::new(&dir).join("form.png"))
            .unwrap();
    }
    let colours: std::collections::BTreeSet<[u8; 4]> = first.pixels().map(|p| p.0).collect();
    assert!(
        colours.len() > 20,
        "letters have soft edges: {}",
        colours.len()
    );
    // A value changed shows, and rendering kept nothing of its own.
    let forms = s.config_workbench.as_ref().unwrap().forms.kept.clone();
    s.write_form_value(m1, "Place", "A much longer place name")
        .unwrap();
    let (second, _) = image_answer(&render(
        &mut s,
        json!({"component": m1.0.to_string(), "width": 600}),
    ));
    assert_ne!(second.as_raw(), first.as_raw());
    assert_eq!(s.config_workbench.as_ref().unwrap().forms.kept, forms);
    let r = render(
        &mut s,
        json!({"component": m1.0.to_string(), "page": "nope"}),
    );
    assert!(r.to_string().contains("it has: main, hidden"), "{r}");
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
    let render =
        |s: &mut AppState| image_answer(&call(s, "page.render", json!({"page": p, "width": 1200})));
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
    // The view goes to the device, with some of the page around it, or to a region.
    let (on, a, b) = s.zoom_request.take().unwrap();
    let mm = |d: &J, i: usize| d["box_mm"][i].as_f64().unwrap();
    assert_eq!(on, page);
    assert!(a.x < mm(&moved, 0) && b.x > mm(&moved, 2), "{moved}: {a:?}");
    assert!(b.x - a.x < 200.0, "not the whole page: {a:?} {b:?}");
    let r = call(
        &mut s,
        "view.show",
        json!({"page": p, "region": {"x": 10, "y": 20, "width": 30, "height": 40}}),
    );
    assert_eq!(
        r["result"]["structuredContent"]["zoomed_to_mm"],
        json!([10.0, 20.0, 40.0, 60.0])
    );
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
        assert!(m["advice"].as_str().unwrap().contains("another device tag"));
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
    let out = serve_text(&mut s, &lines);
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
    // Building a form names the class and the tools for it; every tool a prompt names exists.
    let form = rpc(
        &mut s,
        "prompts/get",
        json!({"name": "configurator_form", "arguments": {"class": "Feeders.Dol"}}),
    );
    let form = form["result"]["messages"][0]["content"]["text"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(form.contains("Feeders.Dol"), "{form}");
    let named: Vec<&str> = crate::mcp_tools::curated()
        .map(|t| t.name)
        .filter(|t| form.contains(t))
        .collect();
    let want = [
        "config.render_form",
        "config.instantiate",
        "config.validate",
        "config.form_ui",
        "config.set_form_ui",
    ];
    assert!(want.iter().all(|t| named.contains(t)), "{named:?}");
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
    let cancel =
        json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": 21}});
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
        body(&s.handle_mcp_http(&request(Some(token), Some(session), tool(name, args))))["result"]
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
    let answers = serve_text(&mut s, &script);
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
    assert_eq!(s.settings.text(TOKENS_SETTING).lines().count(), 2);
}

#[test]
fn a_deletion_is_told_to_those_who_watch_that_page_only() {
    // MCP-009: a deleted object no longer says where it was, but the server remembers.
    let tmp = tempfile::tempdir().unwrap();
    let mut s = test_state(tmp.path());
    let (page, texts) = two_clients(&mut s, tmp.path(), 2);
    let other = s
        .create_page("2", seized_core::PageType::SchematicMultiLine, "", "", "")
        .unwrap();
    let watcher = session(&mut s, "R");
    let uri = |p: seized_core::object::ObjectId| format!("seized://page/{}", p.0);
    s.subscribe(&watcher, &uri(page)).unwrap();
    s.subscribe(&watcher, &uri(other)).unwrap();
    s.take_notifications(&watcher);
    for t in texts {
        let del = seized_core::command::Change::Remove(t);
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("user", vec![del])
            .unwrap();
        s.publish_mcp_changes();
        let told = s.take_notifications(&watcher);
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!(told[0]["params"]["uri"], uri(page));
    }
}

/// An input whose lines are sent while the bridge reads them.
struct Typed(std::sync::mpsc::Receiver<String>, Vec<u8>);

impl std::io::Read for Typed {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.1.is_empty() {
            match self.0.recv() {
                Ok(l) => self.1 = format!("{l}\n").into_bytes(),
                Err(_) => return Ok(0),
            }
        }
        let n = buf.len().min(self.1.len());
        buf[..n].copy_from_slice(&self.1[..n]);
        self.1.drain(..n);
        Ok(n)
    }
}

/// An output whose lines a test reads as they come.
struct Heard(std::sync::mpsc::Sender<J>, Vec<u8>);

impl Write for Heard {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.1.extend_from_slice(buf);
        while let Some(end) = self.1.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.1.drain(..=end).collect();
            let _ = self.0.send(serde_json::from_slice(&line).unwrap());
        }
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn the_bridge_passes_on_notifications_and_cancellations() {
    // MCP-009 and MCP-012 through `--mcp` attached to the running instance (ADR-0298).
    let tmp = tempfile::tempdir().unwrap();
    let mut s = test_state(tmp.path());
    plant(&mut s, tmp.path());
    let page = s.page_index().unwrap().order()[0];
    s.settings.set(ENABLED_SETTING, Value::Bool(true)).unwrap();
    s.poll_mcp();
    let instance = discovered(&announcements(s.remote_dir.as_deref().unwrap())).unwrap();
    let (type_, typed) = std::sync::mpsc::channel();
    let (hear, heard) = std::sync::mpsc::channel();
    let client = std::thread::spawn(move || {
        let input = std::io::BufReader::new(Typed(typed, Vec::new()));
        bridge(&instance, input, Heard(hear, Vec::new())).unwrap();
    });
    // Runs frames until the client hears something.
    let next = |s: &mut AppState| {
        let until = std::time::Instant::now() + Duration::from_secs(20);
        loop {
            s.poll_mcp();
            if let Ok(m) = heard.try_recv() {
                return m;
            }
            assert!(std::time::Instant::now() < until, "nothing came");
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    let say = |m: J| type_.send(m.to_string()).unwrap();
    say(
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": PROTOCOL, "capabilities": {}, "clientInfo": {"name": "bridge", "version": "1"}}}),
    );
    assert_eq!(next(&mut s)["id"], 1);
    let uri = format!("seized://page/{}", page.0);
    say(
        json!({"jsonrpc": "2.0", "id": 2, "method": "resources/subscribe", "params": {"uri": uri}}),
    );
    assert_eq!(next(&mut s)["id"], 2);
    let (_, c) = seized_core::text::new_text(page, seized_geom::pt(5.0, 5.0), []);
    s.project
        .as_mut()
        .unwrap()
        .session
        .commit("user", vec![c])
        .unwrap();
    let told = next(&mut s);
    assert_eq!(told["method"], "notifications/resources/updated");
    assert_eq!(told["params"]["uri"], uri);
    // A cancellation overtakes the request it is about: the progress of its first steps says
    // that it runs, and it never reaches its end.
    say(
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "batch",
        "arguments": {"calls": vec![json!({"name": "project.tree"}); 5000]}, "_meta": {"progressToken": "p"}}}),
    );
    assert_eq!(next(&mut s)["method"], "notifications/progress");
    say(json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": 3}}));
    let answer = loop {
        let m = next(&mut s);
        if m["id"] == 3 {
            break m;
        }
    };
    assert_eq!(answer["result"]["structuredContent"]["error"], "cancelled");
    drop(type_);
    while !client.is_finished() {
        s.poll_mcp();
        std::thread::sleep(Duration::from_millis(2));
    }
    client.join().unwrap();
    s.poll_mcp();
    assert!(
        s.mcp.as_ref().unwrap().sessions.is_empty(),
        "the bridge ends its session"
    );
}

#[test]
fn numbers_are_compared_with_units_and_a_dry_run_leaves_nothing_behind() {
    // MCP-004: a comparison reads its operand as the property grid does; MCP-005: a value
    // with its unit apart, and a dry run that keeps the user's recent symbols and selection.
    let tmp = tempfile::tempdir().unwrap();
    let mut s = test_state(tmp.path());
    let (page, _) = two_clients(&mut s, tmp.path(), 0);
    let writer = session(&mut s, "W");
    let p = page.0.to_string();
    let call = |s: &mut AppState, name: &str, args: J| {
        let r = body(&s.handle_mcp_http(&request(Some("W"), Some(&writer), tool(name, args))));
        r["result"]["structuredContent"].clone()
    };
    let set = json!({"id": p, "key": "grid", "value": 0.8, "unit": "cm"});
    assert_eq!(call(&mut s, "object.set_property", set)["changed"], 1);
    let count = |s: &mut AppState, op: &str, v: J| {
        let mut w = json!({"key": "grid"});
        w[op] = v;
        call(s, "objects.query", json!({"class": "page", "where": [w]}))
    };
    for (op, v, n) in [
        ("at_least", json!("8 mm"), 1),
        ("greater_than", json!("8 mm"), 0),
        ("less_than", json!("1 cm"), 1),
        ("at_most", json!(4), 0),
    ] {
        assert_eq!(count(&mut s, op, v.clone())["total"], n, "{op} {v}");
    }
    // What cannot be compared is said, not answered with an empty list.
    let e = count(&mut s, "at_least", json!("wide"));
    assert_eq!(e["error"], "failed", "{e}");
    let unit = json!({"id": p, "key": "page_description", "value": "x", "unit": "mm"});
    let e = call(&mut s, "object.set_property", unit);
    assert!(
        e["message"].as_str().unwrap().contains("has no unit"),
        "{e}"
    );

    let recent = s.settings.text(crate::insert_center::RECENT_SETTING);
    let selected = s.selected_page;
    let place = json!({"page": p, "library": "IEC_Symbol", "number": 17, "x": 80, "y": 184,
        "dry_run": true});
    let d = call(&mut s, "symbol.place", place);
    assert_eq!(d["dry_run"], true, "{d}");
    assert_eq!(
        s.settings.text(crate::insert_center::RECENT_SETTING),
        recent
    );
    assert_eq!(s.selected_page, selected);
}
