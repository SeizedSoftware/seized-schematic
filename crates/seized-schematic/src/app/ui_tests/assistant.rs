//! The assistant's window against an in-process server and an AI service that answers as told
//! (CLD-008, ADR-0323).

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use super::cloud_services::people::{PASSWORD, Server};
use super::*;
use crate::cloud_ui::{Connection, save_connection};
use seized_core::assistant::{Entry, Waits};
use seized_server::{InProcess, Options, WebRequest};
use serde_json::{Value, json};

#[derive(Default)]
struct Service {
    answers: Mutex<VecDeque<Value>>,
    asked: Mutex<Vec<WebRequest>>,
}

impl Service {
    fn will_answer(&self, text: &str) {
        self.answers.lock().unwrap().push_back(
            json!({"stop_reason": "end_turn", "content": [{"type": "text", "text": text}]}),
        );
    }

    fn will_call(&self, name: &str, input: Value) {
        self.answers
            .lock()
            .unwrap()
            .push_back(json!({"stop_reason": "tool_use",
            "content": [{"type": "tool_use", "id": "c", "name": name, "input": input}]}));
    }

    fn will_run(&self, tool: &str, arguments: Value) {
        self.will_call("run_tool", json!({"name": tool, "arguments": arguments}));
    }

    /// The results the last request brought.
    fn results(&self) -> Value {
        let asked = self.asked.lock().unwrap();
        let messages = asked.last().unwrap().json.as_ref().unwrap()["messages"].clone();
        messages.as_array().unwrap().last().unwrap()["content"][0].clone()
    }
}

/// The program signed in at a company whose administrator set the assistant up.
fn with_assistant(dir: &std::path::Path) -> (Checked, Server, Arc<Service>) {
    let service = Arc::new(Service::default());
    let tmp = tempfile::tempdir().unwrap();
    let answering = service.clone();
    let options = Options {
        open: true,
        assistants: vec!["https://ai.example".into()],
        ..Options::default()
    };
    let server = InProcess::with_web(
        tmp.path(),
        options,
        Arc::new(move |r| {
            answering.asked.lock().unwrap().push(r.clone());
            let next = answering.answers.lock().unwrap().pop_front();
            Ok((200, next.ok_or("nothing to say")?.to_string().into_bytes()))
        }),
    );
    let s = Server {
        tmp,
        server: Arc::new(server.unwrap()),
    };
    let ada = s.company_of("Plant", "ada@example.com");
    ada.ok(
        "PUT",
        "/assistant/settings",
        json!({"service": "https://ai.example", "model": "m", "per_day": 100, "key": "k"}),
    );
    let sign_in = json!({"email": "ada@example.com", "password": PASSWORD, "program": "test"});
    let token = ada.ok("POST", "/identity/sign-in", sign_in)["secret"].clone();
    let mut h = harness(dir);
    let state = &mut h.state_mut().state;
    state.cloud_transport = Some(s.server.clone());
    let c = Connection {
        url: "https://cloud.example.com".into(),
        token: token.as_str().unwrap().into(),
    };
    save_connection(&state.config.root, &c).unwrap();
    state.open_assistant();
    settle(&mut h);
    (h, s, service)
}

/// Draws until nothing is on its way, or the user is asked.
fn settle(h: &mut Checked) {
    let start = std::time::Instant::now();
    loop {
        h.step();
        let a = &h.state().state.assistant;
        if !a.waiting() || a.question().is_some() {
            break;
        }
        assert!(start.elapsed().as_secs() < 30, "the assistant hangs");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    h.run_steps(3);
}

/// A project with one page.
fn a_page(h: &mut Checked) {
    let state = &mut h.state_mut().state;
    let dir = state.config.root.clone();
    state.create_project(&dir, "P").unwrap();
    state
        .create_page("1", PageType::SchematicMultiLine, "", "", "")
        .unwrap();
    h.run_steps(2);
}

fn say(h: &mut Checked, text: &str) {
    let state = &mut h.state_mut().state;
    state.assistant.draft = text.into();
    state.send_to_assistant();
    settle(h);
}

fn entries(h: &Checked) -> Vec<Entry> {
    let chat = h.state().state.assistant.chat.as_ref().unwrap();
    assert_eq!(chat.error, None);
    chat.entries.clone()
}

#[test]
fn a_chat_is_written_renamed_and_deleted_in_the_window() {
    // CLD-008 AC.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _s, ai) = with_assistant(tmp.path());
    ai.will_answer("Hello Ada");
    // A ready-made prompt is put into the message.
    h.get_by_label("Summarize the project").click();
    h.run_steps(2);
    assert!(
        h.state()
            .state
            .assistant
            .draft
            .starts_with("Summarize the open")
    );
    h.get_by_label("Send").click();
    h.run_steps(2);
    settle(&mut h);
    assert_eq!(entries(&h)[1], Entry::Assistant("Hello Ada".into()));
    assert_eq!(h.state().state.assistant.draft, "");
    h.get_by_label("Hello Ada");
    h.get_by_label("Rename…").click();
    h.run_steps(2);
    h.state_mut().state.assistant.retitle("Greetings");
    h.run_steps(2);
    // The ribbon has a command of this name too.
    h.get_all_by_label("Rename").last().unwrap().click();
    h.run_steps(2);
    settle(&mut h);
    assert_eq!(h.get_all_by_label("Greetings").count(), 2);
    h.get_by_label("Delete…").click();
    h.run_steps(2);
    h.get_all_by_label("Delete").last().unwrap().click();
    h.run_steps(2);
    settle(&mut h);
    assert!(h.query_by_label("Greetings").is_none());
    h.get_by_label("Summarize the project");
}

#[test]
fn the_assistant_changes_the_open_project_in_steps_to_undo() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _s, ai) = with_assistant(tmp.path());
    a_page(&mut h);
    h.run_steps(2);
    ai.will_call("find_tools", json!({"words": "project tree"}));
    ai.will_answer("Found");
    say(&mut h, "What can you do?");
    let found = ai.results().to_string();
    assert!(found.contains("project.tree"), "{found}");
    let before = page_count(&h);
    ai.will_run("page.create", json!({"name": "2"}));
    ai.will_answer("Done");
    say(&mut h, "Make a page");
    let result = ai.results();
    assert_eq!(result["is_error"], false, "{result}");
    assert_eq!(page_count(&h), before + 1);
    assert!(entries(&h).contains(&Entry::Tool("page.create".into())));
    h.state_mut().state.undo(1).unwrap();
    assert_eq!(page_count(&h), before);
    // What goes beyond the project is not open to it.
    ai.will_run("project.close", json!({}));
    ai.will_answer("No");
    say(&mut h, "Close it");
    assert_eq!(ai.results()["is_error"], true);
    assert!(h.state().state.project.is_some());
}

