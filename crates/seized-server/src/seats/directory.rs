//! Whose groups count (SYS-021): the seat server asks its own computer's directory, never the
//! program that wants a seat.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, PoisonError};

use seized_core::seats::{Configuration, Principal, same};
use seized_store::os_directory::{self, Entry};

/// The users and groups a server knows.
pub trait Directory: Send + Sync {
    fn groups_of(&self, user: &str) -> Result<Vec<String>, String>;
    fn members_of(&self, group: &str) -> Result<Vec<String>, String>;
    fn entries(&self, find: &str) -> Result<Vec<Entry>, String>;
    /// The domain in front of its own names.
    fn domain(&self) -> Option<String>;
}

/// The operating system's.
pub struct System;

impl Directory for System {
    fn groups_of(&self, user: &str) -> Result<Vec<String>, String> {
        os_directory::groups_of(user)
    }
    fn members_of(&self, group: &str) -> Result<Vec<String>, String> {
        os_directory::members_of(group)
    }
    fn entries(&self, find: &str) -> Result<Vec<Entry>, String> {
        os_directory::entries(find)
    }
    fn domain(&self) -> Option<String> {
        os_directory::domain()
    }
}

/// How long a membership is taken for known, in seconds.
const KNOWN: i64 = 15 * 60;

pub(super) struct Cache {
    directory: Arc<dyn Directory>,
    domain: Option<String>,
    /// The members of the groups with rights, as they were when the service started; none
    /// while changes are followed.
    fixed: Option<BTreeMap<String, Vec<String>>>,
    known: Mutex<HashMap<String, (i64, Vec<String>)>>,
}

impl Cache {
    /// Asks for the members of the groups `c` names, when it does not follow changes.
    pub fn new(directory: Arc<dyn Directory>, c: &Configuration) -> Cache {
        let fixed = (c.rights && !c.follow_groups).then(|| {
            c.bundles
                .iter()
                .flat_map(|b| &b.access)
                .filter_map(|a| match &a.principal {
                    Principal::Group(g) => Some(g.clone()),
                    _ => None,
                })
                .map(|g| {
                    let members = directory.members_of(&g).unwrap_or_else(|e| {
                        eprintln!("seized-server seats: {g}: {e}");
                        Vec::new()
                    });
                    (g, members)
                })
                .collect()
        });
        Cache {
            domain: directory.domain(),
            directory,
            fixed,
            known: Mutex::default(),
        }
    }

    pub fn directory(&self) -> &dyn Directory {
        &*self.directory
    }

    /// Whether `domain` is the server's own.
    pub fn is_own(&self, domain: &str) -> bool {
        self.domain.as_deref().is_some_and(|d| same(d, domain))
    }

    /// The groups of `user`. A directory that does not answer gives none, so that a missing
    /// answer never opens a bundle.
    pub fn of(&self, user: &str, follow: bool, now: i64) -> Vec<String> {
        if let Some(fixed) = self.fixed.as_ref().filter(|_| !follow) {
            let has = |members: &[String]| {
                members.iter().any(|m| {
                    let short = |n: &str| n.rsplit('\\').next().unwrap_or(n).to_string();
                    // One of both may come without its domain.
                    same(m, user)
                        || (m.contains('\\') != user.contains('\\')
                            && same(&short(m), &short(user)))
                })
            };
            return fixed
                .iter()
                .filter(|(_, m)| has(m))
                .map(|(g, _)| g.clone())
                .collect();
        }
        let key = user.to_lowercase();
        let known = || self.known.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((at, groups)) = known().get(&key)
            && now - at < KNOWN
        {
            return groups.clone();
        }
        // Not under the lock: a slow directory holds up nobody else.
        let groups = match self.directory.groups_of(user) {
            Ok(g) => g,
            Err(e) => {
                eprintln!("seized-server seats: {user}: {e}");
                return Vec::new();
            }
        };
        let mut all = known();
        all.retain(|_, (at, _)| now - *at < KNOWN);
        all.insert(key, (now, groups.clone()));
        groups
    }
}
