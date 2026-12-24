//! The assistant's window (CLD-008, ADR-0323): the member's chats, and the tools the
//! assistant asks for, which run on the open project like those of any agent (ADR-0195): with
//! the profile "edit", the same questions to the user, in the audit log, one step to undo each.

use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use eframe::egui;
use seized_cloud::Client;
use seized_core::action::{ActionDef, ActionError, ActionRegistry, Effect};
use seized_core::assistant::{
    Availability, Call, CallResult, Chat, Entry, FIND_TOOLS, LONGEST_RESULT, LONGEST_TITLE,
    Overview, PROMPTS, READ_RESOURCE, RUN_TOOL, Waits,
};
use serde_json::{Value, json};

use crate::cloud_ui::load_connection;
use crate::i18n::I18n;
use crate::mcp::{Caller, Held, Reply};
use crate::state::AppState;

/// How often a chat is read again while the assistant answers.
const EVERY: Duration = Duration::from_secs(1);
/// How many tools [`FIND_TOOLS`] answers with: their schemas are long.
const FOUND: usize = 12;

/// The page in the browser with the assistant's settings.
const PAGE: &str = "/assistant/";

/// What the server said last.
struct Got {
    overview: Overview,
    chat: Option<Chat>,
}

/// The calls of a chat this window runs.
struct Round {
    chat: String,
    calls: VecDeque<Call>,
    results: Vec<CallResult>,
    /// The first call, waiting for the user's word.
    held: Option<Held>,
}

/// The assistant's window.
#[derive(Default)]
pub struct Assistant {
    pub open: bool,
    overview: Option<Overview>,
    pub(crate) chat: Option<Chat>,
    pub(crate) draft: String,
    error: Option<String>,
    /// The new title being typed.
    title: Option<String>,
    deleting: bool,
    asking: Option<Receiver<Result<Got, String>>>,
    /// When the open chat is read again.
    again: Option<Instant>,
    /// The chat whose calls run here: the one the user wrote to in this window. Another
    /// program's may be about another project.
    follows: Option<String>,
    round: Option<Round>,
}

impl Assistant {
    pub(crate) fn waiting(&self) -> bool {
        self.asking.is_some() || self.again.is_some() || self.round.is_some()
    }

    #[cfg(test)]
    pub(crate) fn retitle(&mut self, title: &str) {
        self.title = Some(title.into());
    }

    pub(crate) fn question(&self) -> Option<&str> {
        let held = self.round.as_ref()?.held.as_ref()?;
        Some(&held.question)
    }
}

/// The assistant as the audit log and the undo steps name it.
fn caller() -> Caller {
    Caller {
        client: "Assistant".into(),
        session: "assistant".into(),
        profile: Effect::Edit,
        can_ask: true,
    }
}

/// `text` as the result of call `id`.
fn result(id: &str, mut text: String, failed: bool) -> CallResult {
    if text.len() > LONGEST_RESULT {
        text.truncate(text.floor_char_boundary(LONGEST_RESULT));
        text.push_str("\n(cut off here: ask for less at once)");
    }
    CallResult {
        id: id.into(),
        text,
        failed,
    }
}

/// The text of answer `a` to an MCP request, and whether it says that something failed.
fn text_of(a: &Value) -> (String, bool) {
    if let Some(e) = a.pointer("/error/message").and_then(Value::as_str) {
        return (e.into(), true);
    }
    let parts = ["/result/content", "/result/contents"]
        .iter()
        .find_map(|p| a.pointer(p).and_then(Value::as_array));
    let texts: Vec<&str> = parts
        .into_iter()
        .flatten()
        .filter_map(|p| p["text"].as_str())
        .collect();
    let failed = a.pointer("/result/isError") == Some(&json!(true));
    (texts.join("\n"), failed)
}

