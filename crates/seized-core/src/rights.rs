//! Rights management (T7.41, ADR-0117; spec PART-040…043, NEWS-021, UI-045): operating
//! modes, principals, permission groups, the rights catalogue and effective rights.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::action::{ActionDef, Channel};

/// Change project data: what every editing command needs (ADR-0117).
pub const EDIT_PROJECT: &str = "project.edit";
/// Change master data: symbols, forms, plot frames, macros and parts.
pub const EDIT_MASTER_DATA: &str = "master_data.edit";
/// NEWS-021: generate the preview images of master data.
pub const GENERATE_PREVIEW_IMAGES: &str = "master_data.generate_preview_images";
/// NEWS-021: the write-protection dialog of part properties (PART-033).
pub const CONFIGURE_PROPERTY_WRITE_PROTECTION: &str = "parts.configure_property_write_protection";
/// NEWS-021: the former "configure properties" right.
pub const CONFIGURE_USER_DEFINED_PROPERTIES: &str = "parts.configure_user_defined_properties";
/// Delete projects that are reference projects (PDAT-041).
pub const DELETE_REFERENCE_PROJECTS: &str = "project.delete_reference_projects";

/// The named rights, with their topic and label, outside the per-action ones.
pub const NAMED: [(&str, &str, &str); 8] = [
    (EDIT_PROJECT, "Projects", "Edit project data"),
    (
        DELETE_REFERENCE_PROJECTS,
        "Projects",
        "Delete reference projects",
    ),
    (EDIT_MASTER_DATA, "Master data", "Edit master data"),
    (
        GENERATE_PREVIEW_IMAGES,
        "Master data",
        "Generate preview images",
    ),
    (
        CONFIGURE_PROPERTY_WRITE_PROTECTION,
        "Parts management",
        "Configure property write protection",
    ),
    (
        CONFIGURE_USER_DEFINED_PROPERTIES,
        "Parts management",
        "Configure user-defined properties",
    ),
    // BLD-002: the generator's Designer and User roles.
    (
        crate::bld::DESIGN_RIGHT,
        "Project generator",
        "Author libraries (Designer)",
    ),
    (
        crate::bld::USE_RIGHT,
        "Project generator",
        "Generate from libraries (User)",
    ),
];

/// The commands that lead to the server and its sign-in: everybody may run them, since with
/// the cloud sign-in nobody has a right before it.
pub const SIGN_IN_ACTIONS: [&str; 4] = [
    "data.cloud",
    "data.dashboard",
    "tools.network",
    "tools.seats",
];

/// Commands also used where nothing is protected, such as on text (PART-043): they stay
/// visible without their right.
pub const SHARED_ACTIONS: [&str; 4] = ["edit.copy", "edit.cut", "edit.paste", "edit.delete"];

/// Actions guarded by a named right instead of their own command right.
const ACTION_RIGHTS: [(&str, &str); 1] =
    [("data.user_properties", CONFIGURE_USER_DEFINED_PROPERTIES)];

/// The rights only the editor groups hold: what makes a guest read-only.
const EDITING: [&str; 7] = [
    EDIT_PROJECT,
    EDIT_MASTER_DATA,
    GENERATE_PREVIEW_IMAGES,
    CONFIGURE_PROPERTY_WRITE_PROTECTION,
    CONFIGURE_USER_DEFINED_PROPERTIES,
    DELETE_REFERENCE_PROJECTS,
    crate::bld::DESIGN_RIGHT,
];

/// The operating mode (PART-040).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Everybody signs in by the OS user name and is an administrator.
    #[default]
    Without,
    /// Sign-in with a cloud account.
    Cloud,
    /// Sign-in with the operating-system user name.
    OsUser,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Without, Mode::Cloud, Mode::OsUser];

    pub fn label(self) -> &'static str {
        match self {
            Mode::Without => "Without rights management",
            Mode::Cloud => "Sign in with cloud account",
            Mode::OsUser => "Sign in with operating-system user name",
        }
    }
}

/// What a principal is (PART-042).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    CloudUser,
    CloudTeam,
    OsUser,
    DirectoryGroup,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::CloudUser => "Cloud user",
            Kind::CloudTeam => "Team",
            Kind::OsUser => "Operating-system user",
            Kind::DirectoryGroup => "Directory group",
        }
    }

    /// Teams and directory groups pass their groups on to their members.
    pub fn is_collective(self) -> bool {
        matches!(self, Kind::CloudTeam | Kind::DirectoryGroup)
    }
}

