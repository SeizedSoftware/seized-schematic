//! Agents at work in the running application: what the window asks, shows and lets the user
//! end (MCP-002, MCP-010, ADR-0298).

use super::*;
use crate::mcp::{Caller, ENABLED_SETTING, Reply, TOKENS_SETTING};
use crate::web_config::Request;
use seized_core::object::ObjectId;
use seized_core::value::Value;
use serde_json::{Value as J, json};

/// The server on, with a client `bot` that may edit; its session.
fn agent(h: &mut Checked) -> String {
    let s = &mut h.state_mut().state;
    s.settings.set(ENABLED_SETTING, Value::Bool(true)).unwrap();
    s.settings
        .set(TOKENS_SETTING, Value::Text("bot B edit\n".into()))
        .unwrap();
    s.poll_mcp();
    let init = json!({"jsonrpc": "2.0", "id": 0, "method": "initialize",
        "params": {"capabilities": {}, "clientInfo": {"name": "Robot", "version": "3"}}});
    let r = s.handle_mcp_http(&message(None, &init));
    r.headers
        .iter()
        .find(|(k, _)| k == "Mcp-Session-Id")
        .unwrap()
        .1
        .clone()
}

fn message(session: Option<&str>, body: &J) -> Request {
    let mut headers = vec![("authorization".to_string(), "Bearer B".to_string())];
    headers.extend(session.map(|s| ("mcp-session-id".to_string(), s.to_string())));
    Request {
        method: "POST".into(),
        path: "/mcp".into(),
        headers,
        body: body.to_string().into_bytes(),
        ..Request::default()
    }
}

fn call(h: &mut Checked, session: &str, name: &str, args: J) -> u16 {
    let body = json!({"jsonrpc": "2.0", "id": 5, "method": "tools/call",
        "params": {"name": name, "arguments": args}});
    h.state_mut()
        .state
        .handle_mcp_http(&message(Some(session), &body))
        .status
}

fn texts(h: &Checked, page: ObjectId) -> Vec<ObjectId> {
    h.state()
        .state
        .session()
        .unwrap()
        .doc
        .children(page)
        .filter(|o| o.class == seized_core::props::class::TEXT)
        .map(|o| o.id)
        .collect()
}

fn add_text(page: ObjectId, k: u32) -> J {
    json!({"page": page.0.to_string(), "text": format!("T{k}"), "x": 10 * k, "y": 10})
}

#[test]
fn a_held_call_asks_in_a_window_and_a_batch_can_be_cancelled_there() {
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    project_with_pages(&mut h, tmp.path(), &["1"]);
    let page = h.state().state.selected_page.unwrap();
    let bot = agent(&mut h);
    for k in 1..=2 {
        assert_eq!(call(&mut h, &bot, "page.add_text", add_text(page, k)), 200);
    }
    // MCP-010: more than the limit asks; refused, nothing goes; allowed, it does.
    h.state_mut()
        .state
        .settings
        .set(crate::mcp::CONFIRM_DELETE_SETTING, Value::Int(1))
        .unwrap();
    let ids: Vec<String> = texts(&h, page).iter().map(|t| t.0.to_string()).collect();
    for (button, left) in [("Refuse", 2), ("Allow", 0)] {
        assert_eq!(
            call(&mut h, &bot, "objects.delete", json!({"ids": ids})),
            0,
            "held"
        );
        h.run_steps(3);
        h.get_by_label("Agent bot wants to delete 2 objects");
        h.get_by_label(button).click();
        h.run_steps(3);
        assert_eq!(texts(&h, page).len(), left, "{button}");
        assert!(h.query_by_label("Allow").is_none());
    }
    // ADR-0196: a batch runs behind a window that can cancel it, which takes all of it back.
    let calls: Vec<J> = (0..200)
        .map(|k| json!({"name": "page.add_text", "arguments": add_text(page, k)}))
        .collect();
    call(&mut h, &bot, "batch", json!({"calls": calls}));
    h.run_steps(5);
    let done = texts(&h, page).len();
    assert!((1..200).contains(&done), "one call per frame: {done}");
    h.get_by_label_contains("Agent working bot:");
    h.get_by_label("Cancel").click();
    h.run_steps(3);
    assert!(h.state().state.mcp_running.is_none());
    assert!(texts(&h, page).is_empty());
}

