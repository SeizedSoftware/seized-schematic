//! The optional seat server's rules (T14.32, ADR-0307; spec SYS-018 to SYS-028): which modules
//! there are and how many, the bundles made of them, who may use and borrow each, and who holds
//! what. No clock, network or file: the server (`seized-server seats`) tells the time and
//! keeps the state, and the programs ask over HTTP with the types at the end.
//!
//! It is an aid for organizations that want to say who starts what. It is no licence check:
//! the program works in full without a server (SYS-017), and takes the word of the person's
//! computer about who they are.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::features::{self, BASE};

/// The version of the protocol. A server takes programs of its own version only (SYS-030).
pub const PROTOCOL: u32 = 1;
/// The version of the stored configuration and state.
pub const FORMAT: u32 = 1;
/// The default bundle's number.
pub const DEFAULT_BUNDLE: u32 = 0;
/// How long a client may stay silent before its seat is given back, in seconds. With the
/// client's own rhythm the seat is free after eight minutes at the latest (SYS-022).
pub const SILENCE: std::ops::RangeInclusive<u32> = 30..=420;
const DAY: i64 = 86_400;

/// How a bundle draws on the modules there are (SYS-019).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    /// Its modules are set aside for it. Each is taken when it is first needed.
    #[default]
    Static,
    /// Nothing is set aside. It takes all of its modules at the start, or does not start.
    Variable,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Static => "Static",
            Kind::Variable => "Variable",
        }
    }
}

/// Whom a right is for (SYS-021).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Principal {
    /// Everybody, inside and outside the directory.
    Everyone,
    User(String),
    Group(String),
    /// Somebody the directory does not know, with a password kept by the seat server.
    Account(String),
}

impl Principal {
    pub fn name(&self) -> &str {
        match self {
            Principal::Everyone => "Everyone",
            Principal::User(n) | Principal::Group(n) | Principal::Account(n) => n,
        }
    }
}

/// What a principal may do with a bundle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Access {
    pub principal: Principal,
    pub may_use: bool,
    pub may_borrow: bool,
}

impl Access {
    /// A newly added principal may do both.
    pub fn new(principal: Principal) -> Access {
        Access {
            principal,
            may_use: true,
            may_borrow: true,
        }
    }
}

/// How much may be borrowed (SYS-024); none is no limit of its own.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Limits {
    /// So many at the same time.
    pub number: Option<u32>,
    pub days: Option<u32>,
    /// So many of its systems on one computer.
    pub per_computer: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bundle {
    pub id: u32,
    pub name: String,
    pub kind: Kind,
    /// Its modules and, of a static bundle, how many of each. Empty for the default bundle,
    /// which has all.
    pub modules: BTreeMap<String, u32>,
    pub access: Vec<Access>,
    #[serde(default)]
    pub limits: Limits,
}

impl Bundle {
    pub fn new(id: u32, name: &str, kind: Kind) -> Bundle {
        Bundle {
            id,
            name: name.trim().to_string(),
            kind,
            modules: BTreeMap::new(),
            access: vec![Access::new(Principal::Everyone)],
            limits: Limits::default(),
        }
    }

    pub fn is_default(&self) -> bool {
        self.id == DEFAULT_BUNDLE
    }

    /// Whether it sets its modules aside.
    fn keeps(&self) -> bool {
        self.kind == Kind::Static && !self.is_default()
    }
}

/// Whether a bundle can be started (SYS-019).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    Ok,
    /// Some of its modules are not there. It starts without them.
    Warning,
    /// What it needs is not there. It does not start.
    Error,
}

/// How long the usage log is kept (SYS-031).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Keep {
    Forever,
    /// Until this day (`2027-01-31`); from then on nothing older is kept.
    Until(String),
    Days(u32),
}

/// What the primary does with its standby server (SYS-028).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Failover {
    #[default]
    Off,
    On,
}

/// What an administrator sets (SYS-022, SYS-024, SYS-026, SYS-031).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Configuration {
    pub format: u32,
    /// How many of each module there are; none is any number. A module of the catalogue that is
    /// not named has any number too: nobody has limited it.
    pub modules: BTreeMap<String, Option<u32>>,
    /// The last day the modules are given out on (`2027-01-31`).
    pub until: Option<String>,
    pub max_computers: Option<u32>,
    pub max_borrowing_computers: Option<u32>,
    pub max_borrow_days: u32,
    /// Users of another domain than the server's may start.
    pub cross_domain: bool,
    /// Seconds of silence after which a client counts as gone.
    pub silence: u32,
    /// The default bundle first.
    pub bundles: Vec<Bundle>,
    /// Whether the bundles' access lists hold.
    pub rights: bool,
    /// Whether changes of group membership are seen while the server runs.
    pub follow_groups: bool,
    /// So many systems may be borrowed on one computer.
    pub borrow_per_computer: Option<u32>,
    /// The limits of single modules borrowed from the default bundle.
    pub borrow: BTreeMap<String, Limits>,
    /// Where the usage log goes; below the data directory when empty.
    pub log_directory: String,
    pub keep: Keep,
    /// Whether the reporting service answers.
    pub reporting: bool,
    /// Whether the monitor shows people's names without the password.
    pub open_monitor: bool,
    pub failover: Failover,
    /// Where the standby server listens for this one: `https://host:port`.
    pub standby: String,
}

impl Default for Configuration {
    fn default() -> Self {
        Configuration {
            format: FORMAT,
            modules: BTreeMap::new(),
            until: None,
            max_computers: None,
            max_borrowing_computers: None,
            max_borrow_days: 30,
            cross_domain: true,
            silence: 180,
            bundles: vec![Bundle::new(DEFAULT_BUNDLE, "Default", Kind::Static)],
            rights: false,
            follow_groups: true,
            borrow_per_computer: None,
            borrow: BTreeMap::new(),
            log_directory: String::new(),
            keep: Keep::Days(30),
            reporting: true,
            open_monitor: false,
            failover: Failover::Off,
            standby: String::new(),
        }
    }
}

/// `a` without `b`, where none is any number.
fn less(a: Option<u32>, b: u32) -> Option<u32> {
    a.map(|a| a.saturating_sub(b))
}