/// A user, team or group (PART-042).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Principal {
    /// The sign-in name: an e-mail, or `DOMAIN\name`.
    pub name: String,
    pub kind: Kind,
    #[serde(default)]
    pub description: String,
    /// The team or teams a cloud user was imported with (NEWS-021).
    #[serde(default)]
    pub team: String,
    /// A team's or directory group's members.
    #[serde(default)]
    pub members: Vec<String>,
    /// The permission groups assigned.
    #[serde(default)]
    pub groups: BTreeSet<String>,
}

/// A predefined permission group (PART-043).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Predefined {
    Administrators,
    Guests,
    MasterDataEditors,
    SchematicEditors,
}

impl Predefined {
    /// Administrators and Guests are fixed: not edited, not deleted.
    pub fn is_fixed(self) -> bool {
        matches!(self, Predefined::Administrators | Predefined::Guests)
    }

    pub fn name(self) -> &'static str {
        match self {
            Predefined::Administrators => "Administrators",
            Predefined::Guests => "Guests",
            Predefined::MasterDataEditors => "Master data editors",
            Predefined::SchematicEditors => "Schematic editors",
        }
    }
}

/// A permission group (PART-043).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Group {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Its rights; for a fixed predefined group computed instead.
    #[serde(default)]
    pub rights: BTreeSet<String>,
    #[serde(default)]
    pub predefined: Option<Predefined>,
    /// A predefined group's name follows the dialog language until renamed (PART-043).
    #[serde(default)]
    pub renamed: bool,
}

impl Group {
    pub fn is_fixed(&self) -> bool {
        self.predefined.is_some_and(Predefined::is_fixed)
    }
}

/// The rights database's content (PART-041).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Database {
    pub mode: Mode,
    #[serde(default)]
    pub principals: Vec<Principal>,
    /// Whether the groups decide about windows ([`window`]). A database saved before there
    /// were such rights does not know them, so they are not revoked.
    #[serde(default)]
    pub windows: bool,
    #[serde(default)]
    pub groups: Vec<Group>,
}

/// A right of the tree (PART-043).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Right {
    pub id: String,
    pub topic: String,
    pub label: String,
}

/// A command's right.
pub fn command(action: &str) -> String {
    format!("cmd:{action}")
}

/// An API action's right: the action through the command line or a script.
pub fn interface(action: &str) -> String {
    format!("api:{action}")
}

/// A window's right, by its title (PART-043): without it the window opens but changes nothing.
pub fn window(title: &str) -> String {
    format!("dialog:window.{title}")
}

/// A settings page's right (UI-045).
pub fn settings_page(category: &str) -> String {
    format!("dialog:settings.{category}")
}

/// The right action `def` needs, called through `channel` (none: the program's menus).
pub fn required(def: &ActionDef, channel: Option<Channel>) -> String {
    if let Some((_, r)) = ACTION_RIGHTS.iter().find(|(a, _)| *a == def.id) {
        return (*r).to_string();
    }
    match channel {
        Some(Channel::CommandLine | Channel::Script) => interface(def.id),
        _ => command(def.id),
    }
}

/// The topic of an action: its area, the part of its id before the first dot.
fn topic(id: &str) -> String {
    let area = id.split('.').next().unwrap_or(id);
    let mut c = area.chars();
    c.next()
        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
        .unwrap_or_default()
}

/// The rights tree (PART-043): every command, API action ("[interface]"), window and settings
/// page ("[dialog]"), and the named rights, by topic.
pub fn catalogue<'a>(
    actions: impl IntoIterator<Item = &'a ActionDef>,
    windows: &[&str],
    settings_categories: &[&str],
) -> Vec<Right> {
    let mut out: Vec<Right> = NAMED
        .iter()
        .map(|(id, topic, label)| Right {
            id: (*id).to_string(),
            topic: (*topic).to_string(),
            label: (*label).to_string(),
        })
        .collect();
    for d in actions {
        if SIGN_IN_ACTIONS.contains(&d.id) || ACTION_RIGHTS.iter().any(|(a, _)| *a == d.id) {
            continue;
        }
        out.push(Right {
            id: command(d.id),
            topic: topic(d.id),
            label: d.label.trim_end_matches('…').to_string(),
        });
        if d.channels.offers(Channel::CommandLine) || d.channels.offers(Channel::Script) {
            out.push(Right {
                id: interface(d.id),
                topic: topic(d.id),
                label: format!("{} [interface]", d.label.trim_end_matches('…')),
            });
        }
    }
    for w in windows {
        out.push(Right {
            id: window(w),
            topic: "Windows".into(),
            label: format!("{w} [dialog]"),
        });
    }
    for c in settings_categories {
        out.push(Right {
            id: settings_page(c),
            topic: "Settings".into(),
            label: format!("{c} [dialog]"),
        });
    }
    out.sort_by(|a, b| (&a.topic, &a.label).cmp(&(&b.topic, &b.label)));
    out
}

