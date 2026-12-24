//! The MCP conformance suite (MCP-014, ADR-0209): the same protocol checks over Streamable
//! HTTP and stdio, the output schemas checked against real results, and recorded agent
//! sessions replayed headless against golden projects.
//!
//! CI refuses loopback sockets (ADR-0194), so HTTP runs through the request handler in
//! process, its event stream read from the session's queued notifications; stdio runs
//! through the line loop with buffers. The real listener is checked by hand.

use serde_json::{Value as J, json};

use crate::actions::tests::{Checked, test_state};
use crate::mcp::{ENABLED_SETTING, PROTOCOL, STDIO_SESSION, TOKENS_SETTING};
use crate::mcp_stdio::serve_text;
use crate::state::AppState;
use crate::web_config::Request;

/// A way of talking to the server.
trait Transport {
    /// Sends one message (text) and answers what came back, notifications included, with
    /// running work stepped to its end.
    fn send_text(&mut self, s: &mut AppState, text: &str) -> Vec<J>;

    fn send(&mut self, s: &mut AppState, msg: &J) -> Vec<J> {
        self.send_text(s, &msg.to_string())
    }

    /// Starts `msg`, steps its running work `steps` frames, then sends `then`; what came back.
    fn interleave(&mut self, s: &mut AppState, msg: &J, steps: usize, then: &J) -> Vec<J>;

    /// Whether a call that asks the user is held (a person at the window) or refused.
    fn holds(&self) -> bool;

    fn name(&self) -> &'static str;
}

/// Streamable HTTP, in process: POST per message, the session's stream read after each.
struct Http {
    token: &'static str,
    session: Option<String>,
}

impl Http {
    fn request(&self, body: &str) -> Request {
        let mut headers = vec![(
            "authorization".to_string(),
            format!("Bearer {}", self.token),
        )];
        if let Some(s) = &self.session {
            headers.push(("mcp-session-id".into(), s.clone()));
        }
        Request {
            method: "POST".into(),
            path: "/mcp".into(),
            headers,
            body: body.as_bytes().to_vec(),
            ..Request::default()
        }
    }

    fn collect(&mut self, s: &mut AppState, r: &crate::web_config::Response) -> Vec<J> {
        if let Some((_, id)) = r.headers.iter().find(|(k, _)| k == "Mcp-Session-Id") {
            self.session = Some(id.clone());
        }
        let mut out = Vec::new();
        // Status 0: running over frames, or held for the user (answered when the user is).
        if r.status == 0 && s.mcp_running.is_some() {
            while s.step_mcp() {
                out.extend(self.stream(s));
            }
            if let Some(a) = s.mcp_finished.as_ref().and_then(|f| f.answered.as_ref()) {
                out.push(serde_json::from_slice(&a.body).unwrap());
            }
        } else if r.status != 0 && !r.body.is_empty() {
            out.push(serde_json::from_slice(&r.body).unwrap());
        }
        out.extend(self.stream(s));
        out
    }

    /// What the session's event stream carries now.
    fn stream(&self, s: &mut AppState) -> Vec<J> {
        s.publish_mcp_changes();
        self.session
            .as_deref()
            .map(|id| s.take_notifications(id))
            .unwrap_or_default()
    }
}

impl Transport for Http {
    fn send_text(&mut self, s: &mut AppState, text: &str) -> Vec<J> {
        let r = s.handle_mcp_http(&self.request(text));
        self.collect(s, &r)
    }

    fn interleave(&mut self, s: &mut AppState, msg: &J, steps: usize, then: &J) -> Vec<J> {
        let r = s.handle_mcp_http(&self.request(&msg.to_string()));
        assert_eq!(r.status, 0, "running");
        let mut out = Vec::new();
        for _ in 0..steps {
            s.step_mcp();
            out.extend(self.stream(s));
        }
        s.handle_mcp_http(&self.request(&then.to_string()));
        if let Some(a) = s.mcp_finished.as_ref().and_then(|f| f.answered.as_ref()) {
            out.push(serde_json::from_slice(&a.body).unwrap());
        }
        out.extend(self.stream(s));
        out
    }

    fn holds(&self) -> bool {
        true
    }

    fn name(&self) -> &'static str {
        "http"
    }
}

/// stdio, in process: one line in, the lines out.
struct Stdio;