fn smaller(a: Option<u32>, b: Option<u32>) -> Option<u32> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

impl Configuration {
    pub fn bundle(&self, id: u32) -> Option<&Bundle> {
        self.bundles.iter().find(|b| b.id == id)
    }

    /// How many of `module` there are; none is any number.
    pub fn quantity(&self, module: &str) -> Option<u32> {
        match self.modules.get(module) {
            Some(q) => *q,
            None if features::module(module).is_some() => None,
            None => Some(0),
        }
    }

    pub fn has(&self, module: &str) -> bool {
        self.quantity(module) != Some(0)
    }

    /// How many of `module` the static bundles leave (SYS-019).
    pub fn pool(&self, module: &str) -> Option<u32> {
        less(self.quantity(module), self.set_aside(module, None))
    }

    /// How many of `module` the static bundles but `except` set aside.
    fn set_aside(&self, module: &str, except: Option<u32>) -> u32 {
        self.bundles
            .iter()
            .filter(|b| b.keeps() && Some(b.id) != except)
            .filter_map(|b| b.modules.get(module))
            .fold(0, |a, n| a.saturating_add(*n))
    }

    /// The modules bundle `b` opens.
    pub fn content(&self, b: &Bundle) -> BTreeSet<String> {
        if b.is_default() {
            features::modules()
                .map(|m| m.key.to_string())
                .chain(self.modules.keys().cloned())
                .filter(|m| self.has(m))
                .collect()
        } else {
            b.modules.keys().filter(|m| self.has(m)).cloned().collect()
        }
    }

    pub fn status(&self, b: &Bundle) -> Status {
        let there = self.content(b);
        let missing = b.modules.keys().any(|m| !there.contains(m));
        if !there.contains(BASE) || (b.kind == Kind::Variable && missing) {
            Status::Error
        } else if missing {
            Status::Warning
        } else {
            Status::Ok
        }
    }

    /// Sets how many of `module` bundle `id` holds; 0 takes it out. A static bundle gets no
    /// more than the others leave (SYS-019).
    pub fn set_count(&mut self, id: u32, module: &str, count: u32) -> Result<(), String> {
        let left = less(self.quantity(module), self.set_aside(module, Some(id)));
        let b = self
            .bundles
            .iter_mut()
            .find(|b| b.id == id && !b.is_default())
            .ok_or("The default bundle cannot be edited")?;
        if count == 0 {
            b.modules.remove(module);
            return Ok(());
        }
        let count = match b.kind {
            Kind::Variable => 1,
            Kind::Static => count,
        };
        if b.kind == Kind::Static && left.is_some_and(|l| count > l) {
            return Err("The other bundles leave no more of this module".into());
        }
        b.modules.insert(module.to_string(), count);
        Ok(())
    }

    /// Turns bundle `id` static or variable.
    pub fn set_kind(&mut self, id: u32, kind: Kind) -> Result<(), String> {
        let mut next = self.clone();
        let b = next
            .bundles
            .iter_mut()
            .find(|b| b.id == id && !b.is_default())
            .ok_or("The default bundle cannot be edited")?;
        b.kind = kind;
        if kind == Kind::Variable {
            b.modules.values_mut().for_each(|n| *n = 1);
        }
        next.check()?;
        *self = next;
        Ok(())
    }

    /// A new bundle with a number no other has; its number.
    pub fn add(&mut self, name: &str, kind: Kind) -> Result<u32, String> {
        let id = self.bundles.iter().map(|b| b.id).max().unwrap_or(0) + 1;
        let mut next = self.clone();
        next.bundles.push(Bundle::new(id, name, kind));
        next.check()?;
        *self = next;
        Ok(id)
    }

    /// A copy of bundle `id` under `name` (SYS-020); its number. A static copy of a bundle that
    /// used up a module is refused.
    pub fn copy(&mut self, id: u32, name: &str, kind: Kind) -> Result<u32, String> {
        let from = self.bundle(id).ok_or("There is no such bundle")?.clone();
        let modules = if from.is_default() {
            self.content(&from).into_iter().map(|m| (m, 1)).collect()
        } else {
            from.modules
        };
        let mut next = self.clone();
        let new = next.add(name, kind)?;
        let b = next.bundles.last_mut().ok_or("There is no such bundle")?;
        b.modules = modules;
        b.access = from.access;
        b.limits = from.limits;
        if kind == Kind::Variable {
            b.modules.values_mut().for_each(|n| *n = 1);
        }
        next.check()?;
        *self = next;
        Ok(new)
    }

    /// Adds the modules of the catalogue that bundle `id` does not name, as a new release
    /// brings them (SYS-019, "Update").
    pub fn add_new_modules(&mut self, id: u32) {
        for m in features::modules() {
            if self
                .bundle(id)
                .is_some_and(|b| !b.modules.contains_key(m.key))
                && self.has(m.key)
            {
                // A module that is used up stays out.
                let _ = self.set_count(id, m.key, 1);
            }
        }
    }

    /// Takes the modules there are none of out of bundle `id`.
    pub fn remove_missing(&mut self, id: u32) {
        let there: BTreeSet<String> = match self.bundle(id) {
            Some(b) => self.content(b),
            None => return,
        };
        if let Some(b) = self.bundles.iter_mut().find(|b| b.id == id) {
            b.modules.retain(|m, _| there.contains(m));
        }
    }

    /// The defined bundles as a file (SYS-020).
    pub fn export_bundles(&self) -> String {
        let bundles: Vec<Bundle> = self
            .bundles
            .iter()
            .filter(|b| !b.is_default())
            .cloned()
            .collect();
        serde_json::to_string_pretty(&BundleFile {
            seat_bundles: FORMAT,
            bundles,
        })
        .unwrap_or_default()
    }

