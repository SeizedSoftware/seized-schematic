//! What the improvement program sends (CLD-006, ADR-0322): counts and names of the program's
//! own parts. [`Report::check`] refuses whatever could be a text of the user, on both sides.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The path of the API it is sent to.
pub const PATH: &str = "/usage";

/// The most entries of one list.
const MOST: usize = 3000;

/// How often and how long something took.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Timing {
    pub count: u64,
    pub total_ms: u64,
    pub longest_ms: u64,
}

impl Timing {
    pub fn add(&mut self, ms: u64) {
        self.count += 1;
        self.total_ms += ms;
        self.longest_ms = self.longest_ms.max(ms);
    }
}

/// A project that was open, without anything that names it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Project {
    /// Differs from computer to computer for the same project.
    pub id: String,
    pub pages: u64,
    /// How many people had it open at once, at most.
    pub users: u64,
}

/// One session of the program.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    /// Drawn at random when the program first takes part.
    pub machine: String,
    pub version: String,
    /// `linux`, `macos` or `windows`, and its version.
    pub system: String,
    pub system_version: String,
    pub processor: String,
    pub processors: u64,
    /// Percent the display is scaled to.
    pub display_scale: u64,
    pub language: String,
    pub minutes: u64,
    /// The workspace's shape: `ribbon` or `menu`, and which panels are open.
    pub layout: Vec<String>,
    /// The modules that may be used.
    pub modules: Vec<String>,
    /// The settings that differ from what was delivered: their names, not their values.
    pub settings: Vec<String>,
    /// How often each command ran, by the way it was started (`ribbon`, `popup`, `keyboard` …).
    pub commands: BTreeMap<String, BTreeMap<String, u64>>,
    pub projects: Vec<Project>,
    pub timings: BTreeMap<String, Timing>,
}

/// Whether `text` has the form of a name the program gives: no spaces, no `@`, no path.
fn own_name(text: &str) -> bool {
    text.len() <= 80
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-+".contains(c))
}

impl Report {
    /// Refuses a report that holds something else than names of the program's own.
    pub fn check(&self) -> Result<(), String> {
        let one = [
            &self.machine,
            &self.version,
            &self.system,
            &self.system_version,
            &self.processor,
            &self.language,
        ];
        let lists = [&self.layout, &self.modules, &self.settings];
        let ways = self.commands.values().flat_map(|w| w.keys());
        let names = one
            .into_iter()
            .chain(lists.into_iter().flatten())
            .chain(self.commands.keys())
            .chain(ways)
            .chain(self.projects.iter().map(|p| &p.id))
            .chain(self.timings.keys());
        let many = lists.iter().any(|l| l.len() > MOST)
            || self.commands.len() > MOST
            || self.projects.len() > MOST
            || self.timings.len() > MOST;
        if many || self.machine.is_empty() || !names.into_iter().all(|n| own_name(n)) {
            return Err("This is no usage report".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_of_the_user_is_refused() {
        let good = Report {
            machine: "m".into(),
            commands: [("page.new".to_string(), [("ribbon".to_string(), 2)].into())].into(),
            ..Report::default()
        };
        good.check().unwrap();
        for text in [
            "Acme GmbH",
            "a@example.com",
            "C:\\Projects",
            "/home/ada",
            "ünit",
        ] {
            for r in [
                Report {
                    settings: vec![text.into()],
                    ..good.clone()
                },
                Report {
                    commands: [(text.to_string(), BTreeMap::new())].into(),
                    ..good.clone()
                },
                Report {
                    projects: vec![Project {
                        id: text.into(),
                        ..Project::default()
                    }],
                    ..good.clone()
                },
            ] {
                assert!(r.check().is_err(), "{text}");
            }
        }
    }
}
