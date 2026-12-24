//! Changes, transactions, undo/redo and the editing session (T1.4, ADR-0003).
//!
//! Every model mutation is a list of primitive [`Change`]s submitted as one transaction.
//! Each change is invertible, so undo is exact; the same change list is handed to the
//! persistence layer ([`ChangeSink`]) so the database mirrors the document.

use std::fmt;

use crate::object::{Document, Object, ObjectId, PropError, Writer};
use crate::props::PropertyRegistry;
use crate::value::Value;

/// A primitive, invertible modification of a [`Document`].
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    Insert(Object),
    Remove(ObjectId),
    SetProp {
        id: ObjectId,
        key: String,
        slot: u16,
        value: Option<Value>,
    },
    SetParent {
        id: ObjectId,
        parent: Option<ObjectId>,
    },
}

/// The changes removing object `root` with everything beneath it, children before their
/// parents: removing an object never removes its children by itself.
pub fn remove_subtree(doc: &Document, root: ObjectId) -> Vec<Change> {
    doc.subtree(root)
        .into_iter()
        .rev()
        .map(Change::Remove)
        .collect()
}

impl Change {
    pub fn set(id: ObjectId, key: &str, value: Value) -> Self {
        Change::SetProp {
            id,
            key: key.into(),
            slot: 0,
            value: Some(value),
        }
    }

    /// The object this change touches.
    pub fn target(&self) -> ObjectId {
        match self {
            Change::Insert(o) => o.id,
            Change::Remove(id) | Change::SetProp { id, .. } | Change::SetParent { id, .. } => *id,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum CommitError {
    ReadOnlyProject,
    MissingObject(ObjectId),
    DuplicateObject(ObjectId),
    Property(PropError),
    /// The persistence layer refused the transaction; the document was rolled back.
    Storage(String),
    /// Domain rule violated (e.g. duplicate page name).
    Rule(String),
    /// Other users hold the data (PRJ-054, ADR-0095); the document was rolled back.
    Conflict(Conflict),
}

impl fmt::Display for CommitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CommitError::ReadOnlyProject => write!(f, "the project is open read-only"),
            CommitError::MissingObject(id) => write!(f, "object {id} does not exist"),
            CommitError::DuplicateObject(id) => write!(f, "object {id} already exists"),
            CommitError::Property(e) => e.fmt(f),
            CommitError::Storage(e) => write!(f, "could not save: {e}"),
            CommitError::Rule(e) => f.write_str(e),
            CommitError::Conflict(c) => c.fmt(f),
        }
    }
}

impl std::error::Error for CommitError {}

impl From<PropError> for CommitError {
    fn from(e: PropError) -> Self {
        CommitError::Property(e)
    }
}

/// Someone holding data another session wants to change (PRJ-054, PRJ-056): their user
/// data as they entered it (PRJ-057) and their computer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Holder {
    pub sign_in: String,
    pub name: String,
    pub phone: String,
    pub email: String,
    pub computer: String,
}

impl Holder {
    /// The name to show: the user's name, else the sign-in name.
    pub fn display(&self) -> &str {
        if self.name.trim().is_empty() {
            &self.sign_in
        } else {
            &self.name
        }
    }
}

/// Data other users hold or changed unseen (ADR-0095): who, and which objects.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Conflict {
    pub holders: Vec<Holder>,
    pub objects: Vec<ObjectId>,
}

impl fmt::Display for Conflict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<String> = self
            .holders
            .iter()
            .map(|h| format!("{} ({})", h.display(), h.computer))
            .collect();
        write!(
            f,
            "editing is not possible: the data is being edited by {}",
            if names.is_empty() {
                "another user".to_string()
            } else {
                names.join(", ")
            }
        )
    }
}

/// Why a sink refused a unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SinkError {
    Storage(String),
    Conflict(Conflict),
}

impl From<String> for SinkError {
    fn from(e: String) -> Self {
        SinkError::Storage(e)
    }
}

/// What a unit is: an edit, or undo and redo replaying a stored step (ADR-0095: those
/// are refused when another user changed the objects afterwards).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitKind {
    Edit,
    Replay,
}

/// One unit handed to a sink: the document after it, the changes applied and their
/// inverse (which holds removed objects as they were).
pub struct Unit<'a> {
    pub doc: &'a Document,
    pub applied: &'a [Change],
    pub inverse: &'a [Change],
    pub kind: UnitKind,
}

/// Receives every committed change list, e.g. to write it to the project database. `Any`
/// lets the session's owner reach its sink again ([`Session::sink_mut`]).
pub trait ChangeSink: std::any::Any {
    fn persist(&mut self, unit: &Unit<'_>) -> Result<(), SinkError>;
}

/// Rules one kind of document keeps on every edit (ADR-0064: a parts database writes a part's
/// part-level values to all its variants and refuses duplicate identities). Undo and redo
/// replay what an edit stored and run no rules.
pub trait Rules {
    /// The changes edit `applied` implies, applied in the same unit.
    fn derive(&self, doc: &Document, applied: &[Change]) -> Vec<Change>;
    /// Why the edited document cannot be kept; the edit is rolled back then.
    fn check(&self, doc: &Document, applied: &[Change]) -> Result<(), String>;
}

/// Several rules followed together: their derived changes concatenated, the first refusal
/// wins.
pub struct RuleSet(pub Vec<Box<dyn Rules>>);

impl Rules for RuleSet {
    fn derive(&self, doc: &Document, applied: &[Change]) -> Vec<Change> {
        self.0.iter().flat_map(|r| r.derive(doc, applied)).collect()
    }