    /// Adds the bundles of a file; how many. One of the same name is replaced. Modules this
    /// server does not know stay in, and the bundle's status says so.
    pub fn import_bundles(&mut self, text: &str) -> Result<usize, String> {
        let file: BundleFile =
            serde_json::from_str(text).map_err(|e| format!("This is no bundle file: {e}"))?;
        if file.seat_bundles > FORMAT {
            return Err("The bundle file comes from a newer version".into());
        }
        let n = file.bundles.len();
        let mut next = self.clone();
        for mut b in file.bundles {
            let old = next
                .bundles
                .iter()
                .position(|o| !o.is_default() && same(&o.name, &b.name));
            match old {
                Some(k) => {
                    b.id = next.bundles[k].id;
                    next.bundles[k] = b;
                }
                None => {
                    b.id = next.bundles.iter().map(|b| b.id).max().unwrap_or(0) + 1;
                    next.bundles.push(b);
                }
            }
        }
        next.check()?;
        *self = next;
        Ok(n)
    }

    /// Whether the server can work with it.
    pub fn check(&self) -> Result<(), String> {
        if self.format > FORMAT {
            return Err("The configuration comes from a newer version of the server".into());
        }
        if self.bundles.first().is_none_or(|b| !b.is_default()) {
            return Err("The default bundle is missing".into());
        }
        if self.bundles[0].kind != Kind::Static || !self.bundles[0].modules.is_empty() {
            return Err("The default bundle cannot be edited".into());
        }
        let (mut ids, mut names) = (BTreeSet::new(), BTreeSet::new());
        for b in &self.bundles {
            if b.name.trim().is_empty() {
                return Err("A bundle needs a name".into());
            }
            if !ids.insert(b.id) || !names.insert(b.name.trim().to_lowercase()) {
                return Err(format!("There are two bundles '{}'", b.name));
            }
            if b.modules.values().any(|n| *n == 0) {
                return Err(format!("'{}' holds a module zero times", b.name));
            }
            let mut who = BTreeSet::new();
            for a in &b.access {
                if a.principal != Principal::Everyone && a.principal.name().trim().is_empty() {
                    return Err("Enter the user's or group's name".into());
                }
                if !who.insert(&a.principal) {
                    return Err(format!("'{}' names '{}' twice", b.name, a.principal.name()));
                }
            }
        }
        for m in self.bundles.iter().flat_map(|b| b.modules.keys()) {
            // Of a module that is gone, an old bundle may still hold some: its status says so.
            if let Some(n) = self.quantity(m).filter(|n| *n > 0)
                && self.set_aside(m, None) > n
            {
                return Err(format!(
                    "The static bundles hold more of '{}' than there are",
                    features::module(m).map_or(m.as_str(), |m| m.label)
                ));
            }
        }
        if !SILENCE.contains(&self.silence) {
            return Err(format!(
                "The monitoring interval is {} to {} seconds",
                SILENCE.start(),
                SILENCE.end()
            ));
        }
        if self.max_borrow_days == 0 || self.keep == Keep::Days(0) {
            return Err("A period is one day at least".into());
        }
        for day in self.until.iter().chain(match &self.keep {
            Keep::Until(d) => Some(d),
            _ => None,
        }) {
            crate::datetime::parse_date(day)
                .ok_or_else(|| format!("'{day}' is no date (2027-01-31)"))?;
        }
        if self.failover == Failover::On && self.standby.trim().is_empty() {
            return Err("Enter the standby server's address".into());
        }
        Ok(())
    }

    /// Whether `who` may do what `allowed` reads (SYS-021): somebody named must allow it, and
    /// "Not permitted" wins over "Allowed".
    fn may(&self, b: &Bundle, who: &Person, allowed: impl Fn(&Access) -> bool) -> bool {
        if !self.rights {
            return true;
        }
        let mut named = b.access.iter().filter(|a| who.is(&a.principal)).peekable();
        named.peek().is_some() && named.all(allowed)
    }

    fn expired(&self, now: i64) -> bool {
        self.until
            .as_deref()
            .and_then(crate::datetime::parse_date)
            .is_some_and(|d| now >= d + DAY)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct BundleFile {
    seat_bundles: u32,
    bundles: Vec<Bundle>,
}

/// Whether two names are the same one: user and computer names have no case.
pub fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// The domain of account name `DOMAIN\name`.
pub fn domain(user: &str) -> Option<&str> {
    user.split_once('\\').map(|(d, _)| d)
}

/// Who asks, and from which computer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Person {
    pub user: String,
    pub computer: String,
    pub groups: Vec<String>,
    /// Signed in with a password of the server's own.
    pub account: bool,
    /// From another domain than the server.
    pub foreign: bool,
}

impl Person {
    fn is(&self, p: &Principal) -> bool {
        match p {
            Principal::Everyone => true,
            Principal::Account(n) => self.account && same(n, &self.user),
            Principal::Group(n) => {
                !self.account && self.groups.iter().any(|g| names_the_same(n, g))
            }
            Principal::User(n) => !self.account && names_the_same(n, &self.user),
        }
    }
}

/// Whether the name `given` means `full`. A name given without a domain means that name in any.
fn names_the_same(given: &str, full: &str) -> bool {
    same(given, full)
        || (!given.contains('\\') && full.rsplit_once('\\').is_some_and(|(_, n)| same(given, n)))
}

/// A program that has a seat (SYS-022).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub id: String,
    pub user: String,
    pub computer: String,
    pub bundle: u32,
    /// What it occupies.
    pub modules: BTreeSet<String>,
    pub started: i64,
    pub seen: i64,
    /// The program's version.
    pub version: String,
}

/// A borrowed seat (SYS-025).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Loan {
    pub id: String,
    pub user: String,
    pub computer: String,
    pub bundle: u32,
    pub modules: BTreeSet<String>,
    pub from: i64,
    /// The first second it no longer holds.
    pub until: i64,
}

/// What happened (SYS-031).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Occupied,
    Released,
    Borrowed,
    Returned,
    ServerStart,
    ServerStop,
    /// No event: how things stand when a day's log begins, for reports that also list what
    /// nobody used.
    Standing,
}

impl Action {
    pub fn key(self) -> &'static str {
        match self {
            Action::Occupied => "in",
            Action::Released => "out",
            Action::Borrowed => "borrowed",
            Action::Returned => "returned",
            Action::ServerStart => "start",
            Action::ServerStop => "stop",
            Action::Standing => "",
        }
    }
}

