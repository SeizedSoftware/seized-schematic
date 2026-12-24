//! Ribbon layout: tabs > command groups > commands, plus the quick access toolbar
//! (ADR-0006; spec UI-008, UI-010, UI-011, UI-028).
//!
//! Commands are action ids (ADR-0003), so the ribbon, the menu bar, shortcuts and the
//! find-command field all invoke the same actions. The default layout is code; what the user
//! changes is stored as a [`Customization`]: an overlay that names standard tabs and groups by
//! id instead of copying them. Commands added to a standard group in a later version
//! therefore appear for users who customized their ribbon, and standard groups cannot be
//! edited (commands go only into user-defined groups, UI-028).

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

/// Version of the customization file format. Files from a newer version are refused; from an
/// older one only user-defined tabs are taken (UI-028).
pub const FORMAT_VERSION: u32 = 1;

/// Prefix of the ids of user-defined tabs and groups.
pub const USER_PREFIX: &str = "user.";

pub fn is_user_id(id: &str) -> bool {
    id.starts_with(USER_PREFIX)
}

/// An action invocation: id plus fixed arguments (e.g. `page.new` with `type=overview`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Command {
    pub id: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub args: BTreeMap<String, String>,
}

impl Command {
    pub fn new(id: &str) -> Self {
        Self {
            id: id.to_string(),
            args: BTreeMap::new(),
        }
    }

    pub fn with(id: &str, args: &[(&str, &str)]) -> Self {
        Self {
            id: id.to_string(),
            args: args
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        }
    }
}

/// What a command in a user-defined group shows besides its label (UI-029): its own image
/// (an SVG file) instead of the action's icon, its tooltip's header and second line, and its
/// size.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Look {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tooltip: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// A large button over the height of the group, its label below its icon (NEWS-028).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub large: bool,
}

/// A command as placed in the ribbon, with an optional label replacing the action's label
/// (fixed-argument variants such as "Overview…", or a user's rename in a user group).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub command: Command,
    pub label: Option<String>,
    pub look: Look,
}

impl Entry {
    pub fn new(id: &str) -> Self {
        Self {
            command: Command::new(id),
            label: None,
            look: Look::default(),
        }
    }

    pub fn with(id: &str, args: &[(&str, &str)], label: &str) -> Self {
        Self {
            command: Command::with(id, args),
            label: Some(label.to_string()),
            look: Look::default(),
        }
    }
}

/// One control in a command group (UI-010 button kinds).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    Button(Entry),
    /// The main command on the button, more commands in the arrow list.
    Split {
        main: Entry,
        more: Vec<Entry>,
    },
    /// No command of its own: only groups the commands in its list.
    Dropdown {
        label: String,
        items: Vec<Entry>,
    },
}

impl Item {
    /// Whether it takes the whole height of its group.
    pub fn is_large(&self) -> bool {
        match self {
            Item::Button(e) | Item::Split { main: e, .. } => e.look.large,
            Item::Dropdown { .. } => false,
        }
    }

    /// Every command this control can run.
    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        let (first, rest): (Option<&Entry>, &[Entry]) = match self {
            Item::Button(e) => (Some(e), &[]),
            Item::Split { main, more } => (Some(main), more),
            Item::Dropdown { items, .. } => (None, items),
        };
        first.into_iter().chain(rest)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub id: String,
    pub title: String,
    pub items: Vec<Item>,
}

impl Group {
    /// Its controls in columns of at most `rows`; a large one has a column of its own.
    pub fn columns(&self, rows: usize) -> Vec<&[Item]> {
        self.items
            .chunk_by(|a, b| !a.is_large() && !b.is_large())
            .flat_map(|run| run.chunks(rows))
            .collect()
    }