    fn check(&self, doc: &Document, applied: &[Change]) -> Result<(), String> {
        self.0.iter().try_for_each(|r| r.check(doc, applied))
    }
}

/// Applies one change, returning its inverse. A `checked` property value must fit its
/// definition; an unchecked one (undo and redo replaying what was stored) is put as it is,
/// so a value stored in a form the readers tolerate (a plain text in a multilingual text
/// property) comes back on undo.
fn apply(
    doc: &mut Document,
    reg: &PropertyRegistry,
    writer: Writer,
    change: Change,
    checked: bool,
) -> Result<Change, CommitError> {
    match change {
        Change::Insert(obj) => {
            if doc.contains(obj.id) {
                return Err(CommitError::DuplicateObject(obj.id));
            }
            let id = obj.id;
            doc.insert(obj);
            Ok(Change::Remove(id))
        }
        Change::Remove(id) => {
            let obj = doc.remove(id).ok_or(CommitError::MissingObject(id))?;
            Ok(Change::Insert(obj))
        }
        Change::SetProp {
            id,
            key,
            slot,
            value,
        } => {
            let obj = doc.get_mut(id).ok_or(CommitError::MissingObject(id))?;
            let old = if checked {
                obj.set(reg, writer, &key, slot, value)?
            } else {
                match value {
                    Some(v) => obj.props.insert_raw(&key, slot, v),
                    None => obj.props.remove(&key, slot),
                }
            };
            Ok(Change::SetProp {
                id,
                key,
                slot,
                value: old,
            })
        }
        Change::SetParent { id, parent } => {
            let obj = doc.get_mut(id).ok_or(CommitError::MissingObject(id))?;
            let old = std::mem::replace(&mut obj.parent, parent);
            Ok(Change::SetParent { id, parent: old })
        }
    }
}

/// Applies `changes` to `doc` as stored, without the property registry, rules or undo
/// (unset values remove the property): rollbacks putting back exactly what was there,
/// whatever type it was stored with, and tests building documents from changes.
pub fn apply_raw(doc: &mut Document, changes: Vec<Change>) {
    for c in changes {
        match c {
            Change::Insert(o) => {
                doc.insert(o);
            }
            Change::Remove(id) => {
                doc.remove(id);
            }
            Change::SetProp {
                id,
                key,
                slot,
                value,
            } => {
                if let Some(o) = doc.get_mut(id) {
                    match value {
                        Some(v) => {
                            o.props.insert_raw(&key, slot, v);
                        }
                        None => {
                            o.props.remove(&key, slot);
                        }
                    }
                }
            }
            Change::SetParent { id, parent } => {
                if let Some(o) = doc.get_mut(id) {
                    o.parent = parent;
                }
            }
        }
    }
}

/// A user edit plus the system bookkeeping it causes (see [`Session::commit_edit`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Edit {
    /// Changes the user asked for; validated as user writes (read-only properties refused).
    pub user: Vec<Change>,
    /// Consequences maintained by Seized Schematic, e.g. modification date and last editor.
    pub system: Vec<Change>,
}

/// Applies all changes or none. Returns the inverse list (in undo order).
fn apply_all(
    doc: &mut Document,
    reg: &PropertyRegistry,
    writer: Writer,
    changes: Vec<Change>,
    checked: bool,
) -> Result<Vec<Change>, CommitError> {
    let mut inverse = Vec::with_capacity(changes.len());
    for c in changes {
        match apply(doc, reg, writer, c, checked) {
            Ok(inv) => inverse.push(inv),
            Err(e) => {
                inverse.reverse();
                apply_raw(doc, inverse);
                return Err(e);
            }
        }
    }
    inverse.reverse();
    Ok(inverse)
}

/// Something an undo or redo step holds.
#[derive(Debug, Clone, Copy)]
pub enum Retained<'a> {
    Object(&'a Object),
    Value(&'a Value),
}

/// One undoable step.
#[derive(Debug, Clone, PartialEq)]
pub struct Transaction {
    pub label: String,
    /// Changes that redo this step.
    pub redo: Vec<Change>,
    /// Changes that undo this step (already in application order).
    pub undo: Vec<Change>,
    merge_key: Option<String>,
    /// Its place in the history, given when it is pushed and kept through undo and redo
    /// (MCP-011: a checkpoint names the step it follows).
    seq: u64,
}

impl Transaction {
    /// Its place in the history: later steps have larger numbers.
    pub fn seq(&self) -> u64 {
        self.seq
    }
}

/// The objects `changes` touch, each once, in order.
fn touched_by(changes: &[Change]) -> Vec<ObjectId> {
    let mut seen = std::collections::HashSet::new();
    changes
        .iter()
        .map(Change::target)
        .filter(|id| seen.insert(*id))
        .collect()
}

/// The objects `steps` touched, each once, in order.
pub fn touched<'a>(steps: impl Iterator<Item = &'a Transaction>) -> Vec<ObjectId> {
    let mut out: Vec<ObjectId> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for c in steps.flat_map(|t| &t.redo) {
        let id = match c {
            Change::Insert(o) => o.id,
            Change::Remove(id) => *id,
            Change::SetProp { id, .. } | Change::SetParent { id, .. } => *id,
        };
        if seen.insert(id) {
            out.push(id);
        }
    }
    out
}

/// The changes that take `steps` back, the newest first (MCP-011: reverting to a
/// checkpoint, rejecting a step).
pub fn inverse<'a>(steps: impl DoubleEndedIterator<Item = &'a Transaction>) -> Vec<Change> {
    steps.rev().flat_map(|t| t.undo.iter().cloned()).collect()
}

/// The changes that take a document from the states `st.now` back to `st.then`: removals
/// children first, insertions parents first.
pub fn restoring(st: &States) -> Vec<Change> {
    let (mut gone, mut back, mut set) = (Vec::new(), Vec::new(), Vec::new());
    for ((id, then), now) in st.ids.iter().zip(&st.then).zip(&st.now) {
        match (then, now) {
            (Some(t), None) => back.push(t),
            (None, Some(n)) => gone.push(n),
            (Some(t), Some(n)) if t.class != n.class => {
                gone.push(n);
                back.push(t);
            }
            (Some(t), Some(n)) => {
                if t.parent != n.parent {
                    set.push(Change::SetParent {
                        id: *id,
                        parent: t.parent,
                    });
                }
                let missing = n
                    .props
                    .iter()
                    .filter(|(k, s, _)| t.props.get(k, *s).is_none());
                let changed = t
                    .props
                    .iter()
                    .filter(|(k, s, v)| n.props.get(k, *s) != Some(*v))
                    .map(|(k, s, v)| (k, s, Some(v.clone())));
                for (key, slot, value) in missing.map(|(k, s, _)| (k, s, None)).chain(changed) {
                    set.push(Change::SetProp {
                        id: *id,
                        key: key.to_string(),
                        slot,
                        value,
                    });
                }
            }
            (None, None) => {}
        }
    }
    let removals = parents_first(gone).into_iter().rev();
    let insertions = parents_first(back).into_iter();
    removals
        .map(|o| Change::Remove(o.id))
        .chain(insertions.map(|o| Change::Insert(o.clone())))
        .chain(set)
        .collect()
}

/// `objects` with every one after its parent, where that is among them.
fn parents_first(objects: Vec<&Object>) -> Vec<&Object> {
    let by_id: std::collections::HashMap<ObjectId, &Object> =
        objects.iter().map(|o| (o.id, *o)).collect();
    let depth = |o: &Object| {
        let mut n = 0;
        let mut at = o.parent;
        // No deeper than there are objects, should their parents form a ring.
        while let Some(p) = at.and_then(|p| by_id.get(&p)).filter(|_| n < by_id.len()) {
            n += 1;
            at = p.parent;
        }
        n
    };
    let mut v: Vec<(usize, &Object)> = objects.iter().map(|o| (depth(o), *o)).collect();
    v.sort_by_key(|(d, _)| *d);
    v.into_iter().map(|(_, o)| o).collect()
}

/// How many applied units a session's [`Feed`] keeps.
pub const FEED_LIMIT: usize = 10_000;