/// How many of a module there are and what became of them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counts {
    /// What the bundle has of it; none is any number.
    pub issued: Option<u32>,
    pub used: u32,
    /// How many may be borrowed.
    pub borrowable: Option<u32>,
    pub borrowed: u32,
    pub free: Option<u32>,
}

/// An event as the engine tells it; the log adds its number and the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    /// When it was written down.
    pub logged: i64,
    /// When it happened: a lost client went earlier than the server noticed.
    pub time: i64,
    pub action: Action,
    /// Why it did not succeed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused: Option<Refusal>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    pub user: String,
    /// The user's number since the server started; 0 is the server itself.
    pub user_id: u32,
    pub computer: String,
    pub bundle_id: u32,
    pub bundle: String,
    #[serde(default)]
    pub kind: Kind,
    pub module: String,
    /// Whether the event changed a count: a second program at the same seat does not.
    pub changing: bool,
    #[serde(default)]
    pub counts: Counts,
    /// When a borrowed seat ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<i64>,
}

/// Why somebody gets no seat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    NotPermitted,
    /// All units are taken.
    NotAvailable,
    /// The bundle lacks what it needs.
    RequiredUnavailable,
    /// The most computers there may be are there.
    UserQuota,
    BorrowNotPossible,
    BorrowQuota,
    /// The configured period of the modules is over.
    Expired,
    /// Another domain, which the server does not take.
    OtherDomain,
    /// The bundle does not have the module.
    NotInBundle,
    /// The server does not know the seat: it was restarted, or gave the seat back.
    NoSeat,
    /// The program's version does not fit the server's.
    Version,
    /// The standby server does not serve now.
    Standby,
    /// Sign in with the password.
    Password,
}

impl Refusal {
    pub fn text(self) -> &'static str {
        match self {
            Refusal::NotPermitted => "You are not permitted to use this bundle",
            Refusal::NotAvailable => "No seat is free",
            Refusal::RequiredUnavailable => "The bundle lacks a module it needs",
            Refusal::UserQuota => "No more computers may use the program at the same time",
            Refusal::BorrowNotPossible => "This cannot be borrowed",
            Refusal::BorrowQuota => "No more may be borrowed",
            Refusal::Expired => "The period the seats are set up for is over",
            Refusal::OtherDomain => "Users of another domain may not use this seat server",
            Refusal::NotInBundle => "The module is not in your bundle",
            Refusal::NoSeat => "The server has given your seat back",
            Refusal::Version => {
                "The seat server and the program are of versions that do not fit: update the programs first, then the server"
            }
            Refusal::Standby => "The standby seat server gives out no seats now",
            Refusal::Password => "The user name or the password is wrong",
        }
    }
}

/// What a loan is asked for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Borrowing {
    /// The number the loan gets.
    pub id: String,
    pub bundle: u32,
    /// Empty for the whole bundle.
    pub modules: BTreeSet<String>,
    pub days: u32,
    /// The administrator lends to somebody the rights leave out (SYS-025).
    pub ignore_rights: bool,
}

/// The seats: what is configured and who holds what.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Seats {
    pub configuration: Configuration,
    pub sessions: Vec<Session>,
    pub loans: Vec<Loan>,
    /// Users in the order they came; their place is their number.
    users: Vec<String>,
    events: Vec<Event>,
}

/// Somebody at a computer with a bundle: any number of programs there are one seat.
type Seat = (u32, String, String);

impl Seats {
    pub fn new(configuration: Configuration, loans: Vec<Loan>) -> Seats {
        Seats {
            configuration,
            loans,
            ..Default::default()
        }
    }

    /// What happened since this was last asked.
    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    pub fn session(&self, id: &str) -> Option<&Session> {
        self.sessions.iter().find(|s| s.id == id)
    }

    /// The seats that hold `module`, with their bundle.
    fn holders(&self, module: &str) -> BTreeSet<Seat> {
        let seat = |bundle: u32, user: &str, computer: &str| {
            (bundle, user.to_lowercase(), computer.to_lowercase())
        };
        let in_use = self
            .sessions
            .iter()
            .filter(|s| s.modules.contains(module))
            .map(|s| seat(s.bundle, &s.user, &s.computer));
        let lent = self
            .loans
            .iter()
            .filter(|l| l.modules.contains(module))
            .map(|l| seat(l.bundle, &l.user, &l.computer));
        in_use.chain(lent).collect()
    }

    /// How many of `module` bundle `b` can still give out.
    fn free(&self, b: &Bundle, module: &str) -> Option<u32> {
        let c = &self.configuration;
        let held = self.holders(module);
        let count = |of: &dyn Fn(u32) -> bool| held.iter().filter(|s| of(s.0)).count() as u32;
        if b.keeps() {
            let own = b.modules.get(module).copied().unwrap_or(0);
            // A module there is any number of is counted by the bundle all the same.
            let there = smaller(c.quantity(module), Some(own));
            less(there, count(&|id| id == b.id))
        } else {
            let keeps = |id: u32| c.bundle(id).is_some_and(Bundle::keeps);
            less(c.pool(module), count(&|id| !keeps(id)))
        }
    }

    /// The numbers of `module` in bundle `b`.
    pub fn counts(&self, b: &Bundle, module: &str) -> Counts {
        let of = |s: &&Seat| s.0 == b.id;
        let holders = self.holders(module);
        let lent: BTreeSet<Seat> = self
            .loans
            .iter()
            .filter(|l| l.modules.contains(module))
            .map(|l| (l.bundle, l.user.to_lowercase(), l.computer.to_lowercase()))
            .collect();
        let borrowed = lent.iter().filter(of).count() as u32;
        let issued = if b.keeps() {
            Some(b.modules.get(module).copied().unwrap_or(0))
        } else {
            self.configuration.pool(module)
        };
        Counts {
            issued,
            used: (holders.iter().filter(of).count() as u32).saturating_sub(borrowed),
            borrowable: smaller(issued, self.limits(b, module).number),
            borrowed,
            free: self.free(b, module),
        }
    }

    fn limits(&self, b: &Bundle, module: &str) -> Limits {
        match self.configuration.borrow.get(module) {
            Some(l) if b.is_default() => *l,
            _ => b.limits,
        }
    }