/// The database a station starts with (PART-043): without rights management, the four
/// predefined groups, the editors filled from `catalogue`.
pub fn default_database(catalogue: &[Right]) -> Database {
    let without = |skip: &[&str]| -> BTreeSet<String> {
        catalogue
            .iter()
            .map(|r| r.id.clone())
            .filter(|id| !EDITING.contains(&id.as_str()) && !skip.iter().any(|s| id.starts_with(s)))
            .collect()
    };
    let mut schematic = without(&[]);
    schematic.insert(EDIT_PROJECT.into());
    let mut master = without(&[]);
    master.extend(
        [
            EDIT_MASTER_DATA,
            GENERATE_PREVIEW_IMAGES,
            CONFIGURE_PROPERTY_WRITE_PROTECTION,
            CONFIGURE_USER_DEFINED_PROPERTIES,
        ]
        .map(String::from),
    );
    let group = |p: Predefined, rights: BTreeSet<String>| Group {
        name: p.name().into(),
        description: String::new(),
        rights,
        predefined: Some(p),
        renamed: false,
    };
    Database {
        mode: Mode::Without,
        principals: Vec::new(),
        windows: true,
        groups: vec![
            group(Predefined::Administrators, BTreeSet::new()),
            group(Predefined::Guests, BTreeSet::new()),
            group(Predefined::MasterDataEditors, master),
            group(Predefined::SchematicEditors, schematic),
        ],
    }
}

/// What the signed-in user may do; everything until a rights database says otherwise.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Effective {
    #[default]
    All,
    Some(BTreeSet<String>),
}

impl Effective {
    pub fn allows(&self, right: &str) -> bool {
        match self {
            Effective::All => true,
            Effective::Some(s) => s.contains(right),
        }
    }

    pub fn is_all(&self) -> bool {
        matches!(self, Effective::All)
    }
}

/// Gives the groups of a database that does not know window rights every one of
/// `catalogue`: what was open stays so until the administrator revokes it.
pub fn adopt_windows(db: &mut Database, catalogue: &[Right]) {
    if std::mem::replace(&mut db.windows, true) {
        return;
    }
    let prefix = window("");
    for g in db.groups.iter_mut().filter(|g| !g.is_fixed()) {
        g.rights.extend(
            catalogue
                .iter()
                .map(|r| r.id.clone())
                .filter(|id| id.starts_with(&prefix)),
        );
    }
}

/// Whether the registered name `registered` means the signed-in account `account`. On Windows
/// an account carries its domain or computer (`DOMAIN\name`); a name registered without one
/// means that name in any.
fn means(registered: &str, account: &str) -> bool {
    registered.eq_ignore_ascii_case(account)
        || (!registered.contains('\\')
            && account
                .rsplit_once('\\')
                .is_some_and(|(_, name)| registered.eq_ignore_ascii_case(name)))
}

/// Refuses a database nobody could manage any more (PART-040): with rights management on,
/// somebody must be an administrator.
pub fn check_administrator(db: &Database) -> Result<(), String> {
    let administrators: Vec<&str> = db
        .groups
        .iter()
        .filter(|g| g.predefined == Some(Predefined::Administrators))
        .map(|g| g.name.as_str())
        .collect();
    let signs_in = |k: Kind| match db.mode {
        Mode::Without => true,
        Mode::Cloud => matches!(k, Kind::CloudUser | Kind::CloudTeam),
        Mode::OsUser => matches!(k, Kind::OsUser | Kind::DirectoryGroup),
    };
    if db.mode == Mode::Without
        || db
            .principals
            .iter()
            .any(|p| signs_in(p.kind) && administrators.iter().any(|a| p.groups.contains(*a)))
    {
        return Ok(());
    }
    Err("Assign a user of this operating mode to Administrators first: nobody could manage rights otherwise".into())
}