/// The units applied to a session, numbered from 1, each with the objects it touched
/// (MCP-009): edits, undo, redo, roll-backs and other users' changes alike. Subscribers and
/// the change feed read what changed since a position; the oldest units go past
/// [`FEED_LIMIT`].
#[derive(Debug, Clone, Default)]
pub struct Feed {
    last: u64,
    entries: std::collections::VecDeque<(u64, Vec<ObjectId>)>,
}

impl Feed {
    /// The number of the last unit applied: 0 before any.
    pub fn position(&self) -> u64 {
        self.last
    }

    fn record(&mut self, ids: Vec<ObjectId>) {
        self.last += 1;
        self.entries.push_back((self.last, ids));
        if self.entries.len() > FEED_LIMIT {
            self.entries.pop_front();
        }
    }

    /// The objects the units after position `from` touched, each once, in order; none when
    /// some of those units are no longer kept.
    pub fn changed_since(&self, from: u64) -> Option<Vec<ObjectId>> {
        if from >= self.last {
            return Some(Vec::new());
        }
        let first = self.entries.front().map_or(self.last + 1, |e| e.0);
        if from + 1 < first {
            return None;
        }
        let mut seen = std::collections::HashSet::new();
        Some(
            self.entries
                .iter()
                .filter(|(n, _)| *n > from)
                .flat_map(|(_, ids)| ids.iter().copied())
                .filter(|id| seen.insert(*id))
                .collect(),
        )
    }
}

/// Objects at two points of the history (MCP-011).
#[derive(Debug, Clone)]
pub struct States {
    pub ids: Vec<ObjectId>,
    /// At the earlier point; none where the object did not exist.
    pub then: Vec<Option<Object>>,
    /// Now; none where the object is gone.
    pub now: Vec<Option<Object>>,
}

/// Undo and redo stacks.
#[derive(Debug, Clone, Default)]
pub struct History {
    undo: Vec<Transaction>,
    redo: Vec<Transaction>,
    /// Maximum number of undo steps kept.
    pub limit: usize,
    /// How many steps were ever pushed (merged gestures not counted): a mark for
    /// [`History::squash_since`].
    pushed: u64,
    /// The newest step the limit dropped (0: none).
    dropped: u64,
}

impl History {
    pub fn new(limit: usize) -> Self {
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
            limit,
            pushed: 0,
            dropped: 0,
        }
    }

    /// The mark of the steps so far, for [`History::squash_since`].
    pub fn mark(&self) -> u64 {
        self.pushed
    }

    /// How many steps the undo history holds that were pushed since `mark`. Counted by their
    /// numbers: joining steps numbers the joined one anew, so the difference of two marks
    /// says more steps than there are, and a join within a join would take in older work.
    fn steps_since(&self, mark: u64) -> usize {
        self.undo.iter().rev().take_while(|t| t.seq > mark).count()
    }

    /// Joins the steps pushed since `mark` into one named `label`: one undo takes them all
    /// back (ADR-0099: a generation run of many insertions). Steps the limit dropped meanwhile
    /// stay dropped.
    pub fn squash_since(&mut self, mark: u64, label: &str) {
        let n = self.steps_since(mark);
        if n == 0 {
            return;
        }
        let steps = self.undo.split_off(self.undo.len() - n);
        let mut t = Transaction {
            label: label.into(),
            redo: Vec::new(),
            undo: Vec::new(),
            merge_key: None,
            seq: 0,
        };
        for step in steps {
            t.redo.extend(step.redo);
            let mut undo = step.undo;
            undo.extend(std::mem::take(&mut t.undo));
            t.undo = undo;
        }
        self.pushed += 1;
        t.seq = self.pushed;
        self.undo.push(t);
    }

    /// The objects the most recent step touched (MCP-002: an agent's changes are
    /// highlighted), each once, in order.
    /// The step the history now ends with: 0 when it is empty (MCP-011: a checkpoint).
    pub fn top_seq(&self) -> u64 {
        self.undo.last().map_or(0, |t| t.seq)
    }

    /// The steps after step `seq` while it is still the base of the undo history (MCP-011):
    /// none when it was undone or the limit dropped steps after it.
    pub fn steps_after(&self, seq: u64) -> Option<&[Transaction]> {
        let start = if seq == 0 {
            (self.dropped == 0).then_some(0)?
        } else {
            self.undo.iter().position(|t| t.seq == seq)? + 1
        };
        Some(&self.undo[start..])
    }

    /// The step numbered `seq`, if it can be undone.
    pub fn step(&self, seq: u64) -> Option<&Transaction> {
        self.undo.iter().find(|t| t.seq == seq)
    }

    pub fn last_changed(&self) -> Vec<ObjectId> {
        touched(self.undo.last().into_iter())
    }

    /// The objects the steps pushed since `mark` touched, each once, in order (MCP-005: the
    /// diff of a dry run before it is rolled back).
    pub fn changed_since(&self, mark: u64) -> Vec<ObjectId> {
        let n = self.steps_since(mark);
        touched(self.undo[self.undo.len() - n..].iter())
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Labels, most recent first (for the undo list dialog, GED-057).
    pub fn undo_labels(&self) -> impl Iterator<Item = &str> {
        self.undo.iter().rev().map(|t| t.label.as_str())
    }

    /// The steps that can be undone, the most recent first.
    pub fn undo_steps(&self) -> impl DoubleEndedIterator<Item = &Transaction> {
        self.undo.iter().rev()
    }

    pub fn redo_labels(&self) -> impl Iterator<Item = &str> {
        self.redo.iter().rev().map(|t| t.label.as_str())
    }

    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }

    /// The objects an undo or redo step could bring back, and the values it could set
    /// (HPRJ-009: what a cleanup must keep).
    pub fn retained(&self) -> impl Iterator<Item = Retained<'_>> {
        self.undo
            .iter()
            .chain(&self.redo)
            .flat_map(|t| t.undo.iter().chain(&t.redo))
            .filter_map(|c| match c {
                Change::Insert(o) => Some(Retained::Object(o)),
                Change::SetProp { value: Some(v), .. } => Some(Retained::Value(v)),
                _ => None,
            })
    }

    fn push(&mut self, t: Transaction) {
        self.redo.clear();
        if let (Some(key), Some(top)) = (&t.merge_key, self.undo.last_mut())
            && top.merge_key.as_ref() == Some(key)
        {
            // Continuous gesture: keep the oldest undo, extend redo.
            top.redo.extend(t.redo);
            let mut undo = t.undo;
            undo.extend(std::mem::take(&mut top.undo));
            top.undo = undo;
            return;
        }
        let mut t = t;
        self.pushed += 1;
        t.seq = self.pushed;
        self.undo.push(t);
        if self.limit > 0 && self.undo.len() > self.limit {
            let excess = self.undo.len() - self.limit;
            if let Some(last) = self.undo.drain(..excess).next_back() {
                self.dropped = last.seq;
            }
        }
    }
}