    fn user_id(&mut self, user: &str) -> u32 {
        let k = match self.users.iter().position(|u| same(u, user)) {
            Some(k) => k,
            None => {
                self.users.push(user.to_string());
                self.users.len() - 1
            }
        };
        k as u32 + 1
    }

    /// Notes that something happened to `modules` of `bundle`.
    fn note(&mut self, mut e: Event, modules: impl IntoIterator<Item = String>) {
        e.user_id = self.user_id(&e.user);
        let bundle = self.configuration.bundle(e.bundle_id).cloned();
        if let Some(b) = &bundle {
            (e.bundle, e.kind) = (b.name.clone(), b.kind);
        }
        for module in modules {
            let counts = bundle
                .as_ref()
                .map(|b| self.counts(b, &module))
                .unwrap_or_default();
            self.events.push(Event {
                module,
                counts,
                ..e.clone()
            });
        }
    }

    fn event(action: Action, user: &str, computer: &str, bundle: u32, now: i64) -> Event {
        Event {
            logged: now,
            time: now,
            action,
            refused: None,
            text: String::new(),
            user: user.to_string(),
            user_id: 0,
            computer: computer.to_string(),
            bundle_id: bundle,
            bundle: String::new(),
            kind: Kind::Static,
            module: String::new(),
            changing: true,
            counts: Counts::default(),
            until: None,
        }
    }

    fn refuse<T>(
        &mut self,
        action: Action,
        who: &Person,
        bundle: u32,
        module: &str,
        why: Refusal,
        now: i64,
    ) -> Result<T, Refusal> {
        let e = Event {
            refused: Some(why),
            text: why.text().to_string(),
            changing: false,
            ..Self::event(action, &who.user, &who.computer, bundle, now)
        };
        self.note(e, [module.to_string()]);
        Err(why)
    }

    /// The event for the server itself, which has no user.
    pub fn server_event(&mut self, action: Action, now: i64) {
        self.events.push(Self::event(action, "", "", 0, now));
    }

    /// How every bundle's modules stand now, for the start of a day's log.
    pub fn standing(&self, now: i64) -> Vec<Event> {
        let c = &self.configuration;
        c.bundles
            .iter()
            .flat_map(|b| c.content(b).into_iter().map(move |m| (b, m)))
            .map(|(b, module)| Event {
                bundle: b.name.clone(),
                kind: b.kind,
                counts: self.counts(b, &module),
                module,
                changing: false,
                ..Self::event(Action::Standing, "", "", b.id, now)
            })
            .collect()
    }

    /// Whether `who` has a seat of bundle `bundle` with `module` already.
    fn at_seat(&self, who: &Person, bundle: u32, module: &str) -> bool {
        self.holders(module).contains(&(
            bundle,
            who.user.to_lowercase(),
            who.computer.to_lowercase(),
        ))
    }

    fn computers(&self) -> BTreeSet<String> {
        let loans = self.loans.iter().map(|l| l.computer.to_lowercase());
        let sessions = self.sessions.iter().map(|s| s.computer.to_lowercase());
        sessions.chain(loans).collect()
    }

    /// Why `who` cannot start bundle `b` at all, whatever is free.
    fn barred(&self, who: &Person, b: &Bundle, now: i64) -> Option<Refusal> {
        let c = &self.configuration;
        if c.expired(now) {
            Some(Refusal::Expired)
        } else if who.foreign && !who.account && !c.cross_domain {
            Some(Refusal::OtherDomain)
        } else if !c.may(b, who, |a| a.may_use) {
            Some(Refusal::NotPermitted)
        } else if c.status(b) == Status::Error {
            Some(Refusal::RequiredUnavailable)
        } else {
            None
        }
    }

    /// Gives `who` a seat with bundle `bundle` under session number `id` (SYS-022). `also` are
    /// the modules a program that comes back had; those that are gone it does without.
    pub fn start(
        &mut self,
        id: &str,
        who: &Person,
        version: &str,
        bundle: u32,
        also: &BTreeSet<String>,
        now: i64,
    ) -> Result<(), Refusal> {
        let act = Action::Occupied;
        let Some(b) = self.configuration.bundle(bundle).cloned() else {
            return self.refuse(act, who, bundle, BASE, Refusal::RequiredUnavailable, now);
        };
        if let Some(why) = self.barred(who, &b, now) {
            return self.refuse(act, who, bundle, BASE, why, now);
        }
        let computers = self.computers();
        if let Some(most) = self.configuration.max_computers
            && !computers.contains(&who.computer.to_lowercase())
            && computers.len() >= most as usize
        {
            return self.refuse(act, who, bundle, BASE, Refusal::UserQuota, now);
        }
        // A variable bundle takes everything at once; another only what every program needs.
        let needs: BTreeSet<String> = match b.kind {
            Kind::Variable => self.configuration.content(&b),
            Kind::Static => [BASE.to_string()].into(),
        };
        for m in &needs {
            if !self.at_seat(who, bundle, m) && self.free(&b, m) == Some(0) {
                return self.refuse(act, who, bundle, m, Refusal::NotAvailable, now);
            }
        }
        self.sessions.push(Session {
            id: id.to_string(),
            user: who.user.clone(),
            computer: who.computer.clone(),
            bundle,
            modules: BTreeSet::new(),
            started: now,
            seen: now,
            version: version.to_string(),
        });
        for m in needs {
            self.take(id, &m, now);
        }
        for m in also {
            let _ = self.occupy(id, m, now);
        }
        Ok(())
    }

    /// Puts `module` to session `id`, which may have it.
    fn take(&mut self, id: &str, module: &str, now: i64) {
        let Some(k) = self.sessions.iter().position(|s| s.id == id) else {
            return;
        };
        let s = &self.sessions[k];
        let who = Person {
            user: s.user.clone(),
            computer: s.computer.clone(),
            ..Default::default()
        };
        let first = !self.at_seat(&who, s.bundle, module);
        let e = Event {
            changing: first,
            ..Self::event(Action::Occupied, &s.user, &s.computer, s.bundle, now)
        };
        self.sessions[k].modules.insert(module.to_string());
        self.note(e, [module.to_string()]);
    }

