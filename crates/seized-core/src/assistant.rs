//! The assistant of the online services (CLD-008, ADR-0323): what the server, its pages and
//! the program say to each other about chats, and the library of prompts.

use serde::{Deserialize, Serialize};

/// Below [`crate::cloud::API`].
pub const PATH: &str = "/assistant";

/// Messages a member may send a day when the organization has set nothing else.
pub const PER_DAY: u32 = 100;
/// The longest message, in bytes.
pub const LONGEST: usize = 100_000;
/// The longest result of a tool; what is longer is cut, and the assistant told.
pub const LONGEST_RESULT: usize = 60_000;
/// The longest title of a chat, in characters.
pub const LONGEST_TITLE: usize = 100;

/// Whether the caller can use the assistant, and if not, what is missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Availability {
    Ready,
    /// Free organizations have none.
    CompanyOnly,
    /// The server's operator allows no AI service.
    NotOffered,
    /// No administrator has entered the organization's key.
    NoKey,
}

/// `GET /assistant`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Overview {
    pub availability: Availability,
    /// Whether the caller may change the [`Settings`].
    pub manages: bool,
    /// The caller's chats, the last used first.
    pub chats: Vec<ChatHead>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatHead {
    pub id: String,
    pub title: String,
    /// When something was last said, in seconds since 1970.
    pub changed: i64,
}

/// The organization's settings (`GET /assistant/settings`). The key itself is never told.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// The AI service, one of `services`.
    pub service: String,
    /// Those the operator allows.
    pub services: Vec<String>,
    pub model: String,
    pub has_key: bool,
    pub per_day: u32,
}

/// `PUT /assistant/settings`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsEdit {
    pub service: String,
    pub model: String,
    pub per_day: u32,
    /// A new key; none keeps the old one, an empty one removes it.
    #[serde(default)]
    pub key: Option<String>,
}

/// `POST /assistant/chats`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewChat {
    /// The desktop program asks: the assistant can also use its tools.
    #[serde(default)]
    pub program: bool,
    pub text: String,
}

/// `POST /assistant/chats/{id}/messages`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Say {
    pub text: String,
}

/// `PUT /assistant/chats/{id}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Title {
    pub title: String,
}

/// What a chat waits for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Waits {
    /// The person's next message.
    Person,
    /// The assistant's answer.
    Assistant,
    /// The program's results of these calls.
    Program(Vec<Call>),
}

/// A tool the assistant wants the program to run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Call {
    pub id: String,
    pub name: String,
    pub arguments: serde_json::Value,
}

/// `POST /assistant/chats/{id}/results`: one for each [`Call`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallResult {
    pub id: String,
    pub text: String,
    #[serde(default)]
    pub failed: bool,
}

/// `GET /assistant/chats/{id}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chat {
    pub id: String,
    pub title: String,
    pub waits: Waits,
    /// Why the last answer did not come.
    pub error: Option<String>,
    pub entries: Vec<Entry>,
}

/// A line of a chat as people see it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Entry {
    Person(String),
    Assistant(String),
    /// A tool the assistant used.
    Tool(String),
}

/// The tools the program runs for the assistant. They lead to all of the program's own
/// tools for agents (ADR-0202), which are too many to describe in every request.
pub const FIND_TOOLS: &str = "find_tools";
pub const RUN_TOOL: &str = "run_tool";
pub const READ_RESOURCE: &str = "read_resource";

/// A ready-made prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Prompt {
    pub area: &'static str,
    pub title: &'static str,
    pub text: &'static str,
    /// It needs the program: the pages do not offer it.
    pub program: bool,
}

const fn prompt(
    area: &'static str,
    title: &'static str,
    text: &'static str,
    program: bool,
) -> Prompt {
    Prompt {
        area,
        title,
        text,
        program,
    }
}

/// The library of prompts, by area.
pub const PROMPTS: [Prompt; 14] = [
    prompt(
        "Project",
        "Summarize the project",
        "Summarize the open project: its pages, its main devices and what it does.",
        true,
    ),
    prompt(
        "Project",
        "Check and explain",
        "Run the project checks. Explain the most important messages and how to solve them. Change nothing yet.",
        true,
    ),
    prompt(
        "Project",
        "Find devices without a part",
        "List the devices of the open project that have no part assigned, by page.",
        true,
    ),
    prompt(
        "Schematic",
        "Draw a motor starter",
        "Draw a direct-on-line motor starter on a new page with the project's own macros and symbols. Tell me your plan before you begin.",
        true,
    ),
    prompt(
        "Schematic",
        "Explain this page",
        "Explain what the circuit on the open page does, device by device.",
        true,
    ),
    prompt(
        "Schematic",
        "Document a PLC card",
        "Document the inputs and outputs of a PLC card on schematic pages. Ask me which card.",
        true,
    ),
    prompt(
        "Data management",
        "Find a file",
        "Which files do we have in data management, and which changed last?",
        false,
    ),
    prompt(
        "Data management",
        "List the parts databases",
        "Which parts databases are on the server, and how many parts does each hold?",
        false,
    ),
    prompt(
        "Parts catalog",
        "Find a suitable part",
        "Find a contactor for a 7.5 kW motor at 400 V with a 24 V DC coil in the parts catalog, and give the reasons for your choice.",
        false,
    ),
    prompt(
        "Parts catalog",
        "Find an alternative",
        "Find alternatives in the parts catalog to a part whose number I will give you, and list the differences.",
        false,
    ),
    prompt(
        "Parts library",
        "Show what is not released",
        "Which elements of our parts library are drafts, and what do they lack for a release?",
        false,
    ),
    prompt(
        "Project viewer",
        "Search a published project",
        "Which projects are published in the viewer? Then search the one I name for a device I name.",
        false,
    ),
    prompt(
        "Project viewer",
        "Summarize the comments",
        "Summarize the open comments on a published project I will name.",
        false,
    ),
    prompt(
        "Production",
        "Show the state of the orders",
        "Which production orders are open, and how far is each?",
        false,
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompts_stand_by_area_and_have_titles_of_their_own() {
        let mut areas: Vec<&str> = PROMPTS.iter().map(|p| p.area).collect();
        areas.dedup();
        let mut unique = areas.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(areas.len(), unique.len(), "each area is in one place");
        let mut titles: Vec<&str> = PROMPTS.iter().map(|p| p.title).collect();
        titles.sort_unstable();
        titles.dedup();
        assert_eq!(titles.len(), PROMPTS.len());
    }
}
