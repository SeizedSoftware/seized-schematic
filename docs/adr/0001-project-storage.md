# ADR-0001: Project storage (project file + SQLite data directory)

**Status:** accepted (2026-11-04) · **Spec:** PRJ-001, PRJ-002, PRJ-005, PRJ-047…050, SYS-006, SYS-007, SYS-009

## Context
A project must be self-contained (pages, devices, connections and copies of the master data it uses), survive crashes,
support read-only/exclusive/shared opening, and be queryable for navigators, filters and reports. The spec models a
project as a small *project file* that points to a sibling *data directory* (PRJ-001).

## Decision
* A project on disk is `<Name>.opl` (project file) plus `<Name>.opldata/` (data directory) in the same folder.
  * `<Name>.opl` is a small TOML file: format version, project UUID, data-directory name, project state
    (normal, archived, completed, revision, …; PRJ-002), creation info. It is the handle users open.
  * `<Name>.opldata/project.db` is a **SQLite** database (WAL mode) holding all engineering objects and project settings.
  * `<Name>.opldata/masterdata/` holds the project's copies of symbols, plot frames, forms, etc.;
    `<Name>.opldata/documents/` holds attached external documents.
* **Persistence is immediate.** Every committed command (ADR-0003) is written in one SQLite transaction. There is no
  "Save" command and no unsaved state; undo is an in-session history.
* **Schema:** a generic object store. One table for objects (`id`, `class`, `parent`, `ordinal`), one table for
  property values (`object_id`, `key`, `slot`, `lang`, `value`). Typed side tables are added later only where
  profiling shows a need (e.g. graphics). Schema version in `PRAGMA user_version`; forward-only migrations in code.
* **In-memory model:** on open, the project is loaded into an in-memory `Document`; commands mutate the document and
  write through to SQLite. Revisit (lazy loading per page) when projects exceed what fits comfortably in memory.
* **Editing modes** (PRJ-005): an operating-system file lock on `<Name>.opldata/lock`, held while the project is
  open. `exclusive` holds an exclusive lock, `default` a shared lock, `read-only` only checks that nobody holds it
  exclusively. The OS releases locks when a process ends, so crashes leave no stale lock. The exclusive holder
  writes `lock.info` (user, host, pid) for the "opened by …" message; it is a separate file because a locked
  file may not be readable by other processes on Windows.
* **Delete** moves both file and directory to the OS trash (`trash` crate).
* **Backup** (amended with T1.25): one `.oplbak` file per project in the format of basic projects, a copy of the
  database made with `VACUUM INTO` plus a `basic_files` table holding the data-folder files, and the backup's
  description stored as an entry in that table. The original plan was a zip of `.opl` + `.opldata` (`.oplz`).
  The package won because it already existed for basic projects, needs no archive dependency, and is read by the
  same code. `VACUUM INTO` gives a consistent snapshot. A backup also serves as the basis of a new project. Zipped
  ("packed") projects, PRJ-051, remain a separate Phase 6 feature.

## Consequences
* Simple, crash-safe, single-file-per-project database; easy to inspect with standard SQLite tools.
* An entity-attribute-value (EAV) property table supports the ~3,500 cataloged properties and user-defined properties without schema churn, at
  some query cost. Indexes on `(key, value)` keep navigator filters fast.
* Concurrent multi-user editing over network shares is unreliable with SQLite; true multi-user (PRJ-054/055) will need
  a lock/lease protocol and possibly a server mode. Deferred to Phase 6.
