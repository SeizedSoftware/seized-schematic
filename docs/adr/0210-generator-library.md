# ADR-0210: The project generator's library

**Status:** accepted (2026-12-02) · **Spec:** BLD-002…005 (T12.1); BLD-006…022 extend the content · **Amended by:** ADR-0297 (libraries written in the window) · **Builds on:**
ADR-0117 (rights), ADR-0088 (placeholder objects and value sets)

## Context

The rule-based project generator (Phase 12, [`plan/phase-12.md`](../plan/phase-12.md)) works from libraries of
typicals that authors (Designers) build and publish and that users (Users) generate from. Authors keep editing while
users generate from what was published; a published version must not change under them.

## Decision

* **A library is plain data in `seized_core::bld`**: its name and description, its settings (measuring unit, the
  structure identifiers offered, ladder logic, languages: German, English and Dutch by default), one *editing* content,
  and numbered *versions*, each a snapshot of the settings and content with a published flag. The content holds the
  typicals, groups and configurators with their technical names and per-language display names; later tasks fill in
  their parts.
* **Versions are immutable.** Publishing snapshots the editing content as the next number (numbers are not reused);
  unpublishing withdraws it from Users and keeps it; only unpublished versions can be deleted. Deleting a library needs
  its exact name typed.
* **Roles are rights.** `generator.design` (Designer) and `generator.use` (User) are named rights of the rights
  catalogue (ADR-0117); Designer is an editing right, so a guest never holds it. Designers see the editing version and
  every numbered one; Users only published ones; a library with nothing published is invisible to Users.
* **A store file of its own** (`seized_store::bld_store`, SQLite like the dictionary and the other master-data
  stores): one row per library (settings and editing content as JSON) and one row per version, written once; saving
  only adds versions, deletes the removed ones and updates published flags, so a version's content is never rewritten.
  Renames cascade to the version rows.

* **Libraries travel as files (T12.8).** A library file is the library as JSON with a format marker and version:
  without versions, with all of them, or with one (also as its editing state); importing creates the library with its
  versions as they were. Macro sync re-reads each macro of the editing version from the macro folder and takes over its
  placeholders, keeping the rules; published versions stay as published. A library whose stored parts no longer read
  gets a diagnostic report naming each part and what is wrong with it.

## Alternatives considered

* **Libraries inside projects.** A library outlives and serves many projects, like the macro library it draws on.
* **The configurator's model store (Phase 11).** Its component model and formula language are a different tool;
  sharing the store would tie two unrelated schemas together.

## Consequences

* A published version is exactly what Users generate from, whatever authors do next.
* Sharing libraries with an organization (BLD-001) goes through data management (T12.10); the store is the local copy.