impl AppState {
    /// Runs `ask` at the server and reads the overview and the chat it names afterwards. A
    /// request still on its way is not waited for any more.
    fn ask_assistant(
        &mut self,
        ask: impl FnOnce(&Client) -> Result<Option<String>, String> + Send + 'static,
    ) {
        let Some(c) = load_connection(&self.config.root) else {
            self.assistant.error = Some("Sign in first".into());
            return;
        };
        let client = self.client_at(&c);
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let got = ask(&client).and_then(|chat| {
                Ok(Got {
                    overview: client.assistant()?,
                    chat: chat.map(|id| client.chat(&id)).transpose()?,
                })
            });
            // Nobody waits any more when something else was asked meanwhile.
            let _ = tx.send(got);
        });
        self.assistant.asking = Some(rx);
        self.assistant.again = None;
    }

    pub fn open_assistant(&mut self) {
        self.assistant.open = true;
        let chat = self.assistant.chat.as_ref().map(|c| c.id.clone());
        self.ask_assistant(move |_| Ok(chat));
    }

    /// Shows chat `id`; none for a new one.
    pub(crate) fn show_chat(&mut self, id: Option<String>) {
        let a = &mut self.assistant;
        a.chat = None;
        a.title = None;
        a.deleting = false;
        a.error = None;
        a.round = None;
        a.follows = None;
        self.ask_assistant(move |_| Ok(id));
    }

    /// Sends what was typed.
    pub(crate) fn send_to_assistant(&mut self) {
        let text = self.assistant.draft.trim().to_string();
        if text.is_empty() {
            return;
        }
        let chat = self.assistant.chat.as_ref().map(|c| c.id.clone());
        // A new chat has its id with the answer.
        self.assistant.follows = Some(chat.clone().unwrap_or_default());
        self.assistant.round = None;
        self.assistant.error = None;
        self.ask_assistant(move |c| match chat {
            Some(id) => c.say(&id, &text).map(|()| Some(id)),
            None => c.begin_chat(&text).map(|h| Some(h.id)),
        });
    }

    /// Goes on with the assistant: takes the server's answer, runs one tool, or asks again.
    /// Whether something is still to come.
    pub(crate) fn poll_assistant(&mut self) -> bool {
        if let Some(rx) = &self.assistant.asking {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => {}
                Ok(Ok(got)) => {
                    self.assistant.asking = None;
                    self.assistant_said(got);
                }
                Ok(Err(e)) => self.assistant_failed(e),
                Err(TryRecvError::Disconnected) => {
                    self.assistant_failed("The server's answer was lost".into());
                }
            }
        } else if self.assistant.round.is_some() {
            self.run_for_assistant();
        } else if self.assistant.again.is_some_and(|t| Instant::now() >= t) {
            let chat = self.assistant.chat.as_ref().map(|c| c.id.clone());
            self.ask_assistant(move |_| Ok(chat));
        }
        self.assistant.waiting()
    }

    fn assistant_failed(&mut self, e: String) {
        let a = &mut self.assistant;
        a.asking = None;
        a.error = Some(e);
    }

    fn assistant_said(&mut self, got: Got) {
        let a = &mut self.assistant;
        a.overview = Some(got.overview);
        a.error = None;
        let known = a.chat.as_ref().map(|c| c.entries.len());
        if let Some(c) = &got.chat {
            if a.follows.as_deref() == Some("") {
                a.follows = Some(c.id.clone());
            }
            // It is typed no longer once the server has it.
            if a.follows.as_ref() == Some(&c.id)
                && c.entries[known.unwrap_or(0).min(c.entries.len())..]
                    .iter()
                    .any(|e| matches!(e, Entry::Person(t) if t.trim() == a.draft.trim()))
            {
                a.draft.clear();
            }
            match &c.waits {
                Waits::Assistant => a.again = Some(Instant::now() + EVERY),
                Waits::Program(calls) if a.follows.as_ref() == Some(&c.id) => {
                    a.round = Some(Round {
                        chat: c.id.clone(),
                        calls: calls.iter().cloned().collect(),
                        results: Vec::new(),
                        held: None,
                    });
                }
                Waits::Program(_) | Waits::Person => {}
            }
        }
        a.chat = got.chat;
    }

    /// Runs the next call of the round, or sends the results when none is left.
    fn run_for_assistant(&mut self) {
        let Some(mut round) = self.assistant.round.take() else {
            return;
        };
        if round.held.is_some() {
            self.assistant.round = Some(round);
            return;
        }
        let Some(call) = round.calls.front().cloned() else {
            let Round { chat, results, .. } = round;
            self.ask_assistant(move |c| c.give_results(&chat, &results).map(|()| Some(chat)));
            return;
        };
        match self.call_for_assistant(&call) {
            Ok(r) => {
                round.calls.pop_front();
                round.results.push(r);
            }
            Err(Some(held)) => round.held = Some(held),
            // Another agent's batch is running: it is this call's turn afterwards.
            Err(None) => {}
        }
        self.assistant.round = Some(round);
    }

    /// The result of `call`; the call held for the user's word, or nothing yet.
    fn call_for_assistant(&mut self, call: &Call) -> Result<CallResult, Option<Held>> {
        let text = |name: &str| call.arguments[name].as_str().unwrap_or("").to_string();
        let message = match call.name.as_str() {
            FIND_TOOLS => {
                let found = Value::from(self.find_tools(&text("words")));
                return Ok(result(&call.id, found.to_string(), false));
            }
            RUN_TOOL if text("name") == "batch" => {
                let why = "Call the tools one after the other".to_string();
                return Ok(result(&call.id, why, true));
            }
            RUN_TOOL => {
                let arguments = match &call.arguments["arguments"] {
                    Value::Null => json!({}),
                    a => a.clone(),
                };
                json!({"jsonrpc": "2.0", "id": call.id, "method": "tools/call",
                    "params": {"name": text("name"), "arguments": arguments}})
            }
            READ_RESOURCE => json!({"jsonrpc": "2.0", "id": call.id, "method": "resources/read",
                "params": {"uri": text("uri")}}),
            other => {
                return Ok(result(&call.id, format!("There is no tool {other}"), true));
            }
        };
        let reply = self.mcp_message(&caller(), &message);
        Self::for_assistant(&call.id, reply)
    }

    fn for_assistant(id: &str, reply: Reply) -> Result<CallResult, Option<Held>> {
        match reply {
            Reply::Answer(a) => {
                let (text, failed) = text_of(&a);
                Ok(result(id, text, failed))
            }
            Reply::Ask(held) => Err(Some(held)),
            Reply::Later(_) => Err(None),
            Reply::Nothing | Reply::Running => Ok(result(id, "It gave no answer".into(), true)),
        }
    }

    /// The user's word on the call the assistant waits with.
    pub(crate) fn answer_assistant(&mut self, allow: bool) {
        let Some(held) = self.assistant.round.as_mut().and_then(|r| r.held.take()) else {
            return;
        };
        let reply = self.answer_held(&held, allow);
        let Some(round) = &mut self.assistant.round else {
            return;
        };
        let Some(call) = round.calls.front() else {
            return;
        };
        match Self::for_assistant(&call.id, reply) {
            Ok(r) => {
                round.calls.pop_front();
                round.results.push(r);
            }
            Err(Some(held)) => round.held = Some(held),
            // It is asked once more when the batch has ended.
            Err(None) => {}
        }
    }

    /// The tools the assistant may run whose name or description has the most of `words`,
    /// those that have them in the name first.
    pub(crate) fn find_tools(&self, words: &str) -> Vec<Value> {
        let words: Vec<String> = words
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.len() > 1)
            .map(String::from)
            .collect();
        let may = |t: &Value| {
            t["name"] != "batch"
                && t["profile"]
                    .as_str()
                    .and_then(Effect::of)
                    .is_some_and(|e| e <= Effect::Edit)
        };
        let mut found: Vec<(usize, Value)> = self
            .tool_catalogue()
            .into_iter()
            .filter(may)
            .filter_map(|t| {
                let low = |k: &str| t[k].as_str().unwrap_or("").to_lowercase();
                let (name, about) = (
                    format!("{} {}", low("name"), low("title")),
                    low("description"),
                );
                let hits: usize = words
                    .iter()
                    .map(|w| 3 * usize::from(name.contains(w)) + usize::from(about.contains(w)))
                    .sum();
                (hits > 0).then(|| {
                    let tool = json!({"name": t["name"], "description": t["description"],
                        "arguments": t["inputSchema"]});
                    (hits, tool)
                })
            })
            .collect();
        found.sort_by_key(|f| std::cmp::Reverse(f.0));
        found.into_iter().take(FOUND).map(|f| f.1).collect()
    }
}