    /// Session `id` needs `module` from now on.
    pub fn occupy(&mut self, id: &str, module: &str, now: i64) -> Result<(), Refusal> {
        let s = self.session(id).ok_or(Refusal::NoSeat)?;
        if s.modules.contains(module) {
            return Ok(());
        }
        let who = Person {
            user: s.user.clone(),
            computer: s.computer.clone(),
            ..Default::default()
        };
        let bundle = s.bundle;
        let act = Action::Occupied;
        let Some(b) = self.configuration.bundle(bundle).cloned() else {
            return self.refuse(act, &who, bundle, module, Refusal::NotInBundle, now);
        };
        if !self.configuration.content(&b).contains(module) {
            return self.refuse(act, &who, bundle, module, Refusal::NotInBundle, now);
        }
        if !self.at_seat(&who, bundle, module) && self.free(&b, module) == Some(0) {
            return self.refuse(act, &who, bundle, module, Refusal::NotAvailable, now);
        }
        self.take(id, module, now);
        Ok(())
    }

    /// Session `id` is still there.
    pub fn beat(&mut self, id: &str, now: i64) -> Result<(), Refusal> {
        let s = self
            .sessions
            .iter_mut()
            .find(|s| s.id == id)
            .ok_or(Refusal::NoSeat)?;
        s.seen = now;
        Ok(())
    }

    /// Session `id` ends.
    pub fn release(&mut self, id: &str, now: i64) {
        self.end(id, "", now, now);
    }

    fn end(&mut self, id: &str, text: &str, time: i64, now: i64) {
        let Some(k) = self.sessions.iter().position(|s| s.id == id) else {
            return;
        };
        let s = self.sessions.remove(k);
        let who = Person {
            user: s.user.clone(),
            computer: s.computer.clone(),
            ..Default::default()
        };
        for m in &s.modules {
            let e = Event {
                time,
                text: text.to_string(),
                changing: !self.at_seat(&who, s.bundle, m),
                ..Self::event(Action::Released, &s.user, &s.computer, s.bundle, now)
            };
            self.note(e, [m.clone()]);
        }
    }

    /// Gives back what clients that are gone held, and what was borrowed until now.
    pub fn tidy(&mut self, now: i64) {
        let silence = i64::from(self.configuration.silence);
        let gone: Vec<(String, i64)> = self
            .sessions
            .iter()
            .filter(|s| now - s.seen > silence)
            .map(|s| (s.id.clone(), s.seen))
            .collect();
        for (id, seen) in gone {
            self.end(&id, "The program did not answer", seen, now);
        }
        let over: Vec<Loan> = self
            .loans
            .iter()
            .filter(|l| l.until <= now)
            .cloned()
            .collect();
        for l in over {
            self.close(&l, "The borrow period expired", l.until, now);
        }
    }

    fn close(&mut self, l: &Loan, text: &str, time: i64, now: i64) {
        self.loans.retain(|o| o.id != l.id);
        let e = Event {
            time,
            text: text.to_string(),
            until: Some(l.until),
            ..Self::event(Action::Returned, &l.user, &l.computer, l.bundle, now)
        };
        self.note(e, l.modules.clone());
    }

    /// The longest `who` may borrow `modules` of `b`, in days.
    fn longest(&self, b: &Bundle, modules: &BTreeSet<String>) -> u32 {
        let c = &self.configuration;
        modules
            .iter()
            .filter_map(|m| self.limits(b, m).days)
            .fold(c.max_borrow_days, u32::min)
    }

    /// Lends `who` modules of a bundle (SYS-024, SYS-025). More days than allowed become as
    /// many as are allowed.
    pub fn borrow(&mut self, who: &Person, ask: &Borrowing, now: i64) -> Result<Loan, Refusal> {
        let act = Action::Borrowed;
        let id = ask.bundle;
        let Some(b) = self.configuration.bundle(id).cloned() else {
            return self.refuse(act, who, id, BASE, Refusal::BorrowNotPossible, now);
        };
        match self.barred(who, &b, now) {
            None => {}
            Some(Refusal::NotPermitted) if ask.ignore_rights => {}
            Some(why) => return self.refuse(act, who, id, BASE, why, now),
        }
        if !ask.ignore_rights && !self.configuration.may(&b, who, |a| a.may_borrow) {
            return self.refuse(act, who, id, BASE, Refusal::NotPermitted, now);
        }
        let content = self.configuration.content(&b);
        let mut modules = if ask.modules.is_empty() || b.kind == Kind::Variable {
            content.clone()
        } else {
            ask.modules.clone()
        };
        modules.insert(BASE.to_string());
        if ask.days == 0 || !modules.is_subset(&content) {
            return self.refuse(act, who, id, BASE, Refusal::BorrowNotPossible, now);
        }
        let borrowing: BTreeSet<String> = self
            .loans
            .iter()
            .map(|l| l.computer.to_lowercase())
            .collect();
        let here = who.computer.to_lowercase();
        let (all, c) = (self.computers(), &self.configuration);
        let full = |most: Option<u32>, there: &BTreeSet<String>| {
            most.is_some_and(|m| !there.contains(&here) && there.len() >= m as usize)
        };
        if full(c.max_borrowing_computers, &borrowing) || full(c.max_computers, &all) {
            return self.refuse(act, who, id, BASE, Refusal::UserQuota, now);
        }
        // How many systems the computer would have in all.
        let system = |m: &&String| {
            features::module(m).is_some_and(|m| m.kind == features::ModuleKind::System)
        };
        let systems: BTreeSet<&String> = self
            .loans
            .iter()
            .filter(|l| l.computer.to_lowercase() == here)
            .flat_map(|l| &l.modules)
            .chain(&modules)
            .filter(system)
            .collect();
        for m in &modules {
            let limits = self.limits(&b, m);
            let most = smaller(limits.per_computer, self.configuration.borrow_per_computer);
            if most.is_some_and(|n| systems.len() > n as usize) {
                return self.refuse(act, who, id, m, Refusal::BorrowQuota, now);
            }
            if self.at_seat(who, id, m) && !self.lent_to(who, id, m) {
                // The seat they sit at becomes the borrowed one.
            } else if self.free(&b, m) == Some(0) {
                return self.refuse(act, who, id, m, Refusal::NotAvailable, now);
            }
            if limits
                .number
                .is_some_and(|n| self.counts(&b, m).borrowed >= n)
            {
                return self.refuse(act, who, id, m, Refusal::BorrowQuota, now);
            }
        }
        let days = ask.days.min(self.longest(&b, &modules));
        let loan = Loan {
            id: ask.id.clone(),
            user: who.user.clone(),
            computer: who.computer.clone(),
            bundle: id,
            modules,
            from: now,
            until: now + i64::from(days) * DAY,
        };
        self.loans.push(loan.clone());
        self.note_loan(&loan, now);
        Ok(loan)
    }

