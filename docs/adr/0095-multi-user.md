# ADR-0095: Multi-user editing

**Status:** accepted (2026-11-18) · **Spec:** PRJ-054…056, PAGE-015 *(rest)*, PRJ-038 *(rest)*, UI-045 *(rest)*,
PLC-054 *(rest)* (T6.33) · **Builds on:** ADR-0002 (SQLite project store), ADR-0090 (revisions) · **Needed by:**
T6.37 (working sections and subprojects)

## Context

Several users must edit one project at the same time when it is opened in default mode (PRJ-054). The rules:

* an edited object is locked against changes by others, and reading it stays allowed;
* editing anything on a page locks the page and everything on it (PRJ-055);
* a second user who touches locked data gets a conflict dialog naming the holders;
* the holder's changes appear for the others after a refresh;
* undo is refused when someone else changed the object afterwards;
* some operations are project-wide and exclusive: project properties, structure identifier management,
  compressing, backup and restore, and master data synchronisation.

What exists:

* Each open project is an in-memory `Document` loaded from SQLite (WAL mode). Every committed unit goes to the
  database through the session's `ChangeSink` in one transaction. A sink failure rolls the document back.
* Default mode takes a shared OS lock on the project's lock file, and exclusive mode takes an exclusive one, so
  default-mode sessions can already coexist.
* Each session writes a presence entry (PRJ-038) next to a `.lock` file it holds exclusively. An entry whose lock
  nobody holds belongs to a session that ended, and the operating system releases the lock on a crash.
* `Document` has a revision counter that the app's caches follow.

## Decision

* **Leases are the presence entries.** A session in default mode *joins* the project database with the id of its
  presence entry (`<computer>-<pid>`). It records its user data in a `leases` table, so a conflict can name the
  holder with phone, e-mail and computer.
  * A lease is alive while the presence lock is held. This replaces the heartbeat the plan named: the operating
    system ends a dead session's lock at once, where a heartbeat would need a timeout and a database write every
    few seconds.
  * The locks of dead leases are swept whenever conflicts are checked.
  * The first session to join a project nobody else has open clears the journal and the locks.
* **Schema 2** adds three tables:
  * `leases`: id, sign-in, name, phone, e-mail, computer;
  * `locks`: object id and lease;
  * `journal`: sequence, lease, object id, with one row per object a committed unit touched.
* **The sink decides conflicts** in the same immediate transaction as the write. For each unit, the lock set is
  every object the unit changes plus the page each of them is on (found through the parent chain, before and
  after the change). The unit is refused with a conflict when either holds:
  * another live lease holds a lock on any object of the lock set;
  * another lease journaled one of the changed objects after this session's last refresh (it would overwrite a
    change it has not seen).

  Undo and redo also refuse when another lease journaled a changed object at any time after this session's own
  last write of it (PRJ-054).

  A unit that is accepted writes its changes, journals them and takes the locks of its lock set. The locks stay
  held until the app releases them: when the user leaves the page, closes the property dialog or the navigator
  edit ends. That is "released right after editing" at the granularity of an editing gesture.
* **`ChangeSink` gets a typed error.** `persist` receives the unit (document, applied changes, inverse, edit or
  replay) and returns `SinkError::Storage` or `SinkError::Conflict`. The session maps them to
  `CommitError::Storage` and to a new `CommitError::Conflict` carrying the holders. The app shows the conflict
  dialog for the latter.
* **Refresh applies others' changes outside the history.** `ProjectDb::refresh` reads the journal rows of other
  leases after the last refresh, reloads those objects (or notes them gone) and returns the changes.
  `Session::apply_external` applies them without the sink and without an undo step, and the revision counter
  tells the app's caches. The app refreshes every two seconds and on demand.
* **Project-wide exclusive operations** take a lock on a fixed pseudo object id (`PROJECT_LOCK`); structure
  identifier management takes `IDENTIFIER_LOCK`. The usual conflict rule applies to them.
* **The session reaches its database through the sink.** `ChangeSink: Any`, and `Session::sink_mut::<T>()`
  downcasts, so the app calls `join`, `lock`, `release` and `refresh` on the `ProjectDb` that persists the
  session, with no second connection.

## Consequences

* Sessions in exclusive or read-only mode never join: they behave as before.
* Conflicts are detected when the unit is written, so a user may edit in the dialog first and is told on OK. The
  app locks before it opens a property dialog, so the common case is told up front.
* The journal grows while users share a project, and is cleared when the first user opens it again.
* SQLite on network shares carries its own locking caveats. Shared projects are supported on a local disk or on
  a share with working byte-range locks.