#[test]
fn the_window_of_connected_agents_shows_follows_and_ends_them() {
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    project_with_pages(&mut h, tmp.path(), &["1", "2"]);
    let pages = h.state().state.page_index().unwrap().order().to_vec();
    let bot = agent(&mut h);
    h.state_mut().state.open_page(pages[0]);
    h.run_steps(3);
    h.get_by_label_contains("/mcp · bot").click();
    h.run_steps(3);
    h.get_by_label("Robot 3");
    call(&mut h, &bot, "page.add_text", add_text(pages[1], 1));
    h.run_steps(3);
    // Not followed, the user stays where they are and can go there.
    assert_eq!(h.state().state.selected_page, Some(pages[0]));
    h.get_by_label_contains("page.add_text (");
    let title = h.state().state.page_title(pages[1]).unwrap();
    h.get_by_role_and_label(Role::Link, &title).click();
    h.run_steps(3);
    assert_eq!(h.state().state.selected_page, Some(pages[1]));
    // Followed, the window goes along.
    h.get_by_label("Follow").click();
    h.run_steps(3);
    call(&mut h, &bot, "page.add_text", add_text(pages[0], 1));
    assert_eq!(h.state().state.selected_page, Some(pages[0]));
    h.get_by_label("End session").click();
    h.run_steps(3);
    h.get_by_label("No agent is connected");
    assert_eq!(call(&mut h, &bot, "project.tree", json!({})), 400);
}

#[test]
fn an_agent_learns_what_is_in_view() {
    // MCP-009: "this" is the page, and the part of it the user looks at.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    project_with_pages(&mut h, tmp.path(), &["1"]);
    h.run_steps(3);
    let v = h.state().state.view_resource();
    let r: Vec<f64> = v["page"]["visible_mm"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_f64().unwrap())
        .collect();
    // An A3 page fitted to the window lies in it as a whole.
    assert!(
        r[0] <= 0.0 && r[1] <= 0.0 && r[2] >= 420.0 && r[3] >= 297.0,
        "{v}"
    );
    assert!(v["page"]["zoom"]["value"].as_f64().unwrap() > 0.0);
    assert!(v["layout_space"].is_null());
}

#[test]
fn a_program_without_a_window_to_ask_is_told_that_a_batch_runs() {
    // Remote control has no connection that could wait (ADR-0223).
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    project_with_pages(&mut h, tmp.path(), &["1"]);
    let bot = agent(&mut h);
    call(
        &mut h,
        &bot,
        "batch",
        json!({"calls": [{"name": "project.tree"}]}),
    );
    let program = Caller {
        client: "erp".into(),
        session: String::new(),
        profile: seized_core::action::Effect::Edit,
        can_ask: false,
    };
    let tree = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": "project.tree"}});
    match h.state_mut().state.mcp_message(&program, &tree) {
        Reply::Answer(a) => assert_eq!(a["error"]["code"], -32000),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_review_window_accepts_and_rejects_steps_since_a_chosen_checkpoint() {
    // MCP-011: the user picks the checkpoint, and decides about the steps since one by one
    // or all at once; the undo list shows the checkpoints between the steps.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    project_with_pages(&mut h, tmp.path(), &["1"]);
    let page = h.state().state.selected_page.unwrap();
    let bot = agent(&mut h);
    call(&mut h, &bot, "checkpoint.set", json!({"name": "start"}));
    for k in 1..=3 {
        call(&mut h, &bot, "page.add_text", add_text(page, k));
    }
    call(&mut h, &bot, "checkpoint.set", json!({"name": "later"}));
    call(&mut h, &bot, "page.add_text", add_text(page, 4));
    h.run_steps(3);
    // The newest checkpoint first: one step since.
    h.get_by_label("Review agent changes").click();
    h.run_steps(3);
    assert_eq!(h.get_all_by_label("Reject").count(), 1);
    h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Since checkpoint")
        .click();
    h.run_steps(3);
    h.get_by_label("start (bot)").click();
    h.run_steps(3);
    assert_eq!(h.get_all_by_label("Reject").count(), 4);
    h.get_all_by_label("Reject").next().unwrap().click();
    h.run_steps(3);
    assert_eq!(texts(&h, page).len(), 3, "the first step was taken back");
    h.get_all_by_label("Accept").next().unwrap().click();
    h.run_steps(3);
    assert_eq!(h.get_all_by_label("Reject").count(), 2);
    h.get_by_label("Reject all").click();
    h.run_steps(3);
    assert_eq!(texts(&h, page).len(), 1);
    h.get_by_label("No agent changes to review");
    h.state_mut().state.agent_review = None;
    h.state_mut().state.show_undo_list = true;
    h.run_steps(3);
    h.get_by_label("Checkpoint: start (bot)");
    h.get_by_label("Checkpoint: later (bot)");
}