/// The accounts and teams of the server to import (PART-042): `accounts` in no team first,
/// then each of `teams` with its members. `find` looks in every column; a team also stays
/// when one of its members matches, and then shows those.
pub fn cloud_choices(
    accounts: &[crate::cloud::Account],
    teams: &[crate::cloud::Team],
    find: &str,
) -> (Vec<Principal>, Vec<(Principal, Vec<Principal>)>) {
    let find = find.trim().to_lowercase();
    let hit = |p: &Principal| {
        [&p.name, &p.description, &p.team]
            .iter()
            .any(|t| t.to_lowercase().contains(&find))
    };
    let teams_of = |id: &str| -> String {
        let names: Vec<&str> = teams
            .iter()
            .filter(|t| t.members.iter().any(|m| m == id))
            .map(|t| t.name.as_str())
            .collect();
        names.join(", ")
    };
    let user = |a: &crate::cloud::Account| Principal {
        name: a.email.clone(),
        kind: Kind::CloudUser,
        description: a.name.clone(),
        team: teams_of(&a.id),
        members: Vec::new(),
        groups: BTreeSet::new(),
    };
    let alone = accounts
        .iter()
        .map(user)
        .filter(|p| p.team.is_empty() && hit(p))
        .collect();
    let teams = teams
        .iter()
        .filter_map(|t| {
            let members: Vec<Principal> = accounts
                .iter()
                .filter(|a| t.members.contains(&a.id))
                .map(user)
                .collect();
            let team = Principal {
                name: t.name.clone(),
                kind: Kind::CloudTeam,
                description: String::new(),
                team: String::new(),
                members: members.iter().map(|m| m.name.clone()).collect(),
                groups: BTreeSet::new(),
            };
            if hit(&team) {
                return Some((team, members));
            }
            let found: Vec<Principal> = members.into_iter().filter(|m| hit(m)).collect();
            (!found.is_empty()).then_some((team, found))
        })
        .collect();
    (alone, teams)
}

/// Registers `new` (PART-042), without rights until groups are assigned. A name registered
/// already is refused; a team registered already takes over its members of now.
pub fn register(db: &mut Database, new: Principal) -> Result<(), String> {
    let name = new.name.trim().to_string();
    if name.is_empty() {
        return Err("Enter the user's or group's name".into());
    }
    match db
        .principals
        .iter_mut()
        .find(|p| p.name.eq_ignore_ascii_case(&name))
    {
        Some(p) if p.kind == Kind::CloudTeam && new.kind == Kind::CloudTeam => {
            p.members = new.members;
        }
        Some(_) => return Err(format!("{name} is registered already")),
        None => db.principals.push(Principal {
            name,
            groups: BTreeSet::new(),
            ..new
        }),
    }
    Ok(())
}

/// The groups `user`, member of directory groups `directory_groups`, holds (PART-042): their
/// own and those of every team or group they belong to.
pub fn groups_of<'a>(
    db: &'a Database,
    user: &str,
    directory_groups: &[String],
) -> BTreeSet<&'a str> {
    let mut out = BTreeSet::new();
    for p in &db.principals {
        let applies = if p.kind.is_collective() {
            p.members.iter().any(|m| m.eq_ignore_ascii_case(user))
                || directory_groups
                    .iter()
                    .any(|g| g.eq_ignore_ascii_case(&p.name))
        } else {
            means(&p.name, user)
        };
        if applies {
            out.extend(p.groups.iter().map(String::as_str));
        }
    }
    out
}

/// The signed-in user's rights (PART-042): without rights management everything; else the
/// union of their groups' rights, everything for an administrator, and for a guest every
/// right of `catalogue` but the editing ones.
pub fn effective(
    db: &Database,
    user: &str,
    directory_groups: &[String],
    catalogue: &[Right],
) -> Effective {
    if db.mode == Mode::Without {
        return Effective::All;
    }
    let mut rights = BTreeSet::new();
    for name in groups_of(db, user, directory_groups) {
        let Some(g) = db.groups.iter().find(|g| g.name == name) else {
            continue;
        };
        match g.predefined {
            Some(Predefined::Administrators) => return Effective::All,
            Some(Predefined::Guests) => rights.extend(
                catalogue
                    .iter()
                    .filter(|r| !EDITING.contains(&r.id.as_str()))
                    .map(|r| r.id.clone()),
            ),
            _ => rights.extend(g.rights.iter().cloned()),
        }
    }
    Effective::Some(rights)
}

