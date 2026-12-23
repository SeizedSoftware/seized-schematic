//! Synchronisation of imported data with the project (ADR-0111, ADR-0113): the status a
//! row of a synchronisation dialog has and the actions it allows. Wire harness data
//! (CAB-073) and pre-planning imports (PRE-037) use them alike.

/// What a row of the synchronisation is (CAB-073, PRE-037).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    New,
    Identical,
    Changed,
    /// Not assignable: a connection whose source or target is missing, an ambiguous
    /// segment.
    Invalid,
    /// In the project, not in the file.
    Deleted,
}

/// What applying does with a row (CAB-073, PRE-037).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    None,
    Import,
    Change,
    Delete,
}

impl Status {
    /// The actions the status allows, the default first.
    pub fn actions(self, marked_delete: bool) -> Vec<Action> {
        match self {
            Status::New => vec![Action::Import, Action::None],
            Status::Identical | Status::Invalid => vec![Action::None],
            Status::Changed if marked_delete => vec![Action::Change, Action::None, Action::Delete],
            Status::Changed => vec![Action::Change, Action::None],
            Status::Deleted => vec![Action::None, Action::Delete],
        }
    }
}