    pub fn is_user(&self) -> bool {
        is_user_id(&self.id)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tab {
    pub id: String,
    pub title: String,
    /// Exists only while an editor is open (Insert, Edit, View; UI-008).
    pub context: bool,
    /// Switched off in the Customize dialog.
    pub hidden: bool,
    pub groups: Vec<Group>,
}

impl Tab {
    pub fn is_user(&self) -> bool {
        is_user_id(&self.id)
    }
}

/// Where a command is placed: tab and group titles, and whether the group is user-defined.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location {
    pub tab: String,
    pub group: String,
    pub user: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ribbon {
    pub tabs: Vec<Tab>,
}

impl Ribbon {
    /// All placed commands with their tab and group.
    pub fn entries(&self) -> impl Iterator<Item = (&Tab, &Group, &Entry)> {
        self.tabs.iter().flat_map(|t| {
            t.groups.iter().flat_map(move |g| {
                g.items
                    .iter()
                    .flat_map(move |i| i.entries().map(move |e| (t, g, e)))
            })
        })
    }

    /// Every place each command appears (find-command tooltips, UI-009).
    pub fn locations(&self) -> HashMap<Command, Vec<Location>> {
        let mut out: HashMap<Command, Vec<Location>> = HashMap::new();
        for (t, g, e) in self.entries() {
            out.entry(e.command.clone()).or_default().push(Location {
                tab: t.title.clone(),
                group: g.title.clone(),
                user: g.is_user(),
            });
        }
        out
    }

    /// Action ids used in the ribbon that `known` does not accept (layouts are checked by tests).
    pub fn unknown_actions(&self, known: impl Fn(&str) -> bool) -> Vec<String> {
        let mut out: Vec<String> = self
            .entries()
            .map(|(_, _, e)| e.command.id.clone())
            .filter(|id| !known(id))
            .collect();
        out.dedup();
        out
    }

    pub fn tab(&self, id: &str) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.id == id)
    }

    /// A user-defined id not used by any tab or group yet.
    pub fn new_user_id(&self) -> String {
        let used: HashSet<&str> = self
            .tabs
            .iter()
            .flat_map(|t| {
                std::iter::once(t.id.as_str()).chain(t.groups.iter().map(|g| g.id.as_str()))
            })
            .collect();
        (1..)
            .map(|n| format!("{USER_PREFIX}{n}"))
            .find(|id| !used.contains(id.as_str()))
            .expect("unbounded")
    }
}

/// A quick access toolbar button (UI-011). Default buttons can be hidden from the toolbar's
/// drop-down; added buttons are removed instead.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickAccessItem {
    pub id: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub args: BTreeMap<String, String>,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub visible: bool,
}

fn yes() -> bool {
    true
}

fn is_true(b: &bool) -> bool {
    *b
}

impl QuickAccessItem {
    pub fn new(command: Command) -> Self {
        Self {
            id: command.id,
            args: command.args,
            visible: true,
        }
    }