/// Whether changes `applied` (with their `inverse`) touch a user-defined property: insert
/// one, remove one (its inverse inserts it), or change one.
/// The registry the changes of a unit inserting user-defined properties are checked
/// against: the base with the document's properties and the inserted ones. `None` when the
/// unit inserts none, the session's registry serving.
fn inserted_user_properties(
    doc: &Document,
    base: &PropertyRegistry,
    applied: &[Change],
) -> Option<PropertyRegistry> {
    use crate::user_properties::CLASS;
    let inserted: Vec<&Object> = applied
        .iter()
        .filter_map(|c| match c {
            Change::Insert(o) if o.class == CLASS => Some(o),
            _ => None,
        })
        .collect();
    if inserted.is_empty() {
        return None;
    }
    let mut props = Document::new();
    for o in doc.of_class(CLASS).chain(inserted) {
        props.insert(o.clone());
    }
    Some(crate::user_properties::registry(base, &props))
}

fn touches_user_properties(doc: &Document, applied: &[Change], inverse: &[Change]) -> bool {
    use crate::user_properties::CLASS;
    applied.iter().chain(inverse).any(|c| match c {
        Change::Insert(o) => o.class == CLASS,
        other => doc.get(other.target()).is_some_and(|o| o.class == CLASS),
    })
}

/// Refuses `changes` touching an object on a page, in a layout space or below a segment
/// outside `scope` (ADR-0098: an object of none of them, or a new one, is outside no
/// section).
fn out_of_scope(
    doc: &Document,
    scope: &std::collections::BTreeSet<ObjectId>,
    changes: &[Change],
) -> Result<(), String> {
    let outside = |c: &Change| {
        let at = match c {
            Change::Insert(o) => o.parent,
            other => Some(other.target()),
        };
        at.and_then(|id| crate::working_section::member_of(doc, id))
            .is_some_and(|m| !scope.contains(&m))
    };
    if changes.iter().any(outside) {
        return Err("The change is outside your working section".into());
    }
    Ok(())
}

/// An open project being edited: document, registry, history and optional persistence.
pub struct Session {
    pub doc: Document,
    /// What objects may hold: `base` with the project's user-defined properties (ADR-0032),
    /// rebuilt whenever a change touches one of them.
    pub registry: PropertyRegistry,
    base: PropertyRegistry,
    pub history: History,
    pub read_only: bool,
    /// Who makes the changes (ADR-0090: deletion markers record it); set by the app.
    pub author: String,
    /// How changes in a revision project are tracked (ADR-0259); the app sets it from its
    /// settings.
    pub tracking: Option<crate::revision::Tracking>,
    /// The tracked changes the user has still to describe (PDAT-052); the app asks and
    /// empties it.
    pub unexplained: crate::revision::Unexplained,
    /// How edits update connections (ADR-0037); the app sets it from its settings.
    pub connections: crate::connection::Options,
    sink: Option<Box<dyn ChangeSink>>,
    rules: Option<Box<dyn Rules>>,
    /// The conflict the last refused unit ran into (ADR-0095), for the app to show however
    /// the error reached it.
    pub last_conflict: Option<Conflict>,
    /// The pages a working section lets the user edit (ADR-0098); none: every page.
    pub scope: Option<std::collections::BTreeSet<ObjectId>>,
    /// What every unit applied touched (MCP-009).
    pub feed: Feed,
}

impl Session {
    pub fn new(doc: Document, base: PropertyRegistry) -> Self {
        Self {
            registry: crate::user_properties::registry(&base, &doc),
            base,
            doc,
            history: History::new(1000),
            read_only: false,
            author: String::new(),
            tracking: None,
            unexplained: Default::default(),
            connections: Default::default(),
            sink: None,
            rules: None,
            last_conflict: None,
            scope: None,
            feed: Feed::default(),
        }
    }

    /// Changes the definitions below the project's own through `f`, such as selection lists
    /// kept in settings.
    pub fn adapt_registry(&mut self, f: impl FnOnce(&mut PropertyRegistry)) {
        f(&mut self.base);
        self.registry = crate::user_properties::registry(&self.base, &self.doc);
    }

    pub fn with_sink(mut self, sink: Box<dyn ChangeSink>) -> Self {
        self.sink = Some(sink);
        self
    }

    /// The sink, when it is a `T` (ADR-0095: the project database a multi-user session
    /// locks and refreshes through).
    pub fn sink_mut<T: ChangeSink>(&mut self) -> Option<&mut T> {
        let sink: &mut dyn std::any::Any = self.sink.as_deref_mut()?;
        sink.downcast_mut::<T>()
    }

    /// Takes over objects other users changed (ADR-0095 refresh): each as the database now
    /// holds it, or gone. Not persisted, not undoable, and no rules run: the other session
    /// checked them when it wrote them.
    pub fn apply_external(&mut self, objects: Vec<(ObjectId, Option<Object>)>) {
        use crate::user_properties::CLASS;
        if !objects.is_empty() {
            self.feed
                .record(objects.iter().map(|(id, _)| *id).collect());
        }
        let mut user_props = false;
        for (id, obj) in objects {
            let old = match obj {
                Some(o) => {
                    user_props |= o.class == CLASS;
                    self.doc.insert(o)
                }
                None => self.doc.remove(id),
            };
            user_props |= old.is_some_and(|o| o.class == CLASS);
        }
        if user_props {
            self.registry = crate::user_properties::registry(&self.base, &self.doc);
        }
    }

    pub fn with_rules(mut self, rules: Box<dyn Rules>) -> Self {
        self.rules = Some(rules);
        self
    }

    /// Replaces the rules edits follow (the project's online checks change with its
    /// settings and check scheme, RPT-004).
    pub fn set_rules(&mut self, rules: Option<Box<dyn Rules>>) {
        self.rules = rules;
    }

    /// Commits user changes as one undoable step.
    pub fn commit(&mut self, label: &str, changes: Vec<Change>) -> Result<(), CommitError> {
        self.commit_as(label, Writer::User, None, changes)
    }

    /// Commits changes that merge with the previous step if it has the same `merge_key`.
    pub fn commit_merged(
        &mut self,
        label: &str,
        merge_key: &str,
        changes: Vec<Change>,
    ) -> Result<(), CommitError> {
        self.commit_as(label, Writer::User, Some(merge_key.into()), changes)
    }

    /// Commits system-originated changes (may write read-only properties).
    pub fn commit_system(&mut self, label: &str, changes: Vec<Change>) -> Result<(), CommitError> {
        self.commit_as(label, Writer::System, None, changes)
    }

