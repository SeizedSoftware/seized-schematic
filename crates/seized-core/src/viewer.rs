//! The web project viewer's published form and rules (T9.14, ADR-0147; spec CLD-070 …
//! CLD-077): the form of a project version, the full-text search over its pages, the
//! keyboard shortcuts, the display options and the license tiers.

use serde::{Deserialize, Serialize};

/// One page of a published version: its name, its drawing as SVG and its texts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormPage {
    pub name: String,
    pub svg: String,
    pub texts: Vec<String>,
}

/// A published project version (ADR-0147): its pages in order and its 3D layout as glTF.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Form {
    pub project: String,
    pub pages: Vec<FormPage>,
    /// The 3D layouts, one glTF document per layout space (ADR-0152).
    #[serde(default)]
    pub models: Vec<FormModel>,
}

/// A layout space of a published version as glTF (CLD-082, ADR-0152).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormModel {
    pub name: String,
    pub gltf: String,
}

/// A version of a viewer project (CLD-074).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Version {
    pub number: i64,
    pub created: i64,
    pub author: String,
}

/// A project in the web viewer (CLD-074), seen as its data-management item is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewerProject {
    pub id: String,
    /// The data-management project item it belongs to.
    pub item: String,
    pub name: String,
    /// Newest first: the first is the current version, the others the older versions.
    pub versions: Vec<Version>,
}

impl ViewerProject {
    /// The current version: the newest.
    pub fn current(&self) -> Option<&Version> {
        self.versions.first()
    }

    /// The older versions (CLD-074).
    pub fn older(&self) -> &[Version] {
        self.versions.get(1..).unwrap_or(&[])
    }
}

/// A page the search found and its matching texts (CLD-072).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hit {
    /// The page's place in the form, from 0.
    pub page: usize,
    pub name: String,
    pub texts: Vec<String>,
}

/// Full-text search (CLD-072): pages only, a substring, case-insensitive, no wildcards.
/// Every page with a match, in page order, so the search can go on after the first.
pub fn search(form: &Form, text: &str) -> Vec<Hit> {
    let wanted = text.trim().to_lowercase();
    if wanted.is_empty() {
        return Vec::new();
    }
    form.pages
        .iter()
        .enumerate()
        .filter_map(|(k, p)| {
            let texts: Vec<String> = p
                .texts
                .iter()
                .filter(|t| t.to_lowercase().contains(&wanted))
                .cloned()
                .collect();
            (!texts.is_empty()).then(|| Hit {
                page: k,
                name: p.name.clone(),
                texts,
            })
        })
        .collect()
}

/// The license tier of an organization's viewer (CLD-070).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Tier {
    /// The sample project only: nothing is added.
    Demo,
    /// Its own projects.
    #[default]
    Free,
}

impl Tier {
    pub fn label(self) -> &'static str {
        match self {
            Tier::Demo => "demo",
            Tier::Free => "free",
        }
    }

    pub fn of(s: &str) -> Option<Tier> {
        match s.trim().to_lowercase().as_str() {
            "demo" => Some(Tier::Demo),
            "free" => Some(Tier::Free),
            _ => None,
        }
    }

    /// Whether projects may be added (CLD-070 AC: not in the demo tier).
    pub fn may_add(self) -> bool {
        self == Tier::Free
    }
}

/// A viewer command a key runs (CLD-073).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Command {
    Projects,
    Pages,
    Model3d,
    Devices,
    RedLinings,
    GreenLinings,
    CloseSelection,
    OpenSelection,
    NextPage,
    PreviousPage,
    Search,
    ToggleMarkups,
    ToggleLineWidth,
    ZoomIn,
    ZoomOut,
    Zoom100,
    FullScreen,
    Undo,
    Redo,
    RedArea,
    GreenArea,
}

/// A key and its modifiers, as the browser names keys (`KeyboardEvent.key`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shortcut {
    pub key: String,
    #[serde(default)]
    pub alt: bool,
    #[serde(default)]
    pub ctrl: bool,
    pub command: Command,
}

/// The viewer's keyboard shortcuts (CLD-073), served to the browser as they are here.
pub fn shortcuts() -> Vec<Shortcut> {
    let k = |key: &str, command| Shortcut {
        key: key.into(),
        alt: false,
        ctrl: false,
        command,
    };
    let alt = |key: &str, command| Shortcut {
        alt: true,
        ..k(key, command)
    };
    let ctrl = |key: &str, command| Shortcut {
        ctrl: true,
        ..k(key, command)
    };
    vec![
        k("1", Command::Projects),
        k("2", Command::Pages),
        k("3", Command::Model3d),
        k("4", Command::Devices),
        k("5", Command::RedLinings),
        k("6", Command::GreenLinings),
        k("Escape", Command::CloseSelection),
        k("Enter", Command::OpenSelection),
        k("PageDown", Command::NextPage),
        k("PageUp", Command::PreviousPage),
        alt("s", Command::Search),
        k("u", Command::ToggleMarkups),
        k("w", Command::ToggleLineWidth),
        k("+", Command::ZoomIn),
        k("-", Command::ZoomOut),
        k("*", Command::Zoom100),
        k("f", Command::FullScreen),
        ctrl("z", Command::Undo),
        ctrl("y", Command::Redo),
        alt("r", Command::RedArea),
        alt("g", Command::GreenArea),
    ]
}

/// The command `key` runs with `alt` and `ctrl` held, if any (CLD-073).
pub fn command_for(key: &str, alt: bool, ctrl: bool) -> Option<Command> {
    shortcuts()
        .into_iter()
        .find(|s| s.key.eq_ignore_ascii_case(key) && s.alt == alt && s.ctrl == ctrl)
        .map(|s| s.command)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(name: &str, texts: &[&str]) -> FormPage {
        FormPage {
            name: name.into(),
            svg: String::new(),
            texts: texts.iter().map(|t| t.to_string()).collect(),
        }
    }

    #[test]
    fn search_finds_substrings_case_insensitively_on_every_page() {
        // CLD-072 AC: searching "x1" finds "X1.2".
        let form = Form {
            project: "P".into(),
            pages: vec![
                page("1", &["-X1.2", "-K1"]),
                page("2", &["-Q1"]),
                page("3", &["Terminal X1"]),
            ],
            models: Vec::new(),
        };
        let hits = search(&form, "x1");
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].texts, vec!["-X1.2"]);
        assert_eq!(hits[1].page, 2);
        // No wildcards: a star is a character like any other.
        assert!(search(&form, "x*").is_empty());
        assert!(search(&form, " ").is_empty());
    }

    #[test]
    fn shortcuts_and_tiers() {
        // CLD-073 AC: pressing 3 opens the 3D area.
        assert_eq!(command_for("3", false, false), Some(Command::Model3d));
        assert_eq!(command_for("S", true, false), Some(Command::Search));
        assert_eq!(command_for("z", false, true), Some(Command::Undo));
        assert_eq!(command_for("z", false, false), None);
        // No key runs two commands.
        let all = shortcuts();
        for (k, a) in all.iter().enumerate() {
            for b in &all[k + 1..] {
                assert!(
                    !(a.key.eq_ignore_ascii_case(&b.key) && a.alt == b.alt && a.ctrl == b.ctrl),
                    "{a:?} and {b:?}"
                );
            }
        }
        // CLD-070 AC: the demo tier adds nothing.
        assert!(!Tier::Demo.may_add() && Tier::Free.may_add());
        assert_eq!(Tier::of("Demo"), Some(Tier::Demo));
    }
}