    pub fn command(&self) -> Command {
        Command {
            id: self.id.clone(),
            args: self.args.clone(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickAccess {
    /// Shown below the ribbon instead of at the left of the tab row.
    #[serde(default)]
    pub below: bool,
    #[serde(default, rename = "command")]
    pub items: Vec<QuickAccessItem>,
}

impl QuickAccess {
    pub fn contains(&self, command: &Command) -> bool {
        self.items.iter().any(|i| i.command() == *command)
    }
}

/// A command placed in a user-defined group, as stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandCustom {
    pub id: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub args: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, flatten)]
    pub look: Look,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupCustom {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Only for user-defined groups; a standard group's commands come from the defaults.
    #[serde(default, rename = "command", skip_serializing_if = "Vec::is_empty")]
    pub commands: Vec<CommandCustom>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabCustom {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    #[serde(default, rename = "group", skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<GroupCustom>,
}

/// The user's ribbon and quick access customization: the stored, exported and imported form
/// (TOML; ADR-0006). Empty parts mean "as delivered".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Customization {
    pub version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quick_access: Option<QuickAccess>,
    /// Every tab in display order, or empty when the ribbon is not customized.
    #[serde(default, rename = "tab", skip_serializing_if = "Vec::is_empty")]
    pub tabs: Vec<TabCustom>,
}

impl Default for Customization {
    fn default() -> Self {
        Self {
            version: FORMAT_VERSION,
            quick_access: None,
            tabs: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormatError {
    Parse(String),
    /// Written by a newer version of the program (UI-028).
    Newer(u32),
}

impl std::fmt::Display for FormatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FormatError::Parse(e) => write!(f, "not a ribbon file: {e}"),
            FormatError::Newer(v) => write!(
                f,
                "the file was written by a newer version (format {v}, this version reads up to {FORMAT_VERSION})"
            ),
        }
    }
}

impl std::error::Error for FormatError {}

impl Customization {
    pub fn is_empty(&self) -> bool {
        self.quick_access.is_none() && self.tabs.is_empty()
    }

    pub fn to_toml(&self) -> String {
        toml::to_string(self).expect("ribbon customization serializes")
    }

    /// Parses a stored or exported file. From an older format version only user-defined tabs
    /// are kept (their standard tabs and groups may not exist any more); a newer one is refused.
    pub fn from_toml(text: &str) -> Result<Self, FormatError> {
        if text.trim().is_empty() {
            return Ok(Self::default());
        }
        let mut c: Self = toml::from_str(text).map_err(|e| FormatError::Parse(e.to_string()))?;
        if c.version > FORMAT_VERSION {
            return Err(FormatError::Newer(c.version));
        }
        if c.version < FORMAT_VERSION {
            c.tabs.retain(|t| is_user_id(&t.id));
            c.version = FORMAT_VERSION;
        }
        Ok(c)
    }

    /// Applies the tab part to the delivered layout. Standard tabs and groups the overlay does
    /// not mention (new in this version) are inserted after their predecessor in the defaults;
    /// ids that no longer exist, and user commands `known` rejects, are dropped and reported.
    pub fn apply(&self, defaults: &Ribbon, known: impl Fn(&str) -> bool) -> (Ribbon, Vec<String>) {
        let mut warnings = Vec::new();
        if self.tabs.is_empty() {
            return (defaults.clone(), warnings);
        }
        let mut tabs: Vec<Tab> = Vec::new();
        for tc in &self.tabs {
            if is_user_id(&tc.id) {
                let groups = tc
                    .groups
                    .iter()
                    .filter(|g| is_user_id(&g.id))
                    .map(|g| user_group(g, &known, &mut warnings))
                    .collect();
                tabs.push(Tab {
                    id: tc.id.clone(),
                    title: tc.title.clone().unwrap_or_default(),
                    context: false,
                    hidden: tc.hidden,
                    groups,
                });
                continue;
            }
            let Some(def) = defaults.tab(&tc.id) else {
                warnings.push(format!("tab '{}' no longer exists", tc.id));
                continue;
            };
            let mut groups: Vec<Group> = Vec::new();
            for gc in &tc.groups {
                if is_user_id(&gc.id) {
                    groups.push(user_group(gc, &known, &mut warnings));
                } else if let Some(g) = def.groups.iter().find(|g| g.id == gc.id) {
                    let mut g = g.clone();
                    if let Some(t) = &gc.title {
                        g.title = t.clone();
                    }
                    groups.push(g);
                } else {
                    warnings.push(format!("group '{}' no longer exists", gc.id));
                }
            }
            insert_missing(&def.groups, &mut groups, |g| &g.id, Clone::clone);
            tabs.push(Tab {
                id: def.id.clone(),
                title: tc.title.clone().unwrap_or_else(|| def.title.clone()),
                context: def.context,
                hidden: tc.hidden,
                groups,
            });
        }
        insert_missing(&defaults.tabs, &mut tabs, |t| &t.id, Clone::clone);
        (Ribbon { tabs }, warnings)
    }

    /// The overlay that turns `defaults` into `ribbon` (empty when they are equal).
    pub fn tabs_of(defaults: &Ribbon, ribbon: &Ribbon) -> Vec<TabCustom> {
        if ribbon == defaults {
            return Vec::new();
        }
        ribbon
            .tabs
            .iter()
            .map(|t| {
                let def = defaults.tab(&t.id);
                TabCustom {
                    id: t.id.clone(),
                    title: (def.map(|d| &d.title) != Some(&t.title)).then(|| t.title.clone()),
                    hidden: t.hidden,
                    groups: t
                        .groups
                        .iter()
                        .map(|g| {
                            let def_g = def.and_then(|d| d.groups.iter().find(|x| x.id == g.id));
                            GroupCustom {
                                id: g.id.clone(),
                                title: (def_g.map(|d| &d.title) != Some(&g.title))
                                    .then(|| g.title.clone()),
                                commands: if g.is_user() {
                                    g.items
                                        .iter()
                                        .flat_map(Item::entries)
                                        .map(|e| CommandCustom {
                                            id: e.command.id.clone(),
                                            args: e.command.args.clone(),
                                            label: e.label.clone(),
                                            look: e.look.clone(),
                                        })
                                        .collect()
                                } else {
                                    Vec::new()
                                },
                            }
                        })
                        .collect(),
                }
            })
            .collect()
    }
}

fn user_group(
    gc: &GroupCustom,
    known: &impl Fn(&str) -> bool,
    warnings: &mut Vec<String>,
) -> Group {
    let items = gc
        .commands
        .iter()
        .filter(|c| {
            let ok = known(&c.id);
            if !ok {
                warnings.push(format!("unknown command '{}' dropped", c.id));
            }
            ok
        })
        .map(|c| {
            Item::Button(Entry {
                command: Command {
                    id: c.id.clone(),
                    args: c.args.clone(),
                },
                label: c.label.clone(),
                look: c.look.clone(),
            })
        })
        .collect();
    Group {
        id: gc.id.clone(),
        title: gc.title.clone().unwrap_or_default(),
        items,
    }
}

/// Inserts the elements of `defaults` missing from `out`, each after its nearest predecessor
/// in `defaults` that is present (or first, if none is).
fn insert_missing<T>(
    defaults: &[T],
    out: &mut Vec<T>,
    id: impl Fn(&T) -> &String,
    copy: impl Fn(&T) -> T,
) {
    for (i, d) in defaults.iter().enumerate() {
        if out.iter().any(|x| id(x) == id(d)) {
            continue;
        }
        let at = defaults[..i]
            .iter()
            .rev()
            .find_map(|p| out.iter().position(|x| id(x) == id(p)))
            .map_or(0, |p| p + 1);
        out.insert(at, copy(d));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(id: &str, cmds: &[&str]) -> Group {
        Group {
            id: id.into(),
            title: id.to_uppercase(),
            items: cmds.iter().map(|c| Item::Button(Entry::new(c))).collect(),
        }
    }

    fn defaults() -> Ribbon {
        Ribbon {
            tabs: vec![
                Tab {
                    id: "home".into(),
                    title: "Home".into(),
                    context: false,
                    hidden: false,
                    groups: vec![
                        group("home.clip", &["edit.cut", "edit.copy"]),
                        group("home.page", &["page.open"]),
                    ],
                },
                Tab {
                    id: "insert".into(),
                    title: "Insert".into(),
                    context: true,
                    hidden: false,
                    groups: vec![group("insert.sym", &["insert.symbol"])],
                },
            ],
        }
    }

    fn known(id: &str) -> bool {
        !id.starts_with("gone.")
    }

    fn customized() -> Ribbon {
        let mut r = defaults();
        r.tabs[0].title = "Start".into();
        r.tabs[0].groups.swap(0, 1);
        r.tabs[0].groups.push(Group {
            id: "user.1".into(),
            title: "Mine".into(),
            items: vec![Item::Button(Entry::with(
                "page.new",
                &[("type", "overview")],
                "Overview page",
            ))],
        });
        r.tabs[1].hidden = true;
        r.tabs.push(Tab {
            id: "user.2".into(),
            title: "Extra".into(),
            context: false,
            hidden: false,
            groups: vec![group("user.3", &["page.number"])],
        });
        r
    }

    #[test]
    fn overlay_round_trips_through_toml() {
        let r = customized();
        let c = Customization {
            tabs: Customization::tabs_of(&defaults(), &r),
            ..Default::default()
        };
        let text = c.to_toml();
        let back = Customization::from_toml(&text).unwrap();
        assert_eq!(back, c);
        let (applied, warnings) = back.apply(&defaults(), known);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(applied, r);
        assert!(
            !text.contains("edit.cut"),
            "standard groups are referenced, not copied:\n{text}"
        );
        assert!(Customization::tabs_of(&defaults(), &defaults()).is_empty());
    }

    #[test]
    fn new_standard_groups_and_tabs_appear_in_customized_ribbons() {
        let c = Customization {
            tabs: vec![TabCustom {
                id: "home".into(),
                title: None,
                hidden: false,
                groups: vec![GroupCustom {
                    id: "home.page".into(),
                    title: None,
                    commands: Vec::new(),
                }],
            }],
            ..Default::default()
        };
        let (r, _) = c.apply(&defaults(), known);
        let ids: Vec<_> = r.tabs.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(
            ids,
            ["home", "insert"],
            "missing tab appended after its predecessor"
        );
        let groups: Vec<_> = r.tabs[0].groups.iter().map(|g| g.id.as_str()).collect();
        assert_eq!(
            groups,
            ["home.clip", "home.page"],
            "missing group inserted at its default position"
        );
    }

    #[test]
    fn stale_ids_and_unknown_commands_are_dropped_with_warnings() {
        let c = Customization {
            tabs: vec![
                TabCustom {
                    id: "gone".into(),
                    title: None,
                    hidden: false,
                    groups: Vec::new(),
                },
                TabCustom {
                    id: "home".into(),
                    title: None,
                    hidden: false,
                    groups: vec![
                        GroupCustom {
                            id: "home.gone".into(),
                            title: None,
                            commands: Vec::new(),
                        },
                        GroupCustom {
                            id: "user.1".into(),
                            title: Some("Mine".into()),
                            commands: vec![
                                CommandCustom {
                                    id: "gone.cmd".into(),
                                    args: BTreeMap::new(),
                                    label: None,
                                    look: Look::default(),
                                },
                                CommandCustom {
                                    id: "page.open".into(),
                                    args: BTreeMap::new(),
                                    label: None,
                                    look: Look::default(),
                                },
                            ],
                        },
                    ],
                },
            ],
            ..Default::default()
        };
        let (r, warnings) = c.apply(&defaults(), known);
        assert_eq!(warnings.len(), 3, "{warnings:?}");
        let mine = r.tabs[0].groups.iter().find(|g| g.id == "user.1").unwrap();
        assert_eq!(mine.items.len(), 1);
    }

    #[test]
    fn format_versions() {
        assert!(matches!(
            Customization::from_toml("version = 99"),
            Err(FormatError::Newer(99))
        ));
        let old =
            "version = 0\n[[tab]]\nid = \"home\"\n[[tab]]\nid = \"user.1\"\ntitle = \"Mine\"\n";
        let c = Customization::from_toml(old).unwrap();
        assert_eq!(c.version, FORMAT_VERSION);
        let ids: Vec<_> = c.tabs.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(
            ids,
            ["user.1"],
            "older files contribute only user-defined tabs"
        );
        assert!(Customization::from_toml("").unwrap().is_empty());
        assert!(matches!(
            Customization::from_toml("tab = 3"),
            Err(FormatError::Parse(_))
        ));
    }

    #[test]
    fn locations_and_user_ids() {
        let r = customized();
        let locations = r.locations();
        assert_eq!(
            locations[&Command::new("page.open")],
            [Location {
                tab: "Start".into(),
                group: "HOME.PAGE".into(),
                user: false
            }]
        );
        assert!(
            !locations.contains_key(&Command::new("page.new")),
            "args matter"
        );
        let user = &locations[&Command::with("page.new", &[("type", "overview")])];
        assert!(user[0].user);
        assert_eq!(r.new_user_id(), "user.4");
        assert_eq!(r.unknown_actions(|id| id != "page.number"), ["page.number"]);
    }

    #[test]
    fn quick_access_serializes_compactly() {
        let c = Customization {
            quick_access: Some(QuickAccess {
                below: true,
                items: vec![
                    QuickAccessItem::new(Command::new("edit.undo")),
                    QuickAccessItem {
                        visible: false,
                        ..QuickAccessItem::new(Command::new("page.next"))
                    },
                ],
            }),
            ..Default::default()
        };
        let text = c.to_toml();
        assert_eq!(Customization::from_toml(&text).unwrap(), c);
        assert_eq!(text.matches("visible").count(), 1, "{text}");
    }

    #[test]
    fn a_commands_look_is_stored_with_it() {
        // UI-029: a user command's image, tooltip and description travel with the ribbon file.
        let c = Customization {
            version: FORMAT_VERSION,
            quick_access: None,
            tabs: vec![TabCustom {
                id: "user.tab".into(),
                title: Some("Mine".into()),
                hidden: false,
                groups: vec![GroupCustom {
                    id: "user.1".into(),
                    title: Some("Tools".into()),
                    commands: vec![CommandCustom {
                        id: "page.new".into(),
                        args: BTreeMap::from([("type".to_string(), "external".to_string())]),
                        label: Some(String::new()),
                        look: Look {
                            image: Some("/icons/doc.svg".into()),
                            tooltip: Some("External page".into()),
                            description: Some("A page for a document".into()),
                            large: true,
                        },
                    }],
                }],
            }],
        };
        assert_eq!(Customization::from_toml(&c.to_toml()).unwrap(), c);
    }
}