impl Transport for Stdio {
    fn send_text(&mut self, s: &mut AppState, text: &str) -> Vec<J> {
        serve_text(s, text)
    }

    fn interleave(&mut self, s: &mut AppState, msg: &J, _: usize, then: &J) -> Vec<J> {
        serve_text(s, &format!("{msg}\n{then}"))
    }

    fn holds(&self) -> bool {
        false
    }

    fn name(&self) -> &'static str {
        "stdio"
    }
}

fn req(id: u64, method: &str, params: J) -> J {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
}

fn call(id: u64, name: &str, args: J) -> J {
    req(id, "tools/call", json!({"name": name, "arguments": args}))
}

/// The answer to request `id` among `msgs`.
fn answer(msgs: &[J], id: u64) -> J {
    msgs.iter()
        .find(|m| m["id"] == id && m.get("method").is_none())
        .cloned()
        .unwrap_or_else(|| panic!("no answer to {id} in {msgs:?}"))
}

fn notifications<'a>(msgs: &'a [J], method: &str) -> Vec<&'a J> {
    msgs.iter().filter(|m| m["method"] == method).collect()
}

/// A project Plant with one page, the server on with an `external` token, for `transport`.
fn server(dir: &std::path::Path) -> (Checked, seized_core::object::ObjectId) {
    let mut s = test_state(dir);
    s.create_project(dir, "Plant").unwrap();
    let st = s.structure_of(None);
    let n = s.suggest_page_name(&st);
    let page = s
        .create_page_in(&n, seized_core::PageType::SchematicMultiLine, "", &st)
        .unwrap();
    s.settings
        .set(ENABLED_SETTING, seized_core::value::Value::Bool(true))
        .unwrap();
    s.settings
        .set(
            TOKENS_SETTING,
            seized_core::value::Value::Text("suite S external\n".into()),
        )
        .unwrap();
    s.settings
        .set(
            "user.mcp.stdio_profile",
            seized_core::value::Value::Text("external".into()),
        )
        .unwrap();
    s.poll_mcp();
    (s, page)
}

/// Checks a tool's structured result against its declared output schema: an object with the
/// required properties, each of the declared type (MCP-014).
pub(crate) fn conforms(schema: &J, result: &J) -> Result<(), String> {
    let Some(obj) = result.as_object() else {
        return Err(format!("not an object: {result}"));
    };
    for r in schema["required"].as_array().into_iter().flatten() {
        let k = r.as_str().unwrap_or("");
        if !obj.contains_key(k) {
            return Err(format!("{k} is missing from {result}"));
        }
    }
    for (k, p) in schema["properties"].as_object().into_iter().flatten() {
        let Some(v) = obj.get(k) else { continue };
        let types: Vec<&str> = match &p["type"] {
            J::String(t) => vec![t.as_str()],
            J::Array(a) => a.iter().filter_map(J::as_str).collect(),
            _ => continue,
        };
        let fits = types.iter().any(|t| match *t {
            "string" => v.is_string(),
            "integer" => v.is_i64() || v.is_u64(),
            "number" => v.is_number(),
            "boolean" => v.is_boolean(),
            "array" => v.is_array(),
            "object" => v.is_object(),
            "null" => v.is_null(),
            _ => true,
        });
        if !fits {
            return Err(format!("{k} is not {types:?}: {v}"));
        }
    }
    Ok(())
}