/// The button that opens the assistant from another window, for members who have one.
pub fn button(state: &mut AppState, ui: &mut egui::Ui) {
    if !state.services.info.as_ref().is_some_and(|i| i.assistant) {
        return;
    }
    let text = state.i18n.tr("Assistant…").to_string();
    if ui.button(text).clicked() {
        state.open_assistant();
    }
}

/// What the user did in the window.
enum Did {
    Show(Option<String>),
    Send,
    Stop,
    Rename(String),
    Delete,
    Answer(bool),
    GoOn,
    Settings,
    Refresh,
    SignIn,
}

pub fn window(state: &mut AppState, ctx: &egui::Context) {
    // A chat goes on while the window is closed; a question opens it again.
    if state.poll_assistant() {
        ctx.request_repaint_after(Duration::from_millis(100));
    }
    if state.assistant.question().is_some() {
        state.assistant.open = true;
    }
    if !state.assistant.open {
        return;
    }
    let i = state.i18n.clone();
    let mut open = true;
    let mut did = None;
    let connected = load_connection(&state.config.root).is_some();
    let a = &mut state.assistant;
    egui::Window::new(i.tr("Assistant"))
        .id(egui::Id::unique("assistant"))
        .open(&mut open)
        .default_size([760.0, 540.0])
        .min_size([420.0, 260.0])
        .show(ctx, |ui| {
            if !connected {
                ui.label(i.tr("Nobody is signed in."));
                if ui.button(i.tr("Sign in…")).clicked() {
                    did = Some(Did::SignIn);
                }
                return;
            }
            egui::Panel::left("assistant_chats")
                .default_size(190.0)
                .show(ui, |ui| chats(ui, &i, a, &mut did));
            egui::CentralPanel::default().show(ui, |ui| match (&a.overview, &a.chat) {
                (None, _) => {
                    if let Some(e) = &a.error {
                        ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
                    } else {
                        ui.spinner();
                    }
                }
                (Some(o), None) if o.availability != Availability::Ready => {
                    ui.label(i.tr(why_not(o.availability)));
                }
                _ => conversation(ui, &i, a, &mut did),
            });
        });
    state.assistant.open = open;
    if let Some(did) = did {
        act(state, did);
    }
}

