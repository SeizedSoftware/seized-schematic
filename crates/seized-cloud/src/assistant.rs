//! The assistant's chats (CLD-008, ADR-0323).

use seized_core::assistant::{CallResult, Chat, ChatHead, NewChat, Overview, PATH, Say, Title};

use crate::Client;

fn at(chat: &str) -> String {
    format!("{PATH}/chats/{chat}")
}

impl Client {
    /// Whether there is an assistant for this member, and the member's chats.
    pub fn assistant(&self) -> Result<Overview, String> {
        self.get(PATH)
    }

    pub fn chat(&self, id: &str) -> Result<Chat, String> {
        self.get(&at(id))
    }

    /// Begins a chat with `text` in which the assistant may ask for the program's tools.
    pub fn begin_chat(&self, text: &str) -> Result<ChatHead, String> {
        self.post(
            &format!("{PATH}/chats"),
            &NewChat {
                program: true,
                text: text.into(),
            },
        )
    }

    pub fn say(&self, chat: &str, text: &str) -> Result<(), String> {
        let path = format!("{}/messages", at(chat));
        self.post_done(&path, &Say { text: text.into() })
    }

    /// What the program's tools answered to the calls chat `chat` waits for.
    pub fn give_results(&self, chat: &str, results: &[CallResult]) -> Result<(), String> {
        self.post_done(&format!("{}/results", at(chat)), &results)
    }

    pub fn stop_chat(&self, chat: &str) -> Result<(), String> {
        self.post_done(&format!("{}/stop", at(chat)), &())
    }

    pub fn rename_chat(&self, chat: &str, title: &str) -> Result<(), String> {
        let title = Title {
            title: title.into(),
        };
        let body = serde_json::to_vec(&title).map_err(|e| e.to_string())?;
        Self::done(
            self.transport
                .send("PUT", &at(chat), &self.token, Some(body))?,
        )
    }

    pub fn delete_chat(&self, chat: &str) -> Result<(), String> {
        self.delete(&at(chat))
    }
}
