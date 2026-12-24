//! Multi-user editing (ADR-0095; spec PRJ-054, PRJ-055): leases, object locks and the
//! journal other sessions refresh from.
//!
//! A session in default mode joins the database with the id of its presence entry. The
//! lease is alive while the entry's `.lock` file is held, which the operating system ends
//! with the process. Every unit the session writes is checked against the locks of other
//! live leases and against what they journaled since the last refresh. Accepted units
//! journal the objects they touch and lock them and their pages until the app releases
//! them.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};
use seized_core::command::{Change, Conflict, Holder, SinkError, Unit, UnitKind};
use seized_core::object::{Document, Object, ObjectId, PropertyBag};
use seized_core::props::class;
use seized_core::value::Value;

use crate::file_lock::FileLock;
use crate::{ProjectDb, Result, StoreError, id_from, idb, write_change};

/// The pseudo object locked by project-wide exclusive operations (PRJ-054): project
/// properties, compressing, backup and restore, master data synchronisation.
pub const PROJECT_LOCK: ObjectId = ObjectId(seized_core::uuid::Uuid::from_bytes([
    0x5e, 0x12, 0xed, 0x00, 0, 0, 0x40, 0, 0x80, 0, 0, 0, 0, 0, 0, 1,
]));

/// The pseudo object locked by structure identifier management (PRJ-054).
pub const IDENTIFIER_LOCK: ObjectId = ObjectId(seized_core::uuid::Uuid::from_bytes([
    0x5e, 0x12, 0xed, 0x00, 0, 0, 0x40, 0, 0x80, 0, 0, 0, 0, 0, 0, 2,
]));

/// Whether the session with presence entry `id` in `users_dir` is alive: it holds the
/// entry's `.lock` file (PRJ-038). Holding it in this process counts too: the lock belongs
/// to the open file, not to the process.
pub fn lease_alive(users_dir: &Path, id: &str) -> bool {
    std::fs::File::open(users_dir.join(format!("{id}.lock")))
        .is_ok_and(|f| FileLock::shared(f).is_err())
}

/// A joined session: its lease, where liveness is read, and the last journal row its
/// document has seen.
#[derive(Debug, Clone)]
pub(crate) struct Shared {
    lease: String,
    users_dir: PathBuf,
    seen: i64,
}

fn store_err(e: impl std::fmt::Display) -> SinkError {
    SinkError::Storage(e.to_string())
}

/// `ids` and the pages they are on (PRJ-055: editing an object on a page locks the page).
pub fn with_pages(doc: &Document, ids: &[ObjectId]) -> Vec<ObjectId> {
    let mut set: BTreeSet<ObjectId> = ids.iter().copied().collect();
    for id in ids {
        set.extend(page_of(doc, *id));
    }
    set.into_iter().collect()
}

/// The page `id` is on, through its parent chain in `doc` (itself for a page). A layout
/// space plays the page's part for what it holds (PRJ-054), as in harness projects the
/// document does (ADR-0155: the document is the lock unit).
fn page_of(doc: &Document, mut id: ObjectId) -> Option<ObjectId> {
    for _ in 0..64 {
        let o = doc.get(id)?;
        if [
            class::PAGE,
            seized_core::harness_project::DOCUMENT_CLASS,
            seized_core::layout_space::CLASS,
        ]
        .contains(&o.class.as_str())
        {
            return Some(id);
        }
        id = o.parent?;
    }
    None
}

impl Shared {
    /// Removes the leases of ended sessions with their locks.
    fn sweep(&self, tx: &Transaction<'_>) -> Result<()> {
        let ids: Vec<String> = tx
            .prepare("SELECT id FROM leases")?
            .query_map([], |r| r.get(0))?
            .collect::<std::result::Result<_, _>>()?;
        for id in ids {
            if id != self.lease && !lease_alive(&self.users_dir, &id) {
                tx.execute("DELETE FROM locks WHERE lease = ?1", [&id])?;
                tx.execute("DELETE FROM leases WHERE id = ?1", [&id])?;
            }
        }
        Ok(())
    }
}