fn why_not(a: Availability) -> &'static str {
    match a {
        Availability::CompanyOnly => "The assistant works in company organizations.",
        Availability::NotOffered => "This server has no assistant.",
        Availability::NoKey | Availability::Ready => {
            "The assistant needs a key of an AI service, which an administrator of the organization enters."
        }
    }
}

fn act(state: &mut AppState, did: Did) {
    let chat = state.assistant.chat.as_ref().map(|c| c.id.clone());
    match (did, chat) {
        (Did::Show(id), _) => state.show_chat(id),
        (Did::Send, _) => state.send_to_assistant(),
        (Did::Stop, Some(id)) => {
            state.assistant.round = None;
            state.ask_assistant(move |c| c.stop_chat(&id).map(|()| Some(id)));
        }
        (Did::Rename(title), Some(id)) => {
            state.assistant.title = None;
            state.ask_assistant(move |c| c.rename_chat(&id, &title).map(|()| Some(id)));
        }
        (Did::Delete, Some(id)) => {
            state.show_chat(None);
            state.ask_assistant(move |c| c.delete_chat(&id).map(|()| None));
        }
        (Did::Answer(allow), _) => state.answer_assistant(allow),
        (Did::GoOn, Some(id)) => {
            state.assistant.follows = Some(id.clone());
            state.ask_assistant(move |_| Ok(Some(id)));
        }
        (Did::Settings, _) => {
            let Some(c) = load_connection(&state.config.root) else {
                return;
            };
            let url = format!("{}{PAGE}", c.url.trim_end_matches('/'));
            if let Err(e) = state.open_sign_in_page("", &url) {
                state.report_error(e);
            }
        }
        (Did::Refresh, chat) => state.ask_assistant(move |_| Ok(chat)),
        (Did::SignIn, _) => state.services.dashboard = true,
        (Did::Stop | Did::Rename(_) | Did::Delete | Did::GoOn, None) => {}
    }
}