    /// Commits system changes that leave no trace in a revision project (PDAT-049: deleting
    /// markers for good). Nothing is derived from them.
    pub fn commit_untracked(
        &mut self,
        label: &str,
        changes: Vec<Change>,
    ) -> Result<(), CommitError> {
        if self.read_only {
            return Err(CommitError::ReadOnlyProject);
        }
        if changes.is_empty() {
            return Ok(());
        }
        let undo = self.apply_persisted(Writer::System, changes.clone(), UnitKind::Edit)?;
        self.history.push(Transaction {
            label: label.into(),
            redo: changes,
            undo,
            merge_key: None,
            seq: 0,
        });
        Ok(())
    }

    /// Commits changes that cannot be undone (PDAT-012: identifier updates rewrite names
    /// project-wide). The undo history is cleared: its steps were recorded against the state
    /// before this update and could no longer be reverted correctly.
    pub fn commit_permanent(&mut self, changes: Vec<Change>) -> Result<(), CommitError> {
        if self.read_only {
            return Err(CommitError::ReadOnlyProject);
        }
        if changes.is_empty() {
            return Ok(());
        }
        self.apply_persisted(Writer::System, changes, UnitKind::Edit)?;
        self.history.clear();
        Ok(())
    }

    /// Applies system changes worked out from the document a step left, as part of that
    /// step: one undo takes both back (NUM-028: the messages of a paste). Without a step to
    /// join they form one of their own.
    pub fn amend_last(&mut self, label: &str, changes: Vec<Change>) -> Result<(), CommitError> {
        if self.read_only {
            return Err(CommitError::ReadOnlyProject);
        }
        if changes.is_empty() {
            return Ok(());
        }
        let mut redo = changes.clone();
        let (undo, derived) = self.apply_parts_then(
            vec![(Writer::System, changes)],
            |_| Vec::new(),
            true,
            UnitKind::Edit,
        )?;
        redo.extend(derived);
        let t = Transaction {
            label: label.into(),
            redo,
            undo,
            merge_key: None,
            seq: 0,
        };
        match self.history.undo.last_mut() {
            Some(top) => {
                top.redo.extend(t.redo);
                let mut undo = t.undo;
                undo.extend(std::mem::take(&mut top.undo));
                top.undo = undo;
            }
            None => self.history.push(t),
        }
        Ok(())
    }

    fn commit_as(
        &mut self,
        label: &str,
        writer: Writer,
        merge_key: Option<String>,
        changes: Vec<Change>,
    ) -> Result<(), CommitError> {
        if self.read_only {
            return Err(CommitError::ReadOnlyProject);
        }
        if changes.is_empty() {
            return Ok(());
        }
        let mut redo = changes.clone();
        let (undo, derived) = self.apply_parts_then(
            vec![(writer, changes)],
            |_| Vec::new(),
            true,
            UnitKind::Edit,
        )?;
        redo.extend(derived);
        self.history.push(Transaction {
            label: label.into(),
            redo,
            undo,
            merge_key,
            seq: 0,
        });
        Ok(())
    }

    /// Applies, then persists; rolls the document back if persisting fails.
    fn apply_persisted(
        &mut self,
        writer: Writer,
        changes: Vec<Change>,
        kind: UnitKind,
    ) -> Result<Vec<Change>, CommitError> {
        self.apply_parts_then(vec![(writer, changes)], |_| Vec::new(), false, kind)
            .map(|(undo, _)| undo)
    }