/// Whether `user` is registered (PART-040: OS sign-in starts without a prompt then).
pub fn is_registered(db: &Database, user: &str, directory_groups: &[String]) -> bool {
    db.principals.iter().any(|p| {
        if p.kind.is_collective() {
            p.members.iter().any(|m| m.eq_ignore_ascii_case(user))
                || directory_groups
                    .iter()
                    .any(|g| g.eq_ignore_ascii_case(&p.name))
        } else {
            means(&p.name, user)
        }
    })
}

/// Deletes group `name` (PART-043): refused while anyone is assigned to it, or when it is
/// fixed.
pub fn delete_group(db: &mut Database, name: &str) -> Result<(), String> {
    let k = db
        .groups
        .iter()
        .position(|g| g.name == name)
        .ok_or_else(|| format!("No permission group {name}"))?;
    if db.groups[k].is_fixed() {
        return Err(format!("The permission group {name} cannot be deleted"));
    }
    let assigned: Vec<&str> = db
        .principals
        .iter()
        .filter(|p| p.groups.contains(name))
        .map(|p| p.name.as_str())
        .collect();
    if !assigned.is_empty() {
        return Err(format!(
            "The permission group {name} is assigned to {}",
            assigned.join(", ")
        ));
    }
    db.groups.remove(k);
    Ok(())
}

/// Creates a group (PART-043): names are case-sensitive and unique; `copy_of` gives it
/// that group's rights.
pub fn create_group(
    db: &mut Database,
    name: &str,
    description: &str,
    copy_of: Option<&str>,
    catalogue: &[Right],
) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Enter the permission group's name".into());
    }
    if db.groups.iter().any(|g| g.name == name) {
        return Err(format!("A permission group {name} exists"));
    }
    let rights = match copy_of {
        Some(c) => {
            let g = db
                .groups
                .iter()
                .find(|g| g.name == c)
                .ok_or_else(|| format!("No permission group {c}"))?;
            group_rights(g, catalogue)
        }
        None => BTreeSet::new(),
    };
    db.groups.push(Group {
        name: name.into(),
        description: description.into(),
        rights,
        predefined: None,
        renamed: false,
    });
    Ok(())
}

/// The rights group `g` holds, computed for the fixed groups.
pub fn group_rights(g: &Group, catalogue: &[Right]) -> BTreeSet<String> {
    match g.predefined {
        Some(Predefined::Administrators) => catalogue.iter().map(|r| r.id.clone()).collect(),
        Some(Predefined::Guests) => catalogue
            .iter()
            .filter(|r| !EDITING.contains(&r.id.as_str()))
            .map(|r| r.id.clone())
            .collect(),
        _ => g.rights.clone(),
    }
}

/// A topic's check box (PART-043): all, some or none of its rights held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriState {
    All,
    Some,
    None,
}

/// The state of `topic` in `rights`.
pub fn topic_state(catalogue: &[Right], topic: &str, rights: &BTreeSet<String>) -> TriState {
    let ids: Vec<&String> = catalogue
        .iter()
        .filter(|r| r.topic == topic)
        .map(|r| &r.id)
        .collect();
    let held = ids.iter().filter(|id| rights.contains(**id)).count();
    if held == 0 {
        TriState::None
    } else if held == ids.len() {
        TriState::All
    } else {
        TriState::Some
    }
}

/// Toggling a topic's box sets or clears every right of it (PART-043).
pub fn set_topic(catalogue: &[Right], topic: &str, rights: &mut BTreeSet<String>, on: bool) {
    for r in catalogue.iter().filter(|r| r.topic == topic) {
        if on {
            rights.insert(r.id.clone());
        } else {
            rights.remove(&r.id);
        }
    }
}