/// The suite: every check over transport `t`.
fn suite(t: &mut dyn Transport) {
    let tmp = tempfile::tempdir().unwrap();
    let (mut s, page) = server(tmp.path());
    let s = &mut s;
    let p = page.0.to_string();
    let who = t.name();

    // Initialisation: our revision, the capabilities, the server; `initialized` gets nothing.
    let init = t.send(
        s,
        &req(
            1,
            "initialize",
            json!({"protocolVersion": "2024-11-05", "capabilities": {"elicitation": {}},
            "clientInfo": {"name": "suite", "version": "1"}}),
        ),
    );
    let r = &answer(&init, 1)["result"];
    assert_eq!(
        r["protocolVersion"], PROTOCOL,
        "{who}: our revision answers an older one"
    );
    assert_eq!(r["capabilities"]["resources"]["subscribe"], true, "{who}");
    assert!(r["capabilities"]["tools"].is_object() && r["capabilities"]["prompts"].is_object());
    assert_eq!(r["serverInfo"]["name"], "seized-schematic");
    assert!(
        t.send(
            s,
            &json!({"jsonrpc": "2.0", "method": "notifications/initialized"})
        )
        .iter()
        .all(|m| m.get("id").is_none()),
        "{who}: a notification has no answer"
    );
    assert_eq!(
        answer(&t.send(s, &req(2, "ping", json!({}))), 2)["result"],
        json!({})
    );

    // JSON-RPC errors: parse, invalid request, unknown method; batches.
    let bad = t.send_text(s, "{");
    assert_eq!(bad[0]["error"]["code"], -32700, "{who}");
    let invalid = t.send(s, &json!({"jsonrpc": "2.0", "id": 3}));
    assert_eq!(answer(&invalid, 3)["error"]["code"], -32600, "{who}");
    let unknown = t.send(s, &req(4, "no/such", json!({})));
    assert_eq!(answer(&unknown, 4)["error"]["code"], -32601, "{who}");
    let batch = t.send(
        s,
        &json!([req(5, "ping", json!({})), req(6, "ping", json!({}))]),
    );
    let answers = batch[0]
        .as_array()
        .unwrap_or_else(|| panic!("{who}: {batch:?}"));
    assert_eq!(answers.len(), 2);

    // Tools: listed with schemas; results conform to their output schemas.
    let list = answer(&t.send(s, &req(7, "tools/list", json!({}))), 7);
    let tools = list["result"]["tools"].as_array().unwrap().clone();
    let mut names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    let n = names.len();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), n, "{who}: tool names are unique");
    for tool in &tools {
        assert_eq!(tool["inputSchema"]["type"], "object", "{tool}");
    }
    let schema =
        |name: &str| tools.iter().find(|x| x["name"] == name).unwrap()["outputSchema"].clone();
    let id = std::cell::Cell::new(100);
    let next = || {
        id.set(id.get() + 1);
        id.get()
    };
    let run = |s: &mut AppState, t: &mut dyn Transport, name: &str, args: J| -> J {
        let id = next();
        let a = answer(&t.send(s, &call(id, name, args)), id);
        let r = &a["result"];
        assert_eq!(r["isError"], false, "{who} {name}: {a}");
        assert!(r["content"].as_array().is_some_and(|c| !c.is_empty()));
        if let Err(e) = conforms(&schema(name), &r["structuredContent"]) {
            panic!("{who} {name}: {e}");
        }
        r["structuredContent"].clone()
    };
    run(s, t, "project.tree", json!({}));
    let placed = run(
        s,
        t,
        "symbol.place",
        json!({"page": p, "library": "IEC_Symbol", "number": 17,
        "x": 80, "y": 180, "device_identifier": "Q1"}),
    );
    let text = run(
        s,
        t,
        "page.add_text",
        json!({"page": p, "text": "x", "x": 10, "y": 10}),
    );
    run(s, t, "objects.query", json!({"class": "text"}));
    run(
        s,
        t,
        "object.set_property",
        json!({"id": p, "key": "grid", "value": "5 mm"}),
    );
    run(
        s,
        t,
        "objects.move",
        json!({"ids": [placed["id"]], "dx": 4, "dy": 0}),
    );
    run(s, t, "objects.delete", json!({"ids": [text["id"]]}));
    let space = s.new_layout_space().unwrap();
    run(
        s,
        t,
        "view.render_3d",
        json!({"space": space.0.to_string(), "width": 200, "height": 150}),
    );
    run(s, t, "checkpoint.set", json!({"name": "suite"}));
    run(s, t, "page.create", json!({"name": "9"}));
    let review = run(s, t, "checkpoint.review", json!({"name": "suite"}));
    assert_eq!(review["steps"][0]["decision"], "pending", "{review}");
    run(s, t, "checkpoint.delete", json!({"name": "suite"}));
    run(s, t, "checks.run", json!({}));
    run(s, t, "changes.since", json!({}));
    run(s, t, "batch", json!({"calls": [{"name": "project.tree"}]}));
    // An action tool answers its calling context.
    let action = tools
        .iter()
        .find(|x| x["name"] == "GetProjectProperty")
        .map(|_| "GetProjectProperty");
    if let Some(a) = action {
        let id = next();
        let r = answer(
            &t.send(
                s,
                &call(id, a, json!({"PropertyId": "project_description"})),
            ),
            id,
        );
        assert!(
            r["result"]["structuredContent"]["context"].is_object(),
            "{who}: {r}"
        );
    }
    // Tool errors: an unknown tool is a protocol error, bad arguments a coded tool error.
    let r = answer(&t.send(s, &call(150, "no.such.tool", json!({}))), 150);
    assert_eq!(r["error"]["code"], -32602, "{who}");
    let r = answer(
        &t.send(s, &call(151, "page.add_text", json!({"page": p}))),
        151,
    );
    assert_eq!(r["result"]["isError"], true);
    assert_eq!(
        r["result"]["structuredContent"]["error"],
        "invalid_arguments"
    );

    // Resources: every listed one reads as JSON under its uri; the templates.
    let list = answer(&t.send(s, &req(8, "resources/list", json!({}))), 8);
    for (k, r) in list["result"]["resources"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
    {
        let uri = r["uri"].as_str().unwrap();
        let id = 200 + k as u64;
        let read = answer(
            &t.send(s, &req(id, "resources/read", json!({"uri": uri}))),
            id,
        );
        let c = &read["result"]["contents"][0];
        assert_eq!(c["uri"], uri, "{who}: {read}");
        assert_eq!(c["mimeType"], "application/json");
        serde_json::from_str::<J>(c["text"].as_str().unwrap()).unwrap();
    }
    let templates = answer(
        &t.send(s, &req(9, "resources/templates/list", json!({}))),
        9,
    );
    assert!(
        !templates["result"]["resourceTemplates"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    // Subscriptions: a change to the page is told; after unsubscribing, it is not.
    let uri = format!("seized://page/{p}");
    t.send(s, &req(10, "resources/subscribe", json!({"uri": uri})));
    let out = t.send(
        s,
        &call(
            11,
            "page.add_text",
            json!({"page": p, "text": "y", "x": 20, "y": 20}),
        ),
    );
    let told = notifications(&out, "notifications/resources/updated");
    assert!(
        told.iter().any(|n| n["params"]["uri"] == uri),
        "{who}: {out:?}"
    );
    t.send(s, &req(12, "resources/unsubscribe", json!({"uri": uri})));
    let out = t.send(
        s,
        &call(
            13,
            "page.add_text",
            json!({"page": p, "text": "z", "x": 30, "y": 20}),
        ),
    );
    assert!(
        notifications(&out, "notifications/resources/updated").is_empty(),
        "{who}"
    );

    // Prompts.
    let list = answer(&t.send(s, &req(14, "prompts/list", json!({}))), 14);
    assert!(!list["result"]["prompts"].as_array().unwrap().is_empty());
    let got = answer(
        &t.send(s, &req(15, "prompts/get", json!({"name": "motor_starter"}))),
        15,
    );
    assert_eq!(got["result"]["messages"][0]["role"], "user");

    // Progress: a batch with a token reports each call, then answers.
    let msg = json!({"jsonrpc": "2.0", "id": 16, "method": "tools/call", "params": {"name": "batch",
        "arguments": {"calls": [{"name": "project.tree"}, {"name": "project.tree"}]},
        "_meta": {"progressToken": "p16"}}});
    let out = t.send(s, &msg);
    let progress = notifications(&out, "notifications/progress");
    assert_eq!(progress.len(), 2, "{who}: {out:?}");
    assert_eq!(progress[1]["params"]["progress"], 2);
    assert_eq!(answer(&out, 16)["result"]["structuredContent"]["calls"], 2);

    // Cancellation: a running request ends between two of its steps.
    let long = json!({"jsonrpc": "2.0", "id": 17, "method": "tools/call", "params": {"name": "checks.run",
        "arguments": {}, "_meta": {"progressToken": "p17"}}});
    let cancel =
        json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": 17}});
    let out = t.interleave(s, &long, 1, &cancel);
    let a = answer(&out, 17);
    assert_eq!(
        a["result"]["structuredContent"]["error"], "cancelled",
        "{who}: {a}"
    );

    // Elicitation: the user at the window is asked (the call is held); without a window the
    // client asks its own user (ADR-0298).
    s.settings
        .set(
            crate::mcp::CONFIRM_DELETE_SETTING,
            seized_core::value::Value::Int(0),
        )
        .unwrap();
    let doomed = run(
        s,
        t,
        "page.add_text",
        json!({"page": p, "text": "w", "x": 40, "y": 20}),
    );
    let out = t.send(
        s,
        &call(18, "objects.delete", json!({"ids": [doomed["id"]]})),
    );
    if t.holds() {
        assert!(
            out.iter().all(|m| m["id"] != 18),
            "{who}: held, not answered: {out:?}"
        );
        let a: J = serde_json::from_slice(&s.answer_mcp(true).unwrap().body).unwrap();
        assert_eq!(a["result"]["isError"], false);
        assert!(
            out.iter().all(|m| m["method"] != "elicitation/create"),
            "{who}: the window asks"
        );
    } else {
        let asked = notifications(&out, "elicitation/create");
        assert_eq!(asked[0]["id"], "ask-18", "{who}: {out:?}");
        assert_eq!(
            asked[0]["params"]["requestedSchema"]["required"],
            json!(["allow"])
        );
        // Without an answer it is refused.
        assert_eq!(
            answer(&out, 18)["result"]["structuredContent"]["error"],
            "refused"
        );
        let accept = json!({"jsonrpc": "2.0", "id": "ask-19",
            "result": {"action": "accept", "content": {"allow": true}}});
        let again = call(19, "objects.delete", json!({"ids": [doomed["id"]]}));
        let ping = req(20, "ping", json!({}));
        let out = t.send_text(s, &format!("{again}\n{ping}\n{accept}"));
        assert_eq!(answer(&out, 19)["result"]["isError"], false, "{who}");
        // What the client sent before it answered is not lost.
        assert_eq!(answer(&out, 20)["result"], json!({}), "{who}");
    }
}

#[test]
fn the_conformance_suite_passes_over_http() {
    // MCP-014 AC, part one.
    suite(&mut Http {
        token: "S",
        session: None,
    });
}

#[test]
fn the_conformance_suite_passes_over_stdio() {
    // MCP-014 AC, part one, the other transport.
    let _ = STDIO_SESSION;
    suite(&mut Stdio);
}

/// Replays recorded session `lines` (one request per line; `$name` strings are replaced by
/// what an earlier line's `bind` took from its answer) through `t`, each result checked
/// against its tool's output schema.
fn replay(t: &mut dyn Transport, s: &mut AppState, lines: &str) -> Vec<J> {
    let mut bound: std::collections::BTreeMap<String, J> = Default::default();
    fn fill(v: &J, bound: &std::collections::BTreeMap<String, J>) -> J {
        match v {
            J::String(t) if t.starts_with('$') => bound
                .get(&t[1..])
                .cloned()
                .unwrap_or_else(|| panic!("{t} is not bound")),
            J::Array(a) => J::Array(a.iter().map(|x| fill(x, bound)).collect()),
            J::Object(o) => J::Object(o.iter().map(|(k, x)| (k.clone(), fill(x, bound))).collect()),
            other => other.clone(),
        }
    }
    let mut answers = Vec::new();
    let mut schemas: std::collections::BTreeMap<String, J> = Default::default();
    for line in lines
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with("//"))
    {
        let step: J = serde_json::from_str(line).unwrap();
        let msg = fill(&step["send"], &bound);
        let out = t.send(s, &msg);
        let a = out
            .iter()
            .find(|m| m.get("id").is_some() && m["id"] == msg["id"])
            .cloned()
            .unwrap_or(J::Null);
        assert!(
            a["error"].is_null() && a["result"]["isError"] != true,
            "{line}: {a}"
        );
        if std::env::var_os("SEIZED_SHOW").is_some() {
            eprintln!("{line}\n  {a}\n");
        }
        if msg["method"] == "initialize" {
            let list = answer(&t.send(s, &req(9_000, "tools/list", json!({}))), 9_000);
            for tool in list["result"]["tools"].as_array().unwrap() {
                let name = tool["name"].as_str().unwrap().to_string();
                schemas.insert(name, tool["outputSchema"].clone());
            }
        }
        if msg["method"] == "tools/call" {
            let name = msg["params"]["name"].as_str().unwrap();
            if let Err(e) = conforms(&schemas[name], &a["result"]["structuredContent"]) {
                panic!("{} {name}: {e}", t.name());
            }
        }
        for (name, pointer) in step["bind"].as_object().into_iter().flatten() {
            let v = a
                .pointer(pointer.as_str().unwrap())
                .cloned()
                .unwrap_or(J::Null);
            bound.insert(name.clone(), v);
        }
        answers.push(a);
    }
    answers
}

/// The project as a golden summary: per page by name, its devices (tag, symbol, position)
/// and texts (content, position), sorted; ids left out, being random.
fn summary(s: &AppState) -> J {
    use seized_core::object::Object;
    let doc = &s.session().unwrap().doc;
    let c = s.completion();
    let at = |o: &Object| {
        seized_core::component::insertion_point(o)
            .map(|p| json!([(p.x * 10.0).round() / 10.0, (p.y * 10.0).round() / 10.0]))
            .unwrap_or(J::Null)
    };
    let lang = s.lang.clone();
    let mut pages: Vec<J> = seized_core::page::pages(doc, &s.page_structure)
        .into_iter()
        .map(|pg| {
            let mut devices: Vec<J> = doc
                .children(pg.id())
                .filter(|o| o.class == seized_core::function::CLASS)
                .map(|o| {
                    json!([
                        seized_core::device_tag::shown(doc, o, &c),
                        o.text("symbol_library"),
                        o.get("symbol_number")
                            .and_then(seized_core::value::Value::as_int),
                        at(o),
                    ])
                })
                .collect();
            devices.sort_by_key(J::to_string);
            let mut texts: Vec<J> = doc
                .children(pg.id())
                .filter(|o| o.class == seized_core::props::class::TEXT)
                .map(|o| json!([seized_core::text::content_of(o, &lang), at(o)]))
                .collect();
            texts.sort_by_key(J::to_string);
            json!({"page": pg.name(), "devices": devices, "texts": texts})
        })
        .collect();
    pages.sort_by_key(|p| p["page"].to_string());
    json!({"pages": pages})
}

/// The wiring as a golden summary: the connections by their ends with colour and
/// cross-section, the cables with how many connections they take, the parts in use with how
/// many devices carry them, and the terminals.
fn wiring(s: &AppState) -> J {
    let doc = &s.session().unwrap().doc;
    let c = s.completion();
    let mut connections: Vec<J> = seized_core::connection::connections(doc)
        .map(|x| {
            json!([
                crate::definition_point_ui::end_label(s, x.source()),
                crate::definition_point_ui::end_label(s, x.target()),
                x.0.text(seized_core::connection_data::COLOR_KEY),
                seized_core::connection_data::cross_section_text(x.0),
            ])
        })
        .collect();
    connections.sort_by_key(J::to_string);
    let cables: Vec<J> = seized_core::cable::cables(doc, &c)
        .iter()
        .map(|x| json!([x.dt, x.connections.len()]))
        .collect();
    let parts: Vec<J> = s.parts_resource().unwrap()["parts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| json!([p["number"], p["devices"].as_array().unwrap().len()]))
        .collect();
    let mut unplaced: Vec<String> = doc
        .of_class(seized_core::function::CLASS)
        .filter(|f| seized_core::find::page_of(doc, f).is_none())
        .map(|f| {
            let designation = f.text(seized_core::terminal::DESIGNATION_KEY);
            format!(
                "{}:{designation}",
                seized_core::device_tag::shown(doc, f, &c)
            )
        })
        .collect();
    unplaced.sort();
    json!({"connections": connections, "cables": cables, "parts": parts, "unplaced": unplaced})
}

/// Replays `session` through `t` and compares `got` of the project it built with its golden
/// file.
fn reproduces(
    t: &mut dyn Transport,
    s: &mut AppState,
    (name, session): (&str, &str),
    got: impl Fn(&AppState) -> J,
) {
    let answers = replay(t, s, session);
    assert!(answers.len() > 5);
    let got = got(s);
    let golden = format!("{}/tests/golden/{name}.json", env!("CARGO_MANIFEST_DIR"));
    if std::env::var_os("SEIZED_BLESS").is_some() {
        std::fs::write(&golden, serde_json::to_string_pretty(&got).unwrap() + "\n").unwrap();
    }
    let want: J = serde_json::from_str(
        &std::fs::read_to_string(&golden)
            .expect("run SEIZED_BLESS=1 cargo test -p seized-schematic the_recorded"),
    )
    .unwrap();
    assert_eq!(got, want, "the replay differs from {golden}");
}

/// Knowing another client's session id opens nothing: its notifications, its rights and its
/// session stay its own.
#[test]
fn a_client_uses_no_session_of_another() {
    let tmp = tempfile::tempdir().unwrap();
    let mut s = test_state(tmp.path());
    let own = s.new_mcp_token("own").unwrap();
    let other = s.new_mcp_token("other").unwrap();
    s.settings
        .set(ENABLED_SETTING, seized_core::value::Value::Bool(true))
        .unwrap();
    s.poll_mcp();
    let ask = |s: &mut AppState, token: &str, method: &str, session: Option<&str>, body: J| {
        let mut headers = vec![("authorization".to_string(), format!("Bearer {token}"))];
        headers.extend(session.map(|id| ("mcp-session-id".to_string(), id.to_string())));
        s.handle_mcp_http(&Request {
            method: method.into(),
            path: "/mcp".into(),
            headers,
            body: body.to_string().into_bytes(),
            ..Request::default()
        })
    };
    let begin = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}});
    let r = ask(&mut s, &own, "POST", None, begin);
    let (_, session) = r
        .headers
        .iter()
        .find(|(k, _)| k == "Mcp-Session-Id")
        .unwrap();
    let ping = json!({"jsonrpc": "2.0", "id": 2, "method": "ping"});
    for method in ["POST", "GET"] {
        let r = ask(&mut s, &other, method, Some(session), ping.clone());
        assert_eq!(r.status, 400, "{method}");
    }
    ask(&mut s, &other, "DELETE", Some(session), J::Null);
    assert_eq!(ask(&mut s, &own, "POST", Some(session), ping).status, 200);
}

