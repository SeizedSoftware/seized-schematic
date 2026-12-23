//! Project groups (T2.27; spec UI-046): five groups a project can belong to, each with a
//! colour that marks its projects' navigators, settings and editors when activated, and up to
//! ten additional navigators, each for the projects of one group.

use serde::{Deserialize, Serialize};

/// How many groups there are; the first two have fixed names.
pub const GROUPS: usize = 5;
/// How many additional navigators can be defined.
pub const NAVIGATORS: usize = 10;
/// The user setting holding the definitions, and the project setting naming its group.
pub const SETTING: &str = "user.display.project_groups";
pub const PROJECT_SETTING: &str = "project.display.group";

/// The names of the predefined groups.
pub const FIXED: [&str; 2] = ["Schematic projects", "Macro projects"];

/// One group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Group {
    /// Its name (the first two are fixed).
    #[serde(default)]
    pub name: String,
    /// Palette colour (UI-039).
    #[serde(default)]
    pub color: u8,
    /// Its projects are marked with the colour.
    #[serde(default)]
    pub colored: bool,
}

/// What an additional navigator shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavigatorType {
    /// The page navigator (the only kind so far; device and other navigators come with
    /// their data).
    Pages,
}

/// An additional navigator: its type and the group whose projects it shows (1 to 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Navigator {
    pub kind: NavigatorType,
    pub group: u8,
}

/// The definitions (User > Display > Project groups).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectGroups {
    pub groups: Vec<Group>,
    #[serde(default)]
    pub navigators: Vec<Navigator>,
}

impl Default for ProjectGroups {
    fn default() -> Self {
        // Colours from the reduced palette, switched off until the user activates them.
        let colors = [3u8, 5, 1, 6, 2];
        ProjectGroups {
            groups: (0..GROUPS)
                .map(|k| Group {
                    name: FIXED.get(k).map(|n| n.to_string()).unwrap_or_default(),
                    color: colors[k],
                    colored: false,
                })
                .collect(),
            navigators: Vec::new(),
        }
    }
}

impl ProjectGroups {
    /// The definitions stored in the setting; missing or damaged text gives the defaults,
    /// and the shape is put right (five groups, fixed names, at most ten navigators of
    /// existing groups).
    pub fn parse(text: &str) -> ProjectGroups {
        let mut g: ProjectGroups = serde_json::from_str(text).unwrap_or_default();
        let defaults = ProjectGroups::default();
        g.groups.truncate(GROUPS);
        while g.groups.len() < GROUPS {
            g.groups.push(defaults.groups[g.groups.len()].clone());
        }
        for (k, name) in FIXED.iter().enumerate() {
            g.groups[k].name = name.to_string();
        }
        g.navigators
            .retain(|n| (1..=GROUPS as u8).contains(&n.group));
        g.navigators.truncate(NAVIGATORS);
        g
    }

    pub fn to_text(&self) -> String {
        serde_json::to_string(self).expect("project groups serialize")
    }

    /// Group `n` (1 to 5), if it exists.
    pub fn group(&self, n: i64) -> Option<&Group> {
        usize::try_from(n)
            .ok()
            .filter(|n| *n >= 1)
            .and_then(|n| self.groups.get(n - 1))
    }

    /// The colour marking projects of group `n`, when the group's colour is activated.
    pub fn color_of(&self, n: i64) -> Option<u8> {
        self.group(n).filter(|g| g.colored).map(|g| g.color)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_keep_five_rows_fixed_names_and_valid_navigators() {
        let mut g = ProjectGroups::default();
        g.groups[2].name = "Pumps".into();
        g.groups[2].colored = true;
        g.groups[2].color = 1;
        g.groups[0].name = "renamed".into();
        g.navigators = vec![
            Navigator {
                kind: NavigatorType::Pages,
                group: 3,
            },
            Navigator {
                kind: NavigatorType::Pages,
                group: 9,
            },
        ];
        let back = ProjectGroups::parse(&g.to_text());
        assert_eq!(back.groups.len(), GROUPS);
        assert_eq!(back.groups[0].name, "Schematic projects", "fixed");
        assert_eq!(back.navigators.len(), 1, "only existing groups");
        // UI-046 acceptance (model): group 3 red and activated colours its projects.
        assert_eq!(back.color_of(3), Some(1));
        assert_eq!(back.color_of(4), None, "not activated");
        assert_eq!(back.color_of(0), None, "no group");
        assert_eq!(back.group(3).unwrap().name, "Pumps");
        assert_eq!(ProjectGroups::parse("not json"), ProjectGroups::default());
    }
}
