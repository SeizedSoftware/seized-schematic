//! The assistant (CLD-008, ADR-0323) against an AI service that answers as told.

mod people;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use people::{Browser, Server};
use seized_server::{InProcess, Options, WebRequest};
use serde_json::{Value, json};

const SERVICE: &str = "https://ai.example";
const KEY: &str = "sk-secret-of-the-plant";

/// What the service answers, and what it was asked.
#[derive(Default)]
struct Service {
    answers: Mutex<VecDeque<(u16, Value)>>,
    asked: Mutex<Vec<WebRequest>>,
    /// Holds the answers back while somebody has it.
    gate: Mutex<()>,
}

impl Service {
    fn will_say(&self, stop: &str, content: Value) {
        self.answers
            .lock()
            .unwrap()
            .push_back((200, json!({"stop_reason": stop, "content": content})));
    }

    fn will_answer(&self, text: &str) {
        self.will_say("end_turn", json!([{"type": "text", "text": text}]));
    }

    fn will_call(&self, name: &str, input: Value) {
        self.will_say(
            "tool_use",
            json!([{"type": "thinking", "thinking": "", "signature": "s"},
                {"type": "tool_use", "id": "call-1", "name": name, "input": input}]),
        );
    }

    /// The document of request `k`.
    fn asked(&self, k: usize) -> Value {
        self.asked.lock().unwrap()[k].json.clone().unwrap()
    }
}

fn with_service() -> (Server, Arc<Service>) {
    let service = Arc::new(Service::default());
    let tmp = tempfile::tempdir().unwrap();
    let answering = service.clone();
    let server = InProcess::with_web(
        tmp.path(),
        Options {
            open: true,
            assistants: vec![SERVICE.into(), "https://other.example".into()],
            ..Options::default()
        },
        Arc::new(move |r| {
            answering.asked.lock().unwrap().push(r.clone());
            let _gate = answering.gate.lock().unwrap();
            let (status, body) = answering
                .answers
                .lock()
                .unwrap()
                .pop_front()
                .ok_or("nothing to say")?;
            Ok((status, body.to_string().into_bytes()))
        }),
    )
    .unwrap();
    let server = Server {
        tmp,
        server: Arc::new(server),
    };
    (server, service)
}

fn settings(key: Value) -> Value {
    json!({"service": SERVICE, "model": "some-model", "per_day": 100, "key": key})
}

/// A company whose administrator entered the key.
fn plant(s: &Server) -> Browser {
    let boss = s.company_of("Plant", "boss@example.com");
    boss.ok("PUT", "/assistant/settings", settings(json!(KEY)));
    boss
}