    /// Applies several change lists, each with its own writer, as one unit (all or
    /// nothing), then the system changes `then` derives from the edited document, then, for
    /// an edit (`edit`), the connection update of the pages the edit touched (ADR-0037), all
    /// in the same unit, and persists them together as a unit of `kind`. Undo and redo
    /// replay stored changes and are no edits. Returns the combined inverse (undo order) and
    /// the derived changes.
    fn apply_parts_then(
        &mut self,
        parts: Vec<(Writer, Vec<Change>)>,
        then: impl FnOnce(&Document) -> Vec<Change>,
        edit: bool,
        kind: UnitKind,
    ) -> Result<(Vec<Change>, Vec<Change>), CommitError> {
        let mut applied: Vec<Change> = parts.iter().flat_map(|(_, c)| c.iter().cloned()).collect();
        // ADR-0034: nothing changes a change-protected object or deletes a device-protected
        // function, whoever asks. Undo and redo go back to a state that was allowed: the step
        // that made something may have protected it as well (PRE-038).
        if !matches!(kind, UnitKind::Replay) {
            crate::protection::guard(&self.doc, &applied).map_err(CommitError::Rule)?;
        }
        // ADR-0098: an edit stays inside the user's working section.
        if edit && let Some(scope) = &self.scope {
            out_of_scope(&self.doc, scope, &applied).map_err(CommitError::Rule)?;
        }
        // MAC-004: a protected group moves, goes and is ungrouped only as a whole.
        crate::groups::guard_protected(&self.doc, &applied).map_err(CommitError::Rule)?;
        // ADR-0090: a completed, write-protected project changes only to lift that.
        crate::revision::guard(&self.doc, &applied).map_err(CommitError::Rule)?;
        // ADR-0168: a harness document's revision is read-only.
        crate::harness_revisions::guard(&self.doc, &applied).map_err(CommitError::Rule)?;
        // ADR-0032: properties this unit creates are known to the changes after them, so a
        // property and its first values are one step (PART-020 migration, imports).
        let extended = inserted_user_properties(&self.doc, &self.base, &applied);
        let reg = extended.as_ref().unwrap_or(&self.registry);
        let mut inverse: Vec<Change> = Vec::new();
        for (writer, changes) in parts {
            // Undo and redo put back what was stored, as it was stored.
            let checked = matches!(kind, UnitKind::Edit);
            match apply_all(&mut self.doc, reg, writer, changes, checked) {
                Ok(mut inv) => {
                    inv.extend(inverse);
                    inverse = inv;
                }
                Err(e) => {
                    apply_raw(&mut self.doc, inverse);
                    return Err(e);
                }
            }
        }
        let mut derived = Vec::new();
        let mut unexplained = self.unexplained.clone();
        let mut then = Some(then);
        let options = self.connections.clone();
        for stage in 0..6 {
            let more = match stage {
                0 => (then.take().expect("first stage"))(&self.doc),
                // CAB-002: cable definition lines' points before the connections they give.
                1 if edit && options.auto => crate::cable::sync(
                    &self.doc,
                    &crate::connection::touched_pages(&self.doc, &applied, &inverse),
                    &options.cable_points,
                ),
                2 if edit => crate::connection::after_edit(&self.doc, &applied, &inverse, &options),
                3 if edit => self
                    .rules
                    .as_ref()
                    .map(|r| r.derive(&self.doc, &applied))
                    .unwrap_or_default(),
                // ADR-0065: a removed function's part references go with it.
                // ADR-0166: new elements of a harness 2D document on their type's layer.
                4 if edit => {
                    let mut v = crate::part_reference::orphaned(&self.doc, &applied);
                    v.extend(crate::harness_board_layers::assign_new(&self.doc, &applied));
                    v.extend(crate::harness_display::avoid_edited(&self.doc, &applied));
                    // ADR-0257: functional placements follow the functions they show.
                    v.extend(crate::sequence::after_edit(&self.doc, &applied));
                    // ADR-0257: the lines between GRAFCET elements follow the elements.
                    v.extend(crate::grafcet::after_edit(&self.doc, &applied, &inverse));
                    // ADR-0254: a user's function definition comes with what uses it.
                    v.extend(crate::own_definitions::after_edit(&self.doc, &applied));
                    v
                }
                // ADR-0090: in a revision project the pages an edit touched become drafts.
                5 if edit => {
                    let mut v = crate::revision::keep_revision_data(&self.doc, &applied, &inverse);
                    let mut marked = crate::revision::mark_drafts(&self.doc, &applied, &inverse);
                    let now = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs() as i64)
                        .unwrap_or(0);
                    marked.extend(crate::revision::mark_changes(
                        &self.doc,
                        &applied,
                        &inverse,
                        &self.author,
                        now,
                        self.tracking.as_ref(),
                    ));
                    if let Some(t) = &self.tracking {
                        unexplained.note(t, &marked);
                    }
                    v.extend(marked);
                    // PRJ-075: who changed a comment, what and when.
                    v.extend(crate::comment::record_history(
                        &self.doc,
                        &applied,
                        &inverse,
                        &self.author,
                        now,
                    ));
                    v
                }
                _ => Vec::new(),
            };
            if more.is_empty() {
                continue;
            }
            match apply_all(&mut self.doc, reg, Writer::System, more.clone(), true) {
                Ok(mut inv) => {
                    inv.extend(inverse);
                    inverse = inv;
                }
                Err(e) => {
                    apply_raw(&mut self.doc, inverse);
                    return Err(e);
                }
            }
            applied.extend(more.iter().cloned());
            derived.extend(more);
        }
        if edit
            && let Some(r) = &self.rules
            && let Err(e) = r.check(&self.doc, &applied)
        {
            apply_raw(&mut self.doc, inverse);
            return Err(CommitError::Rule(e));
        }
        if let Some(sink) = self.sink.as_mut()
            && let Err(e) = sink.persist(&Unit {
                doc: &self.doc,
                applied: &applied,
                inverse: &inverse,
                kind,
            })
        {
            apply_raw(&mut self.doc, inverse);
            return Err(match e {
                SinkError::Storage(e) => CommitError::Storage(e),
                SinkError::Conflict(c) => {
                    self.last_conflict = Some(c.clone());
                    CommitError::Conflict(c)
                }
            });
        }
        if touches_user_properties(&self.doc, &applied, &inverse) {
            self.registry = crate::user_properties::registry(&self.base, &self.doc);
        }
        self.feed.record(touched_by(&applied));
        self.unexplained = unexplained;
        Ok((inverse, derived))
    }

    /// Commits a user edit together with the system bookkeeping it causes (modification
    /// stamps, computed values) as one undoable step. User changes are validated as user
    /// writes; `edit.system` may touch read-only properties.
    pub fn commit_edit(&mut self, label: &str, edit: Edit) -> Result<(), CommitError> {
        self.commit_edit_then(label, edit, |_| Vec::new())
    }

    /// [`Self::commit_edit`], then the consequences `then` derives from the edited document
    /// (ADR-0020: device tag adoption), all one undoable step.
    pub fn commit_edit_then(
        &mut self,
        label: &str,
        edit: Edit,
        then: impl FnOnce(&Document) -> Vec<Change>,
    ) -> Result<(), CommitError> {
        if self.read_only {
            return Err(CommitError::ReadOnlyProject);
        }
        if edit.user.is_empty() && edit.system.is_empty() {
            return Ok(());
        }
        let mut redo: Vec<Change> = edit.user.iter().chain(&edit.system).cloned().collect();
        let (undo, derived) = self.apply_parts_then(
            vec![(Writer::User, edit.user), (Writer::System, edit.system)],
            then,
            true,
            UnitKind::Edit,
        )?;
        redo.extend(derived);
        self.history.push(Transaction {
            label: label.into(),
            redo,
            undo,
            merge_key: None,
            seq: 0,
        });
        Ok(())
    }

    /// Takes back every step committed since history mark `mark`, leaving nothing to redo
    /// (MCP-002: a failed or cancelled agent call changes nothing). Whether there was one.
    pub fn roll_back_since(&mut self, mark: u64) -> Result<bool, CommitError> {
        if self.history.steps_since(mark) == 0 {
            return Ok(false);
        }
        self.history.squash_since(mark, "roll back");
        self.undo()?;
        self.history.redo.pop();
        Ok(true)
    }

    /// Undoes the most recent step. Returns its label.
    pub fn undo(&mut self) -> Result<Option<String>, CommitError> {
        if self.read_only {
            return Err(CommitError::ReadOnlyProject);
        }
        let Some(t) = self.history.undo.pop() else {
            return Ok(None);
        };
        match self.apply_persisted(Writer::System, t.undo.clone(), UnitKind::Replay) {
            Ok(_) => {
                let label = t.label.clone();
                self.history.redo.push(t);
                Ok(Some(label))
            }
            Err(e) => {
                self.history.undo.push(t);
                Err(e)
            }
        }
    }

    /// Redoes the most recently undone step. Returns its label.
    pub fn redo(&mut self) -> Result<Option<String>, CommitError> {
        if self.read_only {
            return Err(CommitError::ReadOnlyProject);
        }
        let Some(t) = self.history.redo.pop() else {
            return Ok(None);
        };
        match self.apply_persisted(Writer::System, t.redo.clone(), UnitKind::Replay) {
            Ok(_) => {
                let label = t.label.clone();
                self.history.undo.push(t);
                Ok(Some(label))
            }
            Err(e) => {
                self.history.redo.push(t);
                Err(e)
            }
        }
    }

    /// The objects the steps after step `seq` touched, as they were at that step and as
    /// they are now (MCP-011: a checkpoint's diff); none when the step is no longer the base of
    /// the undo history.
    pub fn states_since(&self, seq: u64) -> Option<States> {
        let steps = self.history.steps_after(seq)?;
        let ids = touched(steps.iter());
        let now: Vec<Option<Object>> = ids.iter().map(|id| self.doc.get(*id).cloned()).collect();
        let mut then = Document::new();
        for o in now.iter().flatten() {
            then.insert(o.clone());
        }
        apply_raw(&mut then, inverse(steps.iter()));
        let then = ids.iter().map(|id| then.get(*id).cloned()).collect();
        Some(States { ids, then, now })
    }

    /// Undoes `n` steps at once (undo list dialog).
    pub fn undo_many(&mut self, n: usize) -> Result<usize, CommitError> {
        let mut done = 0;
        while done < n && self.undo()?.is_some() {
            done += 1;
        }
        Ok(done)
    }

    pub fn redo_many(&mut self, n: usize) -> Result<usize, CommitError> {
        let mut done = 0;
        while done < n && self.redo()?.is_some() {
            done += 1;
        }
        Ok(done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::props::class;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn session() -> Session {
        Session::new(Document::new(), PropertyRegistry::builtin())
    }

    #[test]
    fn undo_puts_back_a_value_stored_in_a_tolerated_form() {
        // A text's contents stored as plain text (as symbol pages and harness tables make
        // them), then set as multilingual text: undo puts the plain text back, redo the new.
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let (id, insert) = crate::text::new_text(
            ObjectId::new(),
            seized_geom::Point::new(0.0, 0.0),
            [(crate::text::CONTENT_KEY, Value::Text("old".into()))],
        );
        s.commit_system("insert", vec![insert]).unwrap();
        let new = Value::MlText(crate::value::MlText::single(
            crate::value::Lang::new("en"),
            "new",
        ));
        s.commit(
            "edit",
            vec![Change::set(id, crate::text::CONTENT_KEY, new.clone())],
        )
        .unwrap();
        s.undo().unwrap();
        assert_eq!(
            s.doc.get(id).unwrap().get(crate::text::CONTENT_KEY),
            Some(&Value::Text("old".into()))
        );
        s.redo().unwrap();
        assert_eq!(
            s.doc.get(id).unwrap().get(crate::text::CONTENT_KEY),
            Some(&new)
        );
        // An edit is still checked.
        assert!(
            s.commit(
                "bad",
                vec![Change::set(id, crate::text::CONTENT_KEY, Value::Int(1))]
            )
            .is_err()
        );
    }

    #[test]
    fn steps_since_a_mark_roll_back_without_a_redo_and_report_what_they_touched() {
        let mut s = session();
        let a = page("1");
        let (aid, bid) = (a.id, page("2").id);
        s.commit("first", vec![Change::Insert(a)]).unwrap();
        let mark = s.history.mark();
        let mut b = page("2");
        b.id = bid;
        s.commit("second", vec![Change::Insert(b)]).unwrap();
        s.commit(
            "rename",
            vec![Change::set(aid, "page_name", Value::Text("one".into()))],
        )
        .unwrap();
        assert_eq!(s.history.last_changed(), [aid]);
        assert_eq!(
            s.history.changed_since(mark),
            [bid, aid],
            "both steps, the first's alone"
        );
        assert!(s.history.changed_since(s.history.mark()).is_empty());
        assert_eq!(s.roll_back_since(mark), Ok(true));
        assert!(s.doc.get(bid).is_none());
        assert_eq!(name(&s, aid), "1");
        assert!(!s.history.can_redo(), "nothing to redo");
        assert_eq!(s.history.undo_labels().collect::<Vec<_>>(), ["first"]);
        assert_eq!(s.roll_back_since(s.history.mark()), Ok(false));
    }

    #[test]
    fn the_feed_numbers_every_applied_unit_with_what_it_touched() {
        let mut s = session();
        assert_eq!(s.feed.position(), 0);
        let (a, b) = (page("1"), page("2"));
        let (aid, bid) = (a.id, b.id);
        s.commit("a", vec![Change::Insert(a)]).unwrap();
        let after_a = s.feed.position();
        s.commit("b", vec![Change::Insert(b)]).unwrap();
        assert_eq!(s.feed.changed_since(after_a), Some(vec![bid]));
        assert_eq!(s.feed.changed_since(0), Some(vec![aid, bid]));
        // Undo is a unit too; other users' changes as well.
        let before_undo = s.feed.position();
        s.undo().unwrap();
        assert_eq!(s.feed.changed_since(before_undo), Some(vec![bid]));
        s.apply_external(vec![(aid, None)]);
        assert_eq!(s.feed.changed_since(before_undo), Some(vec![bid, aid]));
        assert_eq!(s.feed.changed_since(s.feed.position()), Some(vec![]));
        // Past the limit, the oldest positions can no longer be answered.
        let mut f = Feed::default();
        for _ in 0..=FEED_LIMIT {
            f.record(vec![aid]);
        }
        assert!(f.changed_since(0).is_none());
        assert_eq!(f.changed_since(1), Some(vec![aid]));
    }

    #[test]
    fn a_checkpoint_names_a_step_its_states_and_its_inverse() {
        let mut s = session();
        let a = page("1");
        let aid = a.id;
        s.commit("first", vec![Change::Insert(a)]).unwrap();
        let cp = s.history.top_seq();
        assert!(cp > 0);
        let b = page("2");
        let bid = b.id;
        s.commit("second", vec![Change::Insert(b)]).unwrap();
        s.commit(
            "rename",
            vec![Change::set(aid, "page_name", Value::Text("one".into()))],
        )
        .unwrap();
        let steps = s.history.steps_after(cp).unwrap();
        assert_eq!(steps.len(), 2);
        assert!(steps[0].seq() < steps[1].seq());
        let st = s.states_since(cp).unwrap();
        assert_eq!(st.ids, [bid, aid]);
        assert!(st.then[0].is_none() && st.now[0].is_some(), "b was created");
        assert_eq!(st.then[1].as_ref().unwrap().text("page_name"), "1");
        assert_eq!(st.now[1].as_ref().unwrap().text("page_name"), "one");
        // The inverse, committed, is the checkpoint again, as a step of its own.
        let back = inverse(s.history.steps_after(cp).unwrap().iter());
        s.commit("revert", back).unwrap();
        assert!(s.doc.get(bid).is_none());
        assert_eq!(name(&s, aid), "1");
        assert_eq!(s.history.undo_labels().next(), Some("revert"));
        // Undone below the checkpoint, it no longer has steps after it.
        s.undo_many(4).unwrap();
        assert!(
            s.history.steps_after(cp).is_none(),
            "the checkpoint's step was undone"
        );
        s.redo().unwrap();
        assert_eq!(
            s.history.steps_after(cp).unwrap().len(),
            0,
            "redone, it is the base again"
        );
        // From an empty history, until the limit drops a step.
        let mut h = History::new(1);
        assert_eq!(h.steps_after(0).unwrap().len(), 0);
        h.push(Transaction {
            label: "x".into(),
            redo: vec![],
            undo: vec![],
            merge_key: None,
            seq: 0,
        });
        h.push(Transaction {
            label: "y".into(),
            redo: vec![],
            undo: vec![],
            merge_key: None,
            seq: 0,
        });
        assert!(h.steps_after(0).is_none(), "x was dropped");
    }

    fn page(name: &str) -> Object {
        let mut o = Object::new(class::PAGE);
        o.props.insert_raw("page_name", 0, Value::Text(name.into()));
        o
    }

    fn name(s: &Session, id: ObjectId) -> String {
        s.doc.get(id).unwrap().text("page_name").to_string()
    }

    /// Refuses every edit.
    struct Refuse;

    impl Rules for Refuse {
        fn derive(&self, _: &Document, _: &[Change]) -> Vec<Change> {
            Vec::new()
        }

        fn check(&self, _: &Document, _: &[Change]) -> Result<(), String> {
            Err("refused".into())
        }
    }

    #[test]
    fn a_refused_edit_puts_back_a_value_stored_with_another_type() {
        // A page name stored as a number (as an import or an older file may have it): the
        // registry would not accept it back, the rollback must.
        let mut p = page("1");
        p.props.insert_raw("page_name", 0, Value::Int(7));
        let id = p.id;
        let mut doc = Document::new();
        doc.insert(p);
        let mut s = Session::new(doc, PropertyRegistry::builtin()).with_rules(Box::new(Refuse));
        let r = s.commit(
            "Rename",
            vec![Change::set(id, "page_name", Value::Text("2".into()))],
        );
        assert!(matches!(r, Err(CommitError::Rule(_))));
        assert_eq!(
            s.doc.get(id).unwrap().get("page_name"),
            Some(&Value::Int(7))
        );
    }

    #[test]
    fn three_commits_undo_two_redo_one() {
        let mut s = session();
        let p = page("1");
        let id = p.id;
        s.commit("Create page", vec![Change::Insert(p)]).unwrap();
        s.commit(
            "Rename",
            vec![Change::set(id, "page_name", Value::Text("2".into()))],
        )
        .unwrap();
        s.commit(
            "Rename",
            vec![Change::set(id, "page_name", Value::Text("3".into()))],
        )
        .unwrap();
        assert_eq!(s.undo_many(2).unwrap(), 2);
        assert_eq!(name(&s, id), "1");
        assert_eq!(s.redo().unwrap().as_deref(), Some("Rename"));
        assert_eq!(name(&s, id), "2");
        assert_eq!(
            s.history.undo_labels().collect::<Vec<_>>(),
            ["Rename", "Create page"]
        );
        assert_eq!(s.undo_many(5).unwrap(), 2);
        assert!(s.doc.get(id).is_none());
    }

    #[test]
    fn failed_change_rolls_back_whole_transaction() {
        let mut s = session();
        let p = page("1");
        let id = p.id;
        s.commit("Create", vec![Change::Insert(p)]).unwrap();
        let err = s
            .commit(
                "Bad",
                vec![
                    Change::set(id, "page_name", Value::Text("9".into())),
                    Change::set(id, "page_name_full", Value::Text("x".into())),
                ],
            )
            .unwrap_err();
        assert!(matches!(
            err,
            CommitError::Property(PropError::ReadOnly { .. })
        ));
        assert_eq!(name(&s, id), "1");
        assert_eq!(s.history.undo_labels().count(), 1);
    }

    #[test]
    fn squashed_steps_undo_and_redo_as_one() {
        // ADR-0099: the steps of a generation run are one undo step.
        let mut s = session();
        let p = page("1");
        let id = p.id;
        s.commit("Create", vec![Change::Insert(p)]).unwrap();
        let mark = s.history.mark();
        for n in ["a", "b", "c"] {
            s.commit(
                "Rename",
                vec![Change::set(id, "page_name", Value::Text(n.into()))],
            )
            .unwrap();
        }
        s.history.squash_since(mark, "Generate");
        assert_eq!(
            s.history.undo_labels().collect::<Vec<_>>(),
            ["Generate", "Create"]
        );
        s.undo().unwrap();
        assert_eq!(name(&s, id), "1");
        s.redo().unwrap();
        assert_eq!(name(&s, id), "c");
        // Nothing since the mark: nothing joined.
        let mark = s.history.mark();
        s.history.squash_since(mark, "None");
        assert_eq!(s.history.undo_labels().count(), 2);
    }

    #[test]
    fn a_join_within_a_join_leaves_older_steps_alone() {
        let mut s = session();
        let p = page("1");
        let id = p.id;
        s.commit("Create", vec![Change::Insert(p)]).unwrap();
        let rename = |s: &mut Session, n: &str| {
            let to = Change::set(id, "page_name", Value::Text(n.into()));
            s.commit("Rename", vec![to]).unwrap();
        };
        let outer = s.history.mark();
        rename(&mut s, "a");
        let inner = s.history.mark();
        rename(&mut s, "b");
        rename(&mut s, "c");
        s.history.squash_since(inner, "Inner");
        s.history.squash_since(outer, "Outer");
        let labels: Vec<_> = s.history.undo_labels().collect();
        assert_eq!(labels, ["Outer", "Create"]);
        // What failed and was taken back inside leaves nothing for the outer one to take.
        let outer = s.history.mark();
        let inner = s.history.mark();
        rename(&mut s, "d");
        assert!(s.roll_back_since(inner).unwrap());
        assert!(!s.roll_back_since(outer).unwrap());
        assert_eq!(name(&s, id), "c");
    }

    #[test]
    fn new_commit_clears_redo_and_merge_works() {
        let mut s = session();
        let p = page("1");
        let id = p.id;
        s.commit("Create", vec![Change::Insert(p)]).unwrap();
        for n in ["a", "b", "c"] {
            s.commit_merged(
                "Type",
                "typing",
                vec![Change::set(id, "page_name", Value::Text(n.into()))],
            )
            .unwrap();
        }
        assert_eq!(s.history.undo_labels().count(), 2);
        s.undo().unwrap();
        assert_eq!(name(&s, id), "1");
        assert!(s.history.can_redo());
        s.commit(
            "Other",
            vec![Change::set(id, "page_name", Value::Text("z".into()))],
        )
        .unwrap();
        assert!(!s.history.can_redo());
    }

    #[test]
    fn read_only_session_refuses() {
        let mut s = session();
        s.read_only = true;
        assert_eq!(
            s.commit("x", vec![Change::Insert(page("1"))]),
            Err(CommitError::ReadOnlyProject)
        );
    }

    struct Recorder(Rc<RefCell<Vec<usize>>>, bool);
    impl ChangeSink for Recorder {
        fn persist(&mut self, u: &Unit<'_>) -> Result<(), SinkError> {
            if self.1 {
                return Err(SinkError::Storage("disk full".into()));
            }
            self.0.borrow_mut().push(u.applied.len());
            Ok(())
        }
    }

    #[test]
    fn sink_sees_commits_and_failures_roll_back() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let mut s = session().with_sink(Box::new(Recorder(log.clone(), false)));
        let p = page("1");
        let id = p.id;
        s.commit("Create", vec![Change::Insert(p)]).unwrap();
        s.undo().unwrap();
        assert_eq!(*log.borrow(), vec![1, 1]);

        let mut s = session().with_sink(Box::new(Recorder(log, true)));
        let err = s
            .commit("Create", vec![Change::Insert(page("2"))])
            .unwrap_err();
        assert_eq!(err, CommitError::Storage("disk full".into()));
        assert!(s.doc.is_empty());
        assert!(!s.history.can_undo());
        let _ = id;
    }
}