fn holders(tx: &Transaction<'_>, leases: &BTreeSet<String>) -> Result<Vec<Holder>> {
    let mut out = Vec::new();
    for id in leases {
        let h = tx
            .query_row(
                "SELECT sign_in, name, phone, email, computer FROM leases WHERE id = ?1",
                [id],
                |r| {
                    Ok(Holder {
                        sign_in: r.get(0)?,
                        name: r.get(1)?,
                        phone: r.get(2)?,
                        email: r.get(3)?,
                        computer: r.get(4)?,
                    })
                },
            )
            .optional()?;
        // A lease that wrote and has gone since is still named by its id.
        out.push(h.unwrap_or_else(|| Holder {
            sign_in: id.clone(),
            ..Holder::default()
        }));
    }
    Ok(out)
}

/// The other leases holding locks on `ids`.
fn lockers(tx: &Transaction<'_>, me: &str, ids: &BTreeSet<ObjectId>) -> Result<BTreeSet<String>> {
    let mut q = tx.prepare("SELECT lease FROM locks WHERE object_id = ?1 AND lease != ?2")?;
    let mut out = BTreeSet::new();
    for id in ids {
        if let Some(l) = q
            .query_row(params![idb(*id), me], |r| r.get::<_, String>(0))
            .optional()?
        {
            out.insert(l);
        }
    }
    Ok(out)
}