    fn lent_to(&self, who: &Person, bundle: u32, module: &str) -> bool {
        self.loans.iter().any(|l| {
            l.bundle == bundle
                && same(&l.user, &who.user)
                && same(&l.computer, &who.computer)
                && l.modules.contains(module)
        })
    }

    fn note_loan(&mut self, l: &Loan, now: i64) {
        let e = Event {
            until: Some(l.until),
            ..Self::event(Action::Borrowed, &l.user, &l.computer, l.bundle, now)
        };
        self.note(e, l.modules.clone());
    }

    /// Lends loan `id` for `days` more, counted from now.
    pub fn extend(
        &mut self,
        who: &Person,
        id: &str,
        days: u32,
        ignore_rights: bool,
        now: i64,
    ) -> Result<Loan, Refusal> {
        let l = self
            .loans
            .iter()
            .find(|l| l.id == id)
            .cloned()
            .ok_or(Refusal::NoSeat)?;
        let act = Action::Borrowed;
        let Some(b) = self.configuration.bundle(l.bundle).cloned() else {
            return self.refuse(act, who, l.bundle, BASE, Refusal::BorrowNotPossible, now);
        };
        if self.configuration.expired(now) {
            return self.refuse(act, who, l.bundle, BASE, Refusal::Expired, now);
        }
        if !ignore_rights
            && !self
                .configuration
                .may(&b, who, |a| a.may_use && a.may_borrow)
        {
            return self.refuse(act, who, l.bundle, BASE, Refusal::NotPermitted, now);
        }
        if days == 0 {
            return self.refuse(act, who, l.bundle, BASE, Refusal::BorrowNotPossible, now);
        }
        let days = days.min(self.longest(&b, &l.modules));
        let l = Loan {
            until: now + i64::from(days) * DAY,
            ..l
        };
        for o in &mut self.loans {
            if o.id == id {
                *o = l.clone();
            }
        }
        self.note_loan(&l, now);
        Ok(l)
    }

    /// Loan `id` is back.
    pub fn give_back(&mut self, id: &str, now: i64) -> Result<(), Refusal> {
        let l = self
            .loans
            .iter()
            .find(|l| l.id == id)
            .cloned()
            .ok_or(Refusal::NoSeat)?;
        self.close(&l, "", now, now);
        Ok(())
    }

    /// The bundles `who` may choose from, with why one cannot be started now.
    pub fn choices(&self, who: &Person, now: i64) -> Vec<Choice> {
        let c = &self.configuration;
        c.bundles
            .iter()
            .filter(|b| c.may(b, who, |a| a.may_use))
            .map(|b| {
                let modules = c.content(b);
                let taken = |m: &String| !self.at_seat(who, b.id, m) && self.free(b, m) == Some(0);
                let full = match b.kind {
                    Kind::Variable => modules.iter().any(taken),
                    Kind::Static => taken(&BASE.to_string()),
                };
                Choice {
                    id: b.id,
                    name: b.name.clone(),
                    kind: b.kind,
                    status: c.status(b),
                    refused: self
                        .barred(who, b, now)
                        .or(full.then_some(Refusal::NotAvailable)),
                    may_borrow: c.may(b, who, |a| a.may_borrow),
                    longest: self.longest(b, &modules),
                    modules,
                }
            })
            .collect()
    }
}

/// A bundle as a client is offered it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    pub id: u32,
    pub name: String,
    pub kind: Kind,
    pub status: Status,
    pub modules: BTreeSet<String>,
    /// Why it cannot be started now.
    pub refused: Option<Refusal>,
    pub may_borrow: bool,
    /// The most days it is lent for.
    pub longest: u32,
}

// What goes between the servers and the programs.

/// Who asks for something. The server looks up the groups itself.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Caller {
    pub protocol: u32,
    pub version: String,
    /// The account's name, on Windows with its domain.
    pub user: String,
    pub computer: String,
    /// For an account of the seat server's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartRequest {
    pub caller: Caller,
    pub bundle: u32,
    /// What a program that comes back occupied.
    #[serde(default)]
    pub modules: BTreeSet<String>,
    /// The session it had, which the standby server may know.
    #[serde(default)]
    pub session: String,
}

/// A seat was given out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Started {
    /// The session's secret number.
    pub session: String,
    pub bundle: Choice,
    /// Seconds between two signs of life.
    pub rhythm: u32,
    /// Where the standby server answers programs.
    pub standby: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BorrowRequest {
    pub caller: Caller,
    pub bundle: u32,
    #[serde(default)]
    pub modules: BTreeSet<String>,
    pub days: u32,
    /// The loan to extend.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub extend: String,
}

/// The file a computer without a connection borrows with (SYS-025): the administrator makes a
/// [`Confirmation`] of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestFile {
    pub seat_request: u32,
    /// The number the loan gets, so that the confirmation fits this request only.
    pub number: String,
    pub user: String,
    pub computer: String,
    pub days: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub extend: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Confirmation {
    pub seat_confirmation: u32,
    /// The number of the request.
    pub number: String,
    pub loan: Lent,
}

/// A loan as the borrowing computer keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lent {
    pub loan: Loan,
    pub bundle: String,
    /// The server it goes back to.
    pub server: String,
}

/// Modules somebody asks the administrators for (CLD-015).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleRequest {
    pub id: String,
    pub user: String,
    pub computer: String,
    pub modules: BTreeSet<String>,
    pub time: i64,
}