fn chats(ui: &mut egui::Ui, i: &I18n, a: &Assistant, did: &mut Option<Did>) {
    let Some(o) = &a.overview else {
        return;
    };
    let open = a.chat.as_ref().map(|c| &c.id);
    if o.availability == Availability::Ready
        && ui
            .selectable_label(open.is_none(), format!("+ {}", i.tr("New chat")))
            .clicked()
    {
        *did = Some(Did::Show(None));
    }
    ui.horizontal(|ui| {
        if ui.small_button(i.tr("Refresh")).clicked() {
            *did = Some(Did::Refresh);
        }
        if o.manages && ui.small_button(i.tr("Settings…")).clicked() {
            *did = Some(Did::Settings);
        }
    });
    ui.separator();
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            for c in &o.chats {
                if ui.selectable_label(open == Some(&c.id), &c.title).clicked() {
                    *did = Some(Did::Show(Some(c.id.clone())));
                }
            }
        });
}

fn conversation(ui: &mut egui::Ui, i: &I18n, a: &mut Assistant, did: &mut Option<Did>) {
    let busy = a.waiting();
    egui::Panel::bottom("assistant_message").show(ui, |ui| {
        writer(ui, i, a, busy, did);
    });
    egui::CentralPanel::default().show(ui, |ui| {
        let Some(chat) = &a.chat else {
            egui::ScrollArea::vertical()
                .id_salt("assistant_prompts")
                .auto_shrink(false)
                .show(ui, |ui| prompts(ui, i, &mut a.draft));
            return;
        };
        ui.horizontal_wrapped(|ui| match &mut a.title {
            Some(t) => {
                ui.add(egui::TextEdit::singleline(t).char_limit(LONGEST_TITLE));
                if ui.button(i.tr("Rename")).clicked() && !t.trim().is_empty() {
                    *did = Some(Did::Rename(t.trim().into()));
                }
                if ui.button(i.tr("Cancel")).clicked() {
                    a.title = None;
                }
            }
            None if a.deleting => {
                ui.label(i.tr("Delete this chat and all its messages?"));
                if ui.button(i.tr("Delete")).clicked() {
                    *did = Some(Did::Delete);
                }
                if ui.button(i.tr("Cancel")).clicked() {
                    a.deleting = false;
                }
            }
            None => {
                ui.heading(&chat.title);
                if ui.small_button(i.tr("Rename…")).clicked() {
                    a.title = Some(chat.title.clone());
                }
                a.deleting = ui.small_button(i.tr("Delete…")).clicked();
            }
        });
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt(("assistant_entries", &chat.id))
            .auto_shrink(false)
            .stick_to_bottom(true)
            .show(ui, |ui| {
                for e in &chat.entries {
                    entry(ui, i, e);
                }
                if let Some(e) = &chat.error {
                    ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
                }
            });
    });
}

/// One entry, as text only: a link or picture could carry data away.
fn entry(ui: &mut egui::Ui, i: &I18n, e: &Entry) {
    match e {
        Entry::Tool(name) => {
            ui.weak(i.tr("Tool: {}").replace("{}", name));
        }
        Entry::Person(text) => {
            egui::Frame::group(ui.style())
                .fill(ui.visuals().faint_bg_color)
                .show(ui, |ui| {
                    ui.weak(i.tr("You"));
                    ui.add(egui::Label::new(text).wrap().selectable(true));
                });
        }
        Entry::Assistant(text) => {
            ui.weak(i.tr("Assistant"));
            ui.add(egui::Label::new(text).wrap().selectable(true));
        }
    }
    ui.add_space(6.0);
}