impl ProjectDb {
    /// Joins the project as the session with presence entry `lease` in `users_dir`
    /// (ADR-0095); `who` names it in other users' conflicts. The first session of a project
    /// nobody else has open clears the journal and the locks.
    pub fn join(&mut self, lease: &str, who: &Holder, users_dir: &Path) -> Result<()> {
        let shared = Shared {
            lease: lease.to_string(),
            users_dir: users_dir.to_path_buf(),
            seen: 0,
        };
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        shared.sweep(&tx)?;
        let others: i64 =
            tx.query_row("SELECT COUNT(*) FROM leases WHERE id != ?1", [lease], |r| {
                r.get(0)
            })?;
        if others == 0 {
            tx.execute_batch("DELETE FROM journal; DELETE FROM locks;")?;
        }
        tx.execute(
            "INSERT OR REPLACE INTO leases(id, sign_in, name, phone, email, computer)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                lease,
                who.sign_in,
                who.name,
                who.phone,
                who.email,
                who.computer
            ],
        )?;
        let seen: i64 = tx.query_row("SELECT COALESCE(MAX(seq), 0) FROM journal", [], |r| {
            r.get(0)
        })?;
        tx.commit()?;
        self.shared = Some(Shared { seen, ..shared });
        Ok(())
    }

    /// Whether the session shares the project with others (joined).
    pub fn is_joined(&self) -> bool {
        self.shared.is_some()
    }

    /// The other live sessions of the project (PRJ-054: project management shows who works
    /// on it).
    pub fn other_users(&mut self) -> Result<Vec<Holder>> {
        let Some(shared) = self.shared.clone() else {
            return Ok(Vec::new());
        };
        let tx = self.conn.transaction()?;
        shared.sweep(&tx)?;
        let ids: BTreeSet<String> = tx
            .prepare("SELECT id FROM leases WHERE id != ?1")?
            .query_map([&shared.lease], |r| r.get(0))?
            .collect::<std::result::Result<_, _>>()?;
        let out = holders(&tx, &ids)?;
        tx.commit()?;
        Ok(out)
    }

    /// Locks `ids` for this session (PRJ-055: before a property dialog edits them, and the
    /// project-wide operations' [`PROJECT_LOCK`]). Refused with the holders when another
    /// live session holds one. Without joining there is nothing to lock.
    pub fn lock(&mut self, ids: &[ObjectId]) -> std::result::Result<(), SinkError> {
        let Some(shared) = self.shared.clone() else {
            return Ok(());
        };
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(store_err)?;
        shared.sweep(&tx).map_err(store_err)?;
        let set: BTreeSet<ObjectId> = ids.iter().copied().collect();
        let others = lockers(&tx, &shared.lease, &set).map_err(store_err)?;
        if !others.is_empty() {
            return Err(SinkError::Conflict(Conflict {
                holders: holders(&tx, &others).map_err(store_err)?,
                objects: set.into_iter().collect(),
            }));
        }
        for id in &set {
            tx.execute(
                "INSERT OR REPLACE INTO locks(object_id, lease) VALUES (?1, ?2)",
                params![idb(*id), shared.lease],
            )
            .map_err(store_err)?;
        }
        tx.commit().map_err(store_err)
    }

    /// Releases this session's locks on `ids`.
    pub fn release(&mut self, ids: &[ObjectId]) -> Result<()> {
        let Some(shared) = &self.shared else {
            return Ok(());
        };
        let tx = self.conn.transaction()?;
        for id in ids {
            tx.execute(
                "DELETE FROM locks WHERE object_id = ?1 AND lease = ?2",
                params![idb(*id), shared.lease],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Releases all locks of this session except those on `keep` (the page still being
    /// edited).
    pub fn release_all_but(&mut self, keep: &[ObjectId]) -> Result<()> {
        let held = self.held()?;
        let gone: Vec<ObjectId> = held.into_iter().filter(|id| !keep.contains(id)).collect();
        self.release(&gone)
    }

    /// The objects other live sessions have locked (HLIB-008: shown blue, read-only here).
    pub fn locked_by_others(&self) -> Result<Vec<ObjectId>> {
        let Some(shared) = &self.shared else {
            return Ok(Vec::new());
        };
        let rows: Vec<(Vec<u8>, String)> = self
            .conn
            .prepare("SELECT object_id, lease FROM locks WHERE lease != ?1")?
            .query_map([&shared.lease], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        rows.into_iter()
            .filter(|(_, lease)| lease_alive(&shared.users_dir, lease))
            .map(|(b, _)| id_from(&b))
            .collect()
    }

    /// The objects this session has locked.
    pub fn held(&self) -> Result<Vec<ObjectId>> {
        let Some(shared) = &self.shared else {
            return Ok(Vec::new());
        };
        self.conn
            .prepare("SELECT object_id FROM locks WHERE lease = ?1")?
            .query_map([&shared.lease], |r| r.get::<_, Vec<u8>>(0))?
            .map(|b| id_from(&b?))
            .collect()
    }

    /// The objects other sessions changed since the last refresh, each as stored now or
    /// gone (ADR-0095), for [`seized_core::command::Session::apply_external`].
    pub fn refresh(&mut self) -> Result<Vec<(ObjectId, Option<Object>)>> {
        let Some(shared) = self.shared.clone() else {
            return Ok(Vec::new());
        };
        // What others write meanwhile is of the next refresh, as a whole.
        let moment = self.conn.unchecked_transaction()?;
        let (ids, last) = {
            let mut q = self
                .conn
                .prepare("SELECT DISTINCT object_id FROM journal WHERE seq > ?1 AND lease != ?2")?;
            let ids: Vec<ObjectId> = q
                .query_map(params![shared.seen, shared.lease], |r| {
                    r.get::<_, Vec<u8>>(0)
                })?
                .map(|b| id_from(&b?))
                .collect::<Result<_>>()?;
            let last: i64 = self.conn.query_row(
                "SELECT COALESCE(MAX(seq), ?1) FROM journal",
                [shared.seen],
                |r| r.get(0),
            )?;
            (ids, last)
        };
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            out.push((id, self.load_object(id)?));
        }
        drop(moment);
        if let Some(s) = self.shared.as_mut() {
            s.seen = last;
        }
        Ok(out)
    }

    /// Object `id` as stored, or none.
    fn load_object(&self, id: ObjectId) -> Result<Option<Object>> {
        let Some((class, parent)) = self
            .conn
            .query_row(
                "SELECT class, parent FROM objects WHERE id = ?1",
                [idb(id)],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<Vec<u8>>>(1)?)),
            )
            .optional()?
        else {
            return Ok(None);
        };
        let mut props = PropertyBag::default();
        let mut q = self
            .conn
            .prepare("SELECT key, slot, value FROM props WHERE object_id = ?1")?;
        let rows = q.query_map([idb(id)], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        for row in rows {
            let (key, slot, json) = row?;
            let value: Value = serde_json::from_str(&json)
                .map_err(|e| StoreError::Corrupt(format!("property {key} of {id}: {e}")))?;
            let slot = u16::try_from(slot)
                .map_err(|_| StoreError::Corrupt(format!("bad slot {slot} for {key}")))?;
            props.insert_raw(&key, slot, value);
        }
        Ok(Some(Object {
            id,
            class,
            parent: parent.as_deref().map(id_from).transpose()?,
            props,
        }))
    }

    /// Writes `unit` for a joined session (ADR-0095): refused when another live session
    /// locks an object it changes or that object's page, when another session changed one
    /// of them since the last refresh, or, for undo and redo, since this session last wrote
    /// it. Accepted, the unit is journaled and its objects and pages stay locked.
    pub(crate) fn persist_shared(&mut self, unit: &Unit<'_>) -> std::result::Result<(), SinkError> {
        let shared = self.shared.clone().expect("joined");
        let inserted: BTreeSet<ObjectId> = unit
            .applied
            .iter()
            .filter_map(|c| match c {
                Change::Insert(o) => Some(o.id),
                _ => None,
            })
            .collect();
        let targets: BTreeSet<ObjectId> = unit.applied.iter().map(Change::target).collect();
        let targets_v: Vec<ObjectId> = targets.iter().copied().collect();
        let mut lock_set: BTreeSet<ObjectId> =
            with_pages(unit.doc, &targets_v).into_iter().collect();
        // Removed objects are only in the inverse, as they were.
        for c in unit.inverse {
            if let Change::Insert(o) = c
                && let Some(p) = o.parent
            {
                lock_set.extend(page_of(unit.doc, p));
            }
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(store_err)?;
        shared.sweep(&tx).map_err(store_err)?;
        let mut others = lockers(&tx, &shared.lease, &lock_set).map_err(store_err)?;
        let mut objects: BTreeSet<ObjectId> = BTreeSet::new();
        {
            let mut unseen = tx
                .prepare(
                    "SELECT lease FROM journal WHERE object_id = ?1 AND lease != ?2 AND seq > ?3",
                )
                .map_err(store_err)?;
            let mut mine = tx
                .prepare(
                    "SELECT COALESCE(MAX(seq), 0) FROM journal WHERE object_id = ?1 AND lease = ?2",
                )
                .map_err(store_err)?;
            for id in targets.difference(&inserted).chain(
                // Undo of a removal inserts the object again.
                inserted.iter().filter(|_| unit.kind == UnitKind::Replay),
            ) {
                let since = match unit.kind {
                    UnitKind::Edit => shared.seen,
                    UnitKind::Replay => mine
                        .query_row(params![idb(*id), shared.lease], |r| r.get::<_, i64>(0))
                        .map_err(store_err)?,
                };
                let writers: Vec<String> = unseen
                    .query_map(params![idb(*id), shared.lease, since], |r| r.get(0))
                    .map_err(store_err)?
                    .collect::<std::result::Result<_, _>>()
                    .map_err(store_err)?;
                if !writers.is_empty() {
                    objects.insert(*id);
                    others.extend(writers);
                }
            }
        }
        if !others.is_empty() {
            if objects.is_empty() {
                objects = lock_set;
            }
            return Err(SinkError::Conflict(Conflict {
                holders: holders(&tx, &others).map_err(store_err)?,
                objects: objects.into_iter().collect(),
            }));
        }
        for c in unit.applied {
            write_change(&tx, c).map_err(store_err)?;
        }
        for id in &targets {
            tx.execute(
                "INSERT INTO journal(lease, object_id) VALUES (?1, ?2)",
                params![shared.lease, idb(*id)],
            )
            .map_err(store_err)?;
        }
        for id in &lock_set {
            tx.execute(
                "INSERT OR REPLACE INTO locks(object_id, lease) VALUES (?1, ?2)",
                params![idb(*id), shared.lease],
            )
            .map_err(store_err)?;
        }
        tx.commit().map_err(store_err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::command::{CommitError, Session};
    use seized_core::props::PropertyRegistry;

    /// A live lease: its lock file held for as long as the value lives.
    fn lease(dir: &Path, id: &str) -> FileLock {
        std::fs::create_dir_all(dir).unwrap();
        let f = std::fs::File::create(dir.join(format!("{id}.lock"))).unwrap();
        FileLock::exclusive(f).unwrap()
    }

    fn who(name: &str) -> Holder {
        Holder {
            sign_in: name.to_lowercase(),
            name: name.into(),
            phone: "123".into(),
            email: format!("{}@example.com", name.to_lowercase()),
            computer: format!("{name}-PC"),
        }
    }

    fn joined(db: &Path, users: &Path, id: &str, name: &str) -> Session {
        let mut store = ProjectDb::open(db, false).unwrap();
        store.join(id, &who(name), users).unwrap();
        let doc = store.load().unwrap();
        Session::new(doc, PropertyRegistry::builtin()).with_sink(Box::new(store))
    }

    struct Fixture {
        _tmp: tempfile::TempDir,
        db: PathBuf,
        users: PathBuf,
        page1: ObjectId,
        page2: ObjectId,
        device: ObjectId,
    }

    /// A project with pages 1 and 2 and a device on page 1.
    fn fixture() -> Fixture {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("project.db");
        let users = tmp.path().join("users");
        let mut s = Session::new(Document::new(), PropertyRegistry::builtin())
            .with_sink(Box::new(ProjectDb::create(&db).unwrap()));
        let project = Object::new(class::PROJECT);
        let page = |name: &str| {
            let mut p = Object::new(class::PAGE);
            p.parent = Some(project.id);
            p.props.insert_raw("page_name", 0, Value::Text(name.into()));
            p
        };
        let (p1, p2) = (page("1"), page("2"));
        let mut device = Object::new("text");
        device.parent = Some(p1.id);
        let f = Fixture {
            page1: p1.id,
            page2: p2.id,
            device: device.id,
            db,
            users,
            _tmp: tmp,
        };
        s.commit(
            "setup",
            vec![
                Change::Insert(project),
                Change::Insert(p1),
                Change::Insert(p2),
                Change::Insert(device),
            ],
        )
        .unwrap();
        f
    }

    fn rename(s: &mut Session, page: ObjectId, name: &str) -> std::result::Result<(), CommitError> {
        s.commit(
            "rename",
            vec![Change::set(page, "page_name", Value::Text(name.into()))],
        )
    }

    fn touch(
        s: &mut Session,
        device: ObjectId,
        page: ObjectId,
    ) -> std::result::Result<(), CommitError> {
        s.commit(
            "move",
            vec![Change::SetParent {
                id: device,
                parent: Some(page),
            }],
        )
    }

    fn release(s: &mut Session) {
        s.sink_mut::<ProjectDb>()
            .unwrap()
            .release_all_but(&[])
            .unwrap();
    }

    fn refresh(s: &mut Session) {
        let changed = s.sink_mut::<ProjectDb>().unwrap().refresh().unwrap();
        s.apply_external(changed);
    }

    #[test]
    fn two_users_edit_different_pages_and_conflict_on_the_same_device() {
        // T6.33 acceptance (PRJ-054): different pages, no conflict; the same device gives
        // the second user the holder's data.
        let f = fixture();
        let (_a, _b) = (lease(&f.users, "a"), lease(&f.users, "b"));
        let mut a = joined(&f.db, &f.users, "a", "Anna");
        let mut b = joined(&f.db, &f.users, "b", "Bert");
        rename(&mut a, f.page1, "1a").unwrap();
        rename(&mut b, f.page2, "2b").unwrap();
        // A edits on page 1, so the device there is locked for B with page 1.
        let Err(CommitError::Conflict(c)) = touch(&mut b, f.device, f.page1) else {
            panic!("no conflict")
        };
        assert_eq!(c.holders, [who("Anna")]);
        assert_eq!(
            b.doc.get(f.device).unwrap().parent,
            Some(f.page1),
            "rolled back"
        );
        // A is done; B has not seen A's change of page 1 yet.
        release(&mut a);
        assert!(matches!(
            rename(&mut b, f.page1, "1b"),
            Err(CommitError::Conflict(_))
        ));
        refresh(&mut b);
        assert_eq!(b.doc.get(f.page1).unwrap().text("page_name"), "1a");
        rename(&mut b, f.page1, "1b").unwrap();
        // A sees B's changes after refreshing.
        refresh(&mut a);
        assert_eq!(a.doc.get(f.page2).unwrap().text("page_name"), "2b");
        assert_eq!(a.doc.get(f.page1).unwrap().text("page_name"), "1b");
    }

    #[test]
    fn undo_is_refused_when_another_user_changed_the_object_afterwards() {
        // PRJ-054: each user undoes only their own actions, and not over another's change.
        let f = fixture();
        let (_a, _b) = (lease(&f.users, "a"), lease(&f.users, "b"));
        let mut a = joined(&f.db, &f.users, "a", "Anna");
        let mut b = joined(&f.db, &f.users, "b", "Bert");
        rename(&mut a, f.page2, "x").unwrap();
        release(&mut a);
        refresh(&mut b);
        rename(&mut b, f.page2, "y").unwrap();
        release(&mut b);
        refresh(&mut a);
        assert!(matches!(a.undo(), Err(CommitError::Conflict(_))));
        assert_eq!(a.doc.get(f.page2).unwrap().text("page_name"), "y");
        // B's own step undoes.
        b.undo().unwrap();
    }

    #[test]
    fn the_locks_of_an_ended_session_are_swept() {
        let f = fixture();
        let a_lock = lease(&f.users, "a");
        let _b = lease(&f.users, "b");
        let mut a = joined(&f.db, &f.users, "a", "Anna");
        let mut b = joined(&f.db, &f.users, "b", "Bert");
        rename(&mut a, f.page1, "1a").unwrap();
        assert_eq!(
            b.sink_mut::<ProjectDb>().unwrap().other_users().unwrap(),
            [who("Anna")]
        );
        // A crashes: its lock file is released, its lease and locks go.
        drop(a_lock);
        drop(a);
        refresh(&mut b);
        touch(&mut b, f.device, f.page2).unwrap();
        assert!(
            b.sink_mut::<ProjectDb>()
                .unwrap()
                .other_users()
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn explicit_locks_and_the_project_lock_conflict() {
        // PRJ-054: project-wide operations take the project lock; one user at a time.
        let f = fixture();
        let (_a, _b) = (lease(&f.users, "a"), lease(&f.users, "b"));
        let mut a = joined(&f.db, &f.users, "a", "Anna");
        let mut b = joined(&f.db, &f.users, "b", "Bert");
        let da = a.sink_mut::<ProjectDb>().unwrap();
        da.lock(&[PROJECT_LOCK]).unwrap();
        let db = b.sink_mut::<ProjectDb>().unwrap();
        let Err(SinkError::Conflict(c)) = db.lock(&[PROJECT_LOCK]) else {
            panic!("no conflict")
        };
        assert_eq!(c.holders[0].email, "anna@example.com");
        a.sink_mut::<ProjectDb>()
            .unwrap()
            .release(&[PROJECT_LOCK])
            .unwrap();
        b.sink_mut::<ProjectDb>()
            .unwrap()
            .lock(&[PROJECT_LOCK])
            .unwrap();
        assert_eq!(
            b.sink_mut::<ProjectDb>().unwrap().held().unwrap(),
            [PROJECT_LOCK]
        );
    }

    #[test]
    fn the_first_user_starts_with_an_empty_journal() {
        let f = fixture();
        let _a = lease(&f.users, "a");
        {
            let mut a = joined(&f.db, &f.users, "a", "Anna");
            rename(&mut a, f.page1, "1a").unwrap();
        }
        let mut again = ProjectDb::open(&f.db, false).unwrap();
        again.join("a", &who("Anna"), &f.users).unwrap();
        let n: i64 = again
            .conn
            .query_row("SELECT COUNT(*) FROM journal", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0);
    }
}
