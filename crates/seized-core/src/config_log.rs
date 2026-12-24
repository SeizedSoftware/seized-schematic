//! The configurator's message log (T11.16; spec ECM-022): every user action with the
//! messages it produced, kept as a tree (actions holding their messages), with read marks,
//! severity filters and retention by number of actions and by age.
//!
//! The log belongs to the user, not to the model: it records what this user did, and the
//! program keeps it from one session to the next. Times are seconds since the Unix epoch, given by the caller, so retention
//! can be tested without waiting.

use crate::object::ObjectId;
use serde::{Deserialize, Serialize};

/// A message's severity (ECM-022: the log's decorators and filters; ECA-051's choice).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Severity {
    Error,
    Warning,
    Info,
    Other,
}

impl Severity {
    pub const ALL: [Severity; 4] = [
        Severity::Error,
        Severity::Warning,
        Severity::Info,
        Severity::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Severity::Error => "Error",
            Severity::Warning => "Warning",
            Severity::Info => "Info",
            Severity::Other => "Other",
        }
    }
}

/// An action or a message in the log.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub text: String,
    pub severity: Severity,
    /// The object the message is about: shown in the status line, opened by a click.
    pub object: Option<ObjectId>,
    /// When it was logged, in seconds since the Unix epoch.
    pub at: u64,
    pub read: bool,
    /// An action's sub-actions and messages.
    pub children: Vec<Entry>,
}

impl Entry {
    fn new(text: &str, severity: Severity, object: Option<ObjectId>, at: u64) -> Self {
        Entry {
            text: text.to_string(),
            severity,
            object,
            at,
            read: false,
            children: Vec::new(),
        }
    }

    /// The most severe of the entry and everything below it: an action is shown with the
    /// worst of its messages.
    pub fn worst(&self) -> Severity {
        self.children
            .iter()
            .map(Entry::worst)
            .fold(self.severity, Ord::min)
    }

    /// Whether the entry or anything below it is unread (shown bold).
    pub fn unread(&self) -> bool {
        !self.read || self.children.iter().any(Entry::unread)
    }

    fn mark(&mut self, read: bool) {
        self.read = read;
        for c in &mut self.children {
            c.mark(read);
        }
    }

    /// Whether the filter shows the entry: it, or something below it, has a shown severity.
    pub fn shown(&self, filter: &[Severity]) -> bool {
        filter.contains(&self.severity) || self.children.iter().any(|c| c.shown(filter))
    }
}

/// The message log (ECM-022), oldest action first.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Log {
    pub actions: Vec<Entry>,
    /// How many actions are kept, the oldest dropped first; 0 keeps every one.
    pub retain: usize,
    /// How many hours an action is kept; 0 keeps them however old. Pruned only when new
    /// messages arrive (ECM-022).
    pub hours: u64,
}

impl Log {
    pub fn new(retain: usize, hours: u64) -> Self {
        Log {
            actions: Vec::new(),
            retain,
            hours,
        }
    }

    /// Starts action `text`: the messages logged after it go below it.
    pub fn action(&mut self, text: &str, at: u64) {
        self.actions
            .push(Entry::new(text, Severity::Other, None, at));
        self.prune(at);
    }

    /// A message of the latest action; one logged before any action becomes an action of its
    /// own.
    pub fn message(&mut self, severity: Severity, text: &str, object: Option<ObjectId>, at: u64) {
        let e = Entry::new(text, severity, object, at);
        match self.actions.last_mut() {
            Some(a) => a.children.push(e),
            None => self.actions.push(e),
        }
        self.prune(at);
    }

    /// Drops what the retention settings no longer keep, as of `now`.
    pub fn prune(&mut self, now: u64) {
        if self.hours > 0 {
            let limit = now.saturating_sub(self.hours.saturating_mul(3600));
            self.actions.retain(|a| a.at >= limit);
        }
        if self.retain > 0 && self.actions.len() > self.retain {
            let excess = self.actions.len() - self.retain;
            self.actions.drain(..excess);
        }
    }

    /// Mark all read or unread.
    pub fn mark_all(&mut self, read: bool) {
        for a in &mut self.actions {
            a.mark(read);
        }
    }
}

/// Seconds since the Unix epoch now.
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_oldest_action_goes_when_the_retention_is_exceeded() {
        // ECM-022 AC: retention 100; after 101 actions the oldest is gone.
        let mut log = Log::new(100, 0);
        for k in 0..101 {
            log.action(&format!("Action {k}"), 1000 + k);
        }
        assert_eq!(log.actions.len(), 100);
        assert_eq!(log.actions[0].text, "Action 1");
        assert_eq!(log.actions[99].text, "Action 100");
        // 0 keeps every one.
        let mut all = Log::new(0, 0);
        for k in 0..101 {
            all.action("A", k);
        }
        assert_eq!(all.actions.len(), 101);
    }

    #[test]
    fn age_retention_prunes_only_when_messages_arrive() {
        let mut log = Log::new(0, 1);
        log.action("Old", 0);
        // Nothing arrives, nothing is pruned.
        assert_eq!(log.actions.len(), 1);
        log.message(Severity::Info, "later", None, 3601);
        // The message joined the old action, which was then too old with it.
        assert!(log.actions.is_empty());
        log.action("New", 7200);
        log.message(Severity::Warning, "w", None, 7300);
        assert_eq!(log.actions.len(), 1);
    }

    #[test]
    fn actions_hold_their_messages_with_marks_and_filters() {
        let mut log = Log::new(0, 0);
        log.message(Severity::Info, "before any action", None, 1);
        log.action("Update extension points", 2);
        log.message(Severity::Warning, "Gripper: one is inserted", None, 2);
        log.message(Severity::Error, "Speed: Division by zero", None, 2);
        assert_eq!(log.actions.len(), 2);
        let a = &log.actions[1];
        assert_eq!(a.children.len(), 2);
        assert_eq!(a.worst(), Severity::Error);
        assert!(a.shown(&[Severity::Warning]));
        assert!(!a.shown(&[Severity::Info]));
        assert!(log.actions.iter().all(Entry::unread));
        log.mark_all(true);
        assert!(!log.actions.iter().any(Entry::unread));
        log.mark_all(false);
        assert!(log.actions[1].children[0].unread());
    }
}