/// The ready-made prompts: one puts its text into the message.
fn prompts(ui: &mut egui::Ui, i: &I18n, draft: &mut String) {
    let mut area = "";
    let mut groups: Vec<(&str, Vec<_>)> = Vec::new();
    for p in &PROMPTS {
        if p.area != area {
            area = p.area;
            groups.push((area, Vec::new()));
        }
        if let Some(g) = groups.last_mut() {
            g.1.push(p);
        }
    }
    for (area, list) in groups {
        ui.strong(i.tr(area));
        ui.horizontal_wrapped(|ui| {
            for p in list {
                if ui
                    .button(i.tr(p.title))
                    .on_hover_text(i.tr(p.text))
                    .clicked()
                {
                    *draft = i.tr(p.text).into();
                }
            }
        });
        ui.add_space(6.0);
    }
}

/// Takes a plain Enter out of the input. The event's own modifiers count: `consume_key` goes by
/// those of the frame, in which a quick Ctrl is released again.
fn take_enter(input: &mut egui::InputState) -> bool {
    let before = input.events.len();
    input.events.retain(|e| {
        !matches!(e, egui::Event::Key { key: egui::Key::Enter, pressed: true, modifiers, .. }
            if modifiers.is_none())
    });
    input.events.len() < before
}

fn writer(ui: &mut egui::Ui, i: &I18n, a: &mut Assistant, busy: bool, did: &mut Option<Did>) {
    ui.add_space(4.0);
    if let Some(e) = &a.error {
        ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
    }
    if let Some(q) = a.question() {
        ui.label(q);
        ui.horizontal(|ui| {
            if ui.button(i.tr("Allow")).clicked() {
                *did = Some(Did::Answer(true));
            }
            if ui.button(i.tr("Refuse")).clicked() {
                *did = Some(Did::Answer(false));
            }
        });
        return;
    }
    if !busy && matches!(a.chat.as_ref().map(|c| &c.waits), Some(Waits::Program(_))) {
        ui.label(i.tr("The assistant wants to go on with tools of the program, on the project that is open here."));
        ui.horizontal(|ui| {
            if ui.button(i.tr("Go on")).clicked() {
                *did = Some(Did::GoOn);
            }
            if ui.button(i.tr("Stop")).clicked() {
                *did = Some(Did::Stop);
            }
        });
        return;
    }
    let id = egui::Id::unique("assistant_text");
    // Enter sends; Ctrl+Enter breaks the line, as in every field of several lines.
    let enter = !busy && ui.memory(|m| m.has_focus(id)) && ui.input_mut(take_enter);
    egui::ScrollArea::vertical()
        .id_salt("assistant_text_scroll")
        .max_height(120.0)
        .show(ui, |ui| {
            let r = ui.add(
                crate::widgets::multiline(&mut a.draft)
                    .id(id)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY)
                    .hint_text(i.tr("Ask the assistant")),
            );
            let name = i.tr("Message to the assistant").to_string();
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, &name));
        });
    ui.horizontal(|ui| {
        let ready = !busy && !a.draft.trim().is_empty();
        let send = ui
            .add_enabled(ready, egui::Button::new(i.tr("Send")))
            .clicked();
        if send || (enter && ready) {
            *did = Some(Did::Send);
        }
        if busy {
            ui.spinner();
            if a.chat.is_some() && ui.button(i.tr("Stop")).clicked() {
                *did = Some(Did::Stop);
            }
        }
    });
    ui.add(
        egui::Label::new(
            egui::RichText::new(i.tr("The assistant can be wrong: check what it says. Your messages, and what it reads of your project and on the server, go to the AI service your organization chose."))
                .small()
                .weak(),
        )
        .wrap(),
    );
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    r.register(
        ActionDef::new(
            "tools.assistant",
            "Assistant…",
            "Ask the organization's AI assistant about the project and the data on the server, and have it change the project",
        )
        .ui_only(),
        |s: &mut AppState, _| {
            s.open_assistant();
            Ok::<(), ActionError>(())
        },
    );
}