/// Chat `id` when nobody works on it any more. Fails when nothing happens in it for a while;
/// how long all of it takes depends on the computer's disk, since every step is committed.
fn settled(b: &Browser, id: &str) -> Value {
    let mut last = (Instant::now(), Value::Null);
    loop {
        let chat = b.get(&format!("/assistant/chats/{id}"));
        if chat["waits"] != "Assistant" {
            return chat;
        }
        if chat != last.1 {
            last = (Instant::now(), chat);
        }
        assert!(
            last.0.elapsed() < Duration::from_secs(20),
            "stands still: {}",
            last.1
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn begin(b: &Browser, text: &str, program: bool) -> String {
    let chat = b.ok(
        "POST",
        "/assistant/chats",
        json!({"text": text, "program": program}),
    );
    chat["id"].as_str().unwrap().to_string()
}

#[test]
fn a_renamed_chat_shows_its_new_title_and_a_deleted_one_is_gone() {
    // CLD-008 AC.
    let (s, ai) = with_service();
    let boss = plant(&s);
    ai.will_answer("Hello Boss");
    let id = begin(&boss, "Hello\nthere", false);
    let chat = settled(&boss, &id);
    assert_eq!(
        chat["entries"],
        json!([{"Person": "Hello\nthere"}, {"Assistant": "Hello Boss"}])
    );
    let titles = || {
        let list = boss.get("/assistant")["chats"].clone();
        list.as_array()
            .unwrap()
            .iter()
            .map(|c| c["title"].as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(titles(), ["Hello"]);
    let chat = format!("/assistant/chats/{id}");
    boss.refused(400, "PUT", &chat, json!({"title": " "}));
    boss.ok("PUT", &chat, json!({"title": "Greetings"}));
    assert_eq!(titles(), ["Greetings"]);
    boss.ok("DELETE", &chat, Value::Null);
    assert!(titles().is_empty());
    boss.refused(404, "GET", &chat, Value::Null);
    let left: i64 = s
        .db()
        .query_row("SELECT COUNT(*) FROM assistant_messages", [], |r| r.get(0))
        .unwrap();
    assert_eq!(left, 0);
}

#[test]
fn company_organizations_have_it_when_the_operator_and_an_administrator_want_it() {
    // CLD-008: only in company organizations.
    let (s, ai) = with_service();
    let ada = s.person("ada@example.com", json!({"Free": {"name": "Garage"}}));
    assert_eq!(ada.get("/assistant")["availability"], "CompanyOnly");
    let hello = json!({"text": "Hello"});
    ada.refused(403, "POST", "/assistant/chats", hello.clone());
    ada.refused(403, "PUT", "/assistant/settings", settings(json!(KEY)));
    let boss = s.company_of("Plant", "boss@example.com");
    assert_eq!(boss.get("/assistant")["availability"], "NoKey");
    boss.refused(400, "POST", "/assistant/chats", hello.clone());
    boss.ok("PUT", "/assistant/settings", settings(json!(KEY)));
    assert_eq!(boss.get("/assistant")["availability"], "Ready");
    // Without a role there is none, and only administrators set it up.
    let ben = s.member(&boss, "ben@example.com");
    ben.refused(403, "POST", "/assistant/chats", hello);
    ben.refused(403, "GET", "/assistant/settings", Value::Null);
    ben.refused(403, "PUT", "/assistant/settings", settings(json!("x")));
    assert!(ai.asked.lock().unwrap().is_empty());
    // An operator who allows no service offers none.
    let s = Server::open();
    let boss = s.company_of("Plant", "boss@example.com");
    assert_eq!(boss.get("/assistant")["availability"], "NotOffered");
    boss.refused(400, "PUT", "/assistant/settings", settings(json!(KEY)));
}

#[test]
fn the_key_goes_to_its_service_only() {
    let (s, ai) = with_service();
    let boss = plant(&s);
    let shown = boss.get("/assistant/settings");
    assert_eq!(shown["has_key"], true);
    assert!(!shown.to_string().contains(KEY), "{shown}");
    ai.will_answer("Hi");
    settled(&boss, &begin(&boss, "Hello", false));
    let request = ai.asked.lock().unwrap()[0].clone();
    assert_eq!(request.url, "https://ai.example/v1/messages");
    assert!(request.headers.contains(&("x-api-key", KEY.into())));
    assert!(!ai.asked(0).to_string().contains(KEY));
    // Other settings keep it, another service does not get it, nor does one nobody allowed.
    boss.ok("PUT", "/assistant/settings", settings(Value::Null));
    assert_eq!(boss.get("/assistant/settings")["has_key"], true);
    let mut other = settings(Value::Null);
    other["service"] = json!("https://evil.example");
    boss.refused(400, "PUT", "/assistant/settings", other.clone());
    other["service"] = json!("https://other.example");
    let shown = boss.ok("PUT", "/assistant/settings", other);
    assert_eq!(shown["has_key"], false);
}

#[test]
fn it_reads_what_the_member_may_read() {
    let (s, ai) = with_service();
    let boss = plant(&s);
    boss.ok(
        "POST",
        "/parts-databases",
        json!({"name": "Relays", "description": ""}),
    );
    boss.ok(
        "POST",
        "/parts-databases",
        json!({"name": "Motors", "description": ""}),
    );
    ai.will_call("list_parts_databases", json!({"words": "relays"}));
    ai.will_answer("One");
    let id = begin(&boss, "Which?", false);
    let chat = settled(&boss, &id);
    assert_eq!(
        chat["entries"][1],
        json!({"Tool": "list_parts_databases"}),
        "{chat}"
    );
    let second = ai.asked(1);
    let messages = second["messages"].as_array().unwrap();
    // What it said goes back unchanged, and the beginning stays.
    assert_eq!(messages[1]["content"][0]["type"], "thinking");
    assert_eq!(second["system"], ai.asked(0)["system"]);
    assert_eq!(second["tools"], ai.asked(0)["tools"]);
    let result = &messages[2]["content"][0];
    assert_eq!(result["is_error"], false, "{result}");
    let text = result["content"].as_str().unwrap();
    assert!(
        text.contains("Relays") && !text.contains("Motors"),
        "{text}"
    );
    // A member who only has the viewer gets no more through the assistant.
    let ben = s.member(&boss, "ben@example.com");
    let ben_id = ben.get("/me")["account"]["id"].clone();
    boss.ok(
        "POST",
        "/members/roles",
        json!({"members": [ben_id], "roles": {"Viewer": "User"}}),
    );
    ai.will_call("list_parts_databases", json!({}));
    ai.will_answer("Sorry");
    settled(&ben, &begin(&ben, "Which?", false));
    let result = ai.asked(3)["messages"][2]["content"][0].clone();
    assert_eq!(result["is_error"], true);
    assert!(result.to_string().contains("no role"), "{result}");
    // Nor another's chats, whoever asks.
    boss.refused(
        404,
        "GET",
        &format!("/assistant/chats/{}", id.replace('-', "")),
        Value::Null,
    );
    ben.refused(404, "GET", &format!("/assistant/chats/{id}"), Value::Null);
}

#[test]
fn an_argument_leads_nowhere_else() {
    let (s, ai) = with_service();
    let boss = plant(&s);
    for wrong in ["..", "../../me", "x/parts?y=", ""] {
        ai.will_call("list_parts", json!({"id": wrong}));
        ai.will_answer("No");
        settled(&boss, &begin(&boss, "Go", false));
        let last = ai.asked.lock().unwrap().len() - 1;
        let result = ai.asked(last)["messages"][2]["content"][0].clone();
        assert_eq!(result["is_error"], true, "{wrong}: {result}");
        assert!(!result.to_string().contains("boss@"), "{result}");
    }
}

#[test]
fn the_program_runs_its_own_tools() {
    let (s, ai) = with_service();
    let boss = plant(&s);
    ai.will_say(
        "tool_use",
        json!([
            {"type": "tool_use", "id": "a", "name": "run_tool", "input": {"name": "project.tree"}},
            {"type": "tool_use", "id": "b", "name": "list_folders", "input": {}}
        ]),
    );
    let id = begin(&boss, "What is open?", true);
    let chat = settled(&boss, &id);
    assert_eq!(
        chat["waits"],
        json!({"Program": [{"id": "a", "name": "run_tool", "arguments": {"name": "project.tree"}}]})
    );
    assert_eq!(chat["entries"][1], json!({"Tool": "project.tree"}));
    let results = format!("/assistant/chats/{id}/results");
    boss.refused(400, "POST", &results, json!([]));
    ai.will_answer("Pump station");
    let given = json!([{"id": "a", "text": "Pump station"}]);
    boss.ok("POST", &results, given.clone());
    let chat = settled(&boss, &id);
    assert_eq!(chat["waits"], "Person");
    // Both results in one message, in the order of the calls.
    let answered = ai.asked(1)["messages"][2]["content"].clone();
    assert_eq!(answered[0]["tool_use_id"], "a");
    assert_eq!(answered[1]["tool_use_id"], "b");
    boss.refused(409, "POST", &results, given);
    // In the browser it has no such tools.
    ai.will_answer("Hi");
    settled(&boss, &begin(&boss, "Hello", false));
    assert!(ai.asked(0)["tools"].to_string().contains("run_tool"));
    assert!(!ai.asked(2)["tools"].to_string().contains("run_tool"));
}

#[test]
fn a_call_nobody_ran_does_not_block_the_chat() {
    let (s, ai) = with_service();
    let boss = plant(&s);
    ai.will_call("run_tool", json!({"name": "x"}));
    let id = begin(&boss, "Go", true);
    settled(&boss, &id);
    ai.will_answer("Fine");
    boss.ok(
        "POST",
        &format!("/assistant/chats/{id}/messages"),
        json!({"text": "Never mind"}),
    );
    assert_eq!(
        settled(&boss, &id)["entries"][3],
        json!({"Assistant": "Fine"})
    );
    let said = ai.asked(1)["messages"][2]["content"].clone();
    assert_eq!(said[0]["type"], "tool_result");
    assert_eq!(said[0]["is_error"], true);
    assert_eq!(said[1]["text"], "Never mind");
}

#[test]
fn stopping_ends_an_answer() {
    let (s, ai) = with_service();
    let boss = plant(&s);
    let gate = ai.gate.lock().unwrap();
    ai.will_answer("Too late");
    let id = begin(&boss, "Think", false);
    let messages = format!("/assistant/chats/{id}/messages");
    boss.refused(409, "POST", &messages, json!({"text": "And?"}));
    let start = Instant::now();
    while ai.asked.lock().unwrap().is_empty() {
        assert!(start.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(5));
    }
    boss.ok("POST", &format!("/assistant/chats/{id}/stop"), Value::Null);
    drop(gate);
    ai.will_answer("Yes");
    boss.ok("POST", &messages, json!({"text": "And?"}));
    let entries = settled(&boss, &id)["entries"].clone();
    let last = entries.as_array().unwrap().last().unwrap();
    assert!(last["Assistant"].is_string(), "{entries}");
    assert_eq!(entries.as_array().unwrap().len(), 3, "{entries}");
}

#[test]
fn failures_are_told_and_the_chat_goes_on() {
    let (s, ai) = with_service();
    let boss = plant(&s);
    let error = json!({"error": {"message": "invalid x-api-key"}});
    ai.answers.lock().unwrap().push_back((401, error));
    let id = begin(&boss, "Hello", false);
    let chat = settled(&boss, &id);
    assert_eq!(
        chat["error"],
        "The AI service refuses the organization's key"
    );
    // A busy service is asked again.
    ai.answers.lock().unwrap().push_back((529, Value::Null));
    ai.will_answer("Back");
    boss.ok(
        "POST",
        &format!("/assistant/chats/{id}/messages"),
        json!({"text": "Again"}),
    );
    let chat = settled(&boss, &id);
    assert_eq!(chat["error"], Value::Null);
    assert_eq!(chat["entries"][2], json!({"Assistant": "Back"}));
}

#[test]
fn a_day_has_as_many_messages_as_the_organization_allows() {
    let (s, ai) = with_service();
    let boss = plant(&s);
    let mut two = settings(Value::Null);
    two["per_day"] = json!(2);
    boss.ok("PUT", "/assistant/settings", two);
    for _ in 0..2 {
        ai.will_answer("Hi");
        settled(&boss, &begin(&boss, "Hello", false));
    }
    let why = boss.refused(429, "POST", "/assistant/chats", json!({"text": "Hello"}));
    assert!(why.contains("today"), "{why}");
}

#[test]
fn an_endless_loop_ends() {
    let (s, ai) = with_service();
    let boss = plant(&s);
    for _ in 0..70 {
        ai.will_call("list_folders", json!({}));
    }
    let chat = settled(&boss, &begin(&boss, "Go", false));
    assert!(
        chat["error"].as_str().unwrap().contains("too many steps"),
        "{chat}"
    );
    assert_eq!(ai.asked.lock().unwrap().len(), 60);
}

#[test]
fn who_leaves_takes_their_chats_along() {
    let (s, ai) = with_service();
    let boss = plant(&s);
    let ben = s.member(&boss, "ben@example.com");
    let ben_id = ben.get("/me")["account"]["id"].clone();
    boss.ok(
        "POST",
        "/members/roles",
        json!({"members": [ben_id], "roles": {"Viewer": "User"}}),
    );
    ai.will_answer("Hi");
    settled(&ben, &begin(&ben, "Private", false));
    let org = ben.identity()["organization"].as_str().unwrap().to_string();
    ben.ok("POST", &format!("/organizations/{org}/leave"), Value::Null);
    let left: i64 = s
        .db()
        .query_row("SELECT COUNT(*) FROM assistant_chats", [], |r| r.get(0))
        .unwrap();
    assert_eq!(left, 0);
}