#[test]
fn the_recorded_motor_starter_session_reproduces_its_golden_project() {
    // MCP-014 AC, part two: a recorded agent session replayed headless reproduces its golden
    // project.
    let tmp = tempfile::tempdir().unwrap();
    let (mut s, _) = server(tmp.path());
    let session = include_str!("../tests/sessions/motor-starter.jsonl");
    reproduces(&mut Stdio, &mut s, ("motor-starter", session), summary);
}

#[test]
fn the_recorded_wired_cabinet_session_reproduces_its_golden_project() {
    // MCP-005, MCP-014: macros, parts, cables, terminals, connections and numbering, over
    // both transports.
    let http: &mut dyn Transport = &mut Http {
        token: "S",
        session: None,
    };
    for t in [http, &mut Stdio] {
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, page) = server(tmp.path());
        crate::delivered_content::deliver(&mut s, tmp.path(), "Motor starter, direct on line");
        let kind = seized_core::macros::Kind::Page;
        let cover = seized_store::macro_file::path_of(&s.macros_dir, "Cover", kind);
        let variant = seized_core::macros::Variant::new('A');
        s.write_page_macro(&[page], &cover, "Cover", variant, false)
            .unwrap();
        reproduces(
            t,
            &mut s,
            ("wired-cabinet", WIRED_CABINET),
            |s| json!({"drawing": summary(s), "wiring": wiring(s)}),
        );
    }
}

const WIRED_CABINET: &str = include_str!("../tests/sessions/wired-cabinet.jsonl");

#[test]
fn every_tool_is_covered_by_the_suite_or_a_recorded_session() {
    // MCP-014: a new tool comes with its conformance check. The configurator's tools need a
    // model open and are checked against their schemas in `mcp/tests.rs` and below it.
    let here = include_str!("mcp_conformance.rs");
    let elsewhere = [
        include_str!("mcp/tests.rs"),
        include_str!("mcp/tests/model.rs"),
    ];
    let missing: Vec<&str> = crate::mcp_tools::curated()
        .map(|t| t.name)
        .filter(|n| {
            let quoted = format!("\"{n}\"");
            !here.contains(&quoted)
                && !WIRED_CABINET.contains(&quoted)
                && !(n.starts_with("config.") && elsewhere.iter().any(|t| t.contains(&quoted)))
        })
        .collect();
    assert!(missing.is_empty(), "no conformance check: {missing:?}");
}