/// The rights whose label or id contains `find`, case-insensitive (PART-043).
pub fn find<'a>(catalogue: &'a [Right], find: &str) -> Vec<&'a Right> {
    let f = find.to_lowercase();
    catalogue
        .iter()
        .filter(|r| r.label.to_lowercase().contains(&f) || r.id.to_lowercase().contains(&f))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::Channels;

    fn defs() -> Vec<ActionDef> {
        vec![
            ActionDef::new("page.new", "New page…", ""),
            ActionDef::new("page.delete", "Delete page", "")
                .channels(Channels::new(false, false, false)),
            ActionDef::new("data.user_properties", "User-defined properties…", ""),
        ]
    }

    fn cat() -> Vec<Right> {
        catalogue(defs().iter(), &["Pages"], &["Projects", "User"])
    }

    fn user(name: &str, groups: &[&str]) -> Principal {
        Principal {
            name: name.into(),
            kind: Kind::OsUser,
            description: String::new(),
            team: String::new(),
            members: Vec::new(),
            groups: groups.iter().map(|g| g.to_string()).collect(),
        }
    }

    #[test]
    fn the_catalogue_holds_commands_interfaces_dialogs_and_named_rights() {
        let c = cat();
        let ids: Vec<&str> = c.iter().map(|r| r.id.as_str()).collect();
        assert!(ids.contains(&"cmd:page.new"));
        assert!(ids.contains(&"api:page.new"));
        assert!(ids.contains(&"cmd:page.delete"));
        assert!(!ids.contains(&"api:page.delete"), "offered on no channel");
        assert!(
            !ids.contains(&"cmd:data.user_properties"),
            "a named right guards it"
        );
        assert!(ids.contains(&CONFIGURE_USER_DEFINED_PROPERTIES));
        assert!(ids.contains(&"dialog:settings.Projects"));
        let d = ActionDef::new("data.user_properties", "", "");
        assert_eq!(required(&d, None), CONFIGURE_USER_DEFINED_PROPERTIES);
        let d = ActionDef::new("page.new", "", "");
        assert_eq!(required(&d, Some(Channel::CommandLine)), "api:page.new");
        assert_eq!(required(&d, None), "cmd:page.new");
    }

    #[test]
    fn a_user_in_two_groups_gets_both_sets() {
        // PART-042 AC.
        let c = cat();
        let mut db = default_database(&c);
        db.mode = Mode::OsUser;
        for (name, right) in [("A", "cmd:page.new"), ("B", "cmd:page.delete")] {
            create_group(&mut db, name, "", None, &c).unwrap();
            db.groups.last_mut().unwrap().rights.insert(right.into());
        }
        db.principals.push(user("DOM\\me", &["A"]));
        // The second group through a directory group.
        db.principals.push(Principal {
            kind: Kind::DirectoryGroup,
            ..user("DOM\\Engineers", &["B"])
        });
        let e = effective(&db, "dom\\ME", &["DOM\\Engineers".into()], &c);
        assert!(e.allows("cmd:page.new") && e.allows("cmd:page.delete"));
        assert!(!e.allows(EDIT_PROJECT));
        // Not registered: no rights.
        assert_eq!(
            effective(&db, "other", &[], &c),
            Effective::Some(BTreeSet::new())
        );
        assert!(is_registered(&db, "DOM\\me", &[]));
        // Without rights management everybody may do everything.
        db.mode = Mode::Without;
        assert!(effective(&db, "other", &[], &c).is_all());
    }

    #[test]
    fn an_account_with_its_domain_is_the_name_registered_without_one() {
        assert!(means("anna", "DOM\\Anna"));
        assert!(means("DOM\\anna", "dom\\ANNA"));
        assert!(!means("OTHER\\anna", "DOM\\anna"));
        assert!(!means("anna", "anna.berg"));
    }

    #[test]
    fn window_rights_come_to_databases_that_do_not_know_them_once() {
        let c = cat();
        let mut db = default_database(&c);
        let right = window("Pages");
        assert!(db.groups[3].rights.contains(&right), "a new one has them");
        db.windows = false;
        db.groups[3].rights.remove(&right);
        adopt_windows(&mut db, &c);
        assert!(db.groups[3].rights.contains(&right));
        assert!(db.groups[0].rights.is_empty(), "fixed groups store nothing");
        db.groups[3].rights.remove(&right);
        adopt_windows(&mut db, &c);
        assert!(!db.groups[3].rights.contains(&right), "revoked stays so");
    }

    #[test]
    fn rights_management_needs_an_administrator_who_can_sign_in() {
        let mut db = default_database(&cat());
        assert!(check_administrator(&db).is_ok(), "off, everybody is one");
        db.mode = Mode::Cloud;
        db.principals.push(user("me", &["Administrators"]));
        assert!(
            check_administrator(&db).is_err(),
            "an operating-system user cannot sign in to the cloud"
        );
        db.mode = Mode::OsUser;
        assert!(check_administrator(&db).is_ok());
        db.principals[0].groups = ["Guests".to_string()].into();
        assert!(check_administrator(&db).is_err());
    }

    #[test]
    fn server_users_without_team_come_first_and_find_opens_teams() {
        // PART-042: the import from the server.
        let account = |id: &str, name: &str| crate::cloud::Account {
            id: id.into(),
            email: format!("{id}@x"),
            name: name.into(),
            role: Some(crate::cloud_access::Role::Designer),
        };
        let accounts = [
            account("a", "Anna"),
            account("b", "Bert"),
            account("c", "Cleo"),
        ];
        let team = |name: &str, members: &[&str]| crate::cloud::Team {
            id: name.into(),
            name: name.into(),
            members: members.iter().map(|m| m.to_string()).collect(),
        };
        let teams = [team("Panel", &["b", "c"]), team("Harness", &["c"])];
        let (alone, all) = cloud_choices(&accounts, &teams, "");
        assert_eq!(alone.len(), 1);
        assert_eq!(alone[0].name, "a@x");
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].0.members, ["b@x", "c@x"]);
        assert_eq!(all[1].1[0].team, "Panel, Harness");
        let (alone, all) = cloud_choices(&accounts, &teams, "BERT");
        assert!(alone.is_empty());
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].1.len(), 1, "the member found");
        assert_eq!(all[0].0.members.len(), 2, "the team stays whole");
        // A team registered passes its groups on; again, it takes its members of now.
        let mut db = default_database(&cat());
        db.mode = Mode::Cloud;
        register(&mut db, all[0].0.clone()).unwrap();
        db.principals[0].groups.insert("Guests".into());
        assert!(groups_of(&db, "b@x", &[]).contains("Guests"));
        let smaller = Principal {
            members: vec!["c@x".into()],
            ..all[0].0.clone()
        };
        register(&mut db, smaller).unwrap();
        assert!(groups_of(&db, "b@x", &[]).is_empty());
        assert!(db.principals[0].groups.contains("Guests"), "groups stay");
        register(&mut db, all[0].1[0].clone()).unwrap();
        assert!(register(&mut db, all[0].1[0].clone()).is_err());
    }

    #[test]
    fn guests_may_look_but_not_edit_and_administrators_may_do_everything() {
        let c = cat();
        let mut db = default_database(&c);
        db.mode = Mode::Cloud;
        db.principals.push(user("guest@x", &["Guests"]));
        db.principals.push(user("admin@x", &["Administrators"]));
        db.principals.push(user("editor@x", &["Schematic editors"]));
        let guest = effective(&db, "guest@x", &[], &c);
        assert!(guest.allows("cmd:page.new"));
        assert!(!guest.allows(EDIT_PROJECT));
        assert!(effective(&db, "admin@x", &[], &c).is_all());
        assert!(effective(&db, "editor@x", &[], &c).allows(EDIT_PROJECT));
    }

    #[test]
    fn deleting_an_assigned_group_is_refused() {
        // PART-043 AC.
        let c = cat();
        let mut db = default_database(&c);
        create_group(&mut db, "Mine", "", Some("Schematic editors"), &c).unwrap();
        assert!(
            db.groups.last().unwrap().rights.contains(EDIT_PROJECT),
            "copied"
        );
        assert!(create_group(&mut db, "Mine", "", None, &c).is_err());
        assert!(
            create_group(&mut db, "mine", "", None, &c).is_ok(),
            "case-sensitive"
        );
        db.principals.push(user("me", &["Mine"]));
        let e = delete_group(&mut db, "Mine").unwrap_err();
        assert!(e.contains("me"), "{e}");
        assert!(delete_group(&mut db, "Administrators").is_err());
        db.principals[0].groups.clear();
        delete_group(&mut db, "Mine").unwrap();
        assert!(!db.groups.iter().any(|g| g.name == "Mine"));
    }

    #[test]
    fn topic_boxes_are_tri_state_and_set_every_right() {
        let c = cat();
        let mut rights = BTreeSet::new();
        assert_eq!(topic_state(&c, "Page", &rights), TriState::None);
        rights.insert("cmd:page.new".to_string());
        assert_eq!(topic_state(&c, "Page", &rights), TriState::Some);
        set_topic(&c, "Page", &mut rights, true);
        assert_eq!(topic_state(&c, "Page", &rights), TriState::All);
        set_topic(&c, "Page", &mut rights, false);
        assert!(rights.is_empty());
        assert_eq!(find(&c, "DELETE PAGE").len(), 1);
    }
}