/// What the administrator lends a computer without a connection (SYS-025).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfirmRequest {
    pub request: RequestFile,
    pub bundle: u32,
    #[serde(default)]
    pub modules: BTreeSet<String>,
    pub days: u32,
    pub ignore_rights: bool,
}

/// The administrator's password, for a sign-in or, with `new`, to change it.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Password {
    pub password: String,
    #[serde(default)]
    pub new: String,
}

/// An account of the server's own, made or given another password; removed without one.
#[derive(Clone, Serialize, Deserialize)]
pub struct AccountChange {
    pub name: String,
    pub password: Option<String>,
}

/// A user or group of the server's directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectoryEntry {
    pub principal: Principal,
    pub description: String,
}

/// The primary server as the standby server is told it.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct PrimaryServer {
    pub address: String,
    /// The pairing code the primary server shows; the one kept when empty.
    pub code: String,
}

/// What a server says to anybody.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Health {
    pub name: String,
    pub version: String,
    pub protocol: u32,
    pub role: Role,
}

/// What the server says no with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Refused {
    pub why: Option<Refusal>,
    pub error: String,
}

/// Which part a server plays.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    #[default]
    Primary,
    Standby,
}

impl Role {
    pub fn label(self) -> &'static str {
        match self {
            Role::Primary => "Primary server",
            Role::Standby => "Standby server",
        }
    }
}

/// How the two servers stand to each other (SYS-028).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pairing {
    /// The other server.
    pub other: String,
    /// Whether it answered lately.
    pub connected: bool,
    /// Until when the standby server may stand in.
    pub valid_until: Option<i64>,
    /// Since when the standby server gives out seats.
    pub serving_since: Option<i64>,
    /// Until when it may not, after it did so for a day or longer.
    pub locked_until: Option<i64>,
    /// What went wrong last.
    pub error: String,
}

/// One module of one bundle in the monitor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row {
    pub bundle: String,
    pub module: String,
    pub counts: Counts,
    /// Who has it, as `user (computer)`; empty where the monitor shows no names.
    pub holders: Vec<String>,
}

/// An event with its number and the server that saw it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    /// From 1 on each day; 0 for how things stood when the day's log began.
    pub id: u32,
    pub server: Role,
    #[serde(flatten)]
    pub event: Event,
}

/// What a report is made of: a part of the usage log and the server it is from.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Excerpt {
    pub server: String,
    pub version: String,
    /// The last day the modules are given out on; empty when there is none.
    pub until: String,
    pub records: Vec<Record>,
}

/// What the monitor shows (SYS-027).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Overview {
    pub name: String,
    pub version: String,
    pub role: Role,
    /// Whether it gives out seats now.
    pub serving: bool,
    pub started: i64,
    pub pairing: Pairing,
    pub rows: Vec<Row>,
    /// None when names are only shown with the password.
    pub sessions: Option<Vec<Session>>,
    pub loans: Option<Vec<Loan>>,
    pub computers: u32,
}

/// What the administration tool works on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Administration {
    pub role: Role,
    /// As last applied.
    pub configuration: Configuration,
    /// Whether it differs from what the service uses.
    pub unpublished: bool,
    pub accounts: Vec<String>,
    pub requests: Vec<ModuleRequest>,
    pub pairing: Pairing,
    /// What the standby server has to be told to belong to this one.
    pub pairing_code: String,
    /// What went wrong in the service, such as a usage log that cannot be written.
    pub problems: Vec<String>,
}

/// Where the program finds a seat server: `host:port`, or `https://host:port` for one with a
/// certificate. The port has to be there (SYS-023).
pub fn address(text: &str) -> Result<String, String> {
    let wrong = || {
        format!(
            "'{}' is no address such as seats.example.com:8660",
            text.trim()
        )
    };
    let t = text.trim().trim_end_matches('/');
    let (scheme, rest) = match t.split_once("://") {
        Some(("http", r)) => ("http", r),
        Some(("https", r)) => ("https", r),
        Some(_) => return Err(wrong()),
        None => ("http", t),
    };
    let (host, port) = rest.rsplit_once(':').ok_or_else(wrong)?;
    let name = |h: &str| {
        !h.is_empty()
            && !h.contains(|c: char| c.is_whitespace() || c.is_control() || "/?#@:[]\\".contains(c))
    };
    // An IPv6 address stands in brackets.
    let known = match host.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
        Some(h) => h.parse::<std::net::Ipv6Addr>().is_ok(),
        None => name(host),
    };
    match port.parse::<u16>() {
        Ok(p) if p > 0 && known => Ok(format!("{scheme}://{host}:{p}")),
        _ => Err(wrong()),
    }
}

/// Whether a password may go to `address`: encrypted, or not over a network at all.
pub fn takes_secrets(address: &str) -> bool {
    let host = address
        .strip_prefix("http://")
        .and_then(|r| r.rsplit_once(':'))
        .map(|(h, _)| h.trim_matches(['[', ']']));
    address.starts_with("https://")
        || host.is_some_and(|h| {
            h == "localhost" || h.parse::<std::net::IpAddr>().is_ok_and(|a| a.is_loopback())
        })
}

/// Which modules this installation may use, set without a server (SYS-018): `modules.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Policy {
    /// The modules that may be used; all when not given.
    pub enabled: Option<BTreeSet<String>>,
    pub disabled: BTreeSet<String>,
}

impl Policy {
    pub fn parse(text: &str) -> Result<Policy, String> {
        let p: Policy = toml::from_str(text).map_err(|e| e.to_string())?;
        let named = p.enabled.iter().flatten().chain(&p.disabled);
        if let Some(m) = named.into_iter().find(|m| features::module(m).is_none()) {
            return Err(format!("there is no module '{m}'"));
        }
        if p.disabled.contains(BASE) {
            return Err(format!("the program needs the module '{BASE}'"));
        }
        Ok(p)
    }

    pub fn modules(&self) -> BTreeSet<String> {
        features::modules()
            .map(|m| m.key)
            .filter(|m| {
                *m == BASE
                    || (self.enabled.as_ref().is_none_or(|e| e.contains(*m))
                        && !self.disabled.contains(*m))
            })
            .map(String::from)
            .collect()
    }
}

#[cfg(test)]
mod tests;