#[test]
fn a_call_of_another_window_waits_for_the_users_word() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _s, ai) = with_assistant(tmp.path());
    a_page(&mut h);
    ai.will_answer("Hello");
    say(&mut h, "Hello");
    let chat = h.state().state.assistant.chat.clone().unwrap();
    // Somebody goes on with the chat elsewhere, and the program is opened afterwards.
    ai.will_run("page.create", json!({"name": "2"}));
    let c = crate::cloud_ui::load_connection(&h.state().state.config.root).unwrap();
    h.state().state.client_at(&c).say(&chat.id, "Go").unwrap();
    h.state_mut().state.show_chat(Some(chat.id.clone()));
    settle(&mut h);
    let waits = h.state().state.assistant.chat.clone().unwrap().waits;
    assert!(matches!(waits, Waits::Program(_)), "{waits:?}");
    ai.will_answer("Done");
    h.get_by_label("Go on").click();
    h.run_steps(2);
    settle(&mut h);
    assert_eq!(ai.results()["is_error"], false);
    assert_eq!(entries(&h).last(), Some(&Entry::Assistant("Done".into())));
}

#[test]
fn what_is_hard_to_undo_is_asked_first() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _s, ai) = with_assistant(tmp.path());
    a_page(&mut h);
    let state = &mut h.state_mut().state;
    let limit = seized_core::value::Value::Int(0);
    state
        .set_setting(crate::mcp::CONFIRM_DELETE_SETTING, limit)
        .unwrap();
    let page = state.page_index().unwrap().order()[0];
    let text = json!({"page": page.0.to_string(), "text": "x", "x": 10, "y": 10});
    ai.will_run("page.add_text", text);
    ai.will_answer("Written");
    say(&mut h, "Write x");
    let id = ai.results()["content"].as_str().unwrap().to_string();
    let id = serde_json::from_str::<Value>(&id).unwrap()["id"].clone();
    let text = id
        .as_str()
        .unwrap()
        .parse()
        .map(seized_core::object::ObjectId)
        .unwrap();
    let there = move |h: &Checked| h.state().state.session().unwrap().doc.get(text).is_some();
    for allow in [false, true] {
        ai.will_run("objects.delete", json!({"ids": [id]}));
        ai.will_answer("Well");
        say(&mut h, "Delete it");
        assert!(there(&h));
        h.get_by_label("Agent Assistant wants to delete 1 objects");
        h.get_by_label(if allow { "Allow" } else { "Refuse" })
            .click();
        h.run_steps(2);
        settle(&mut h);
        assert_eq!(ai.results()["is_error"], !allow);
        assert_eq!(there(&h), !allow);
    }
}

#[test]
fn enter_sends_and_with_ctrl_breaks_the_line() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, _s, ai) = with_assistant(tmp.path());
    h.get_by_label("Message to the assistant").click();
    h.run_steps(2);
    let text = |t: &str| egui::Event::Text(t.into());
    let enter = |modifiers| egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    // Ctrl is up again before the frame ends.
    h.input_mut()
        .events
        .extend([text("One"), enter(egui::Modifiers::COMMAND), text("two")]);
    h.run_steps(2);
    assert_eq!(h.state().state.assistant.draft, "One\ntwo");
    ai.will_answer("Three");
    h.input_mut().events.push(enter(egui::Modifiers::NONE));
    h.run_steps(2);
    settle(&mut h);
    assert_eq!(entries(&h)[0], Entry::Person("One\ntwo".into()));
}

#[test]
fn the_prompts_are_there_in_german() {
    let i = crate::i18n::I18n::new("de");
    for p in &seized_core::assistant::PROMPTS {
        for t in [p.area, p.title, p.text] {
            assert!(i.has(t), "{t}");
        }
    }
}
