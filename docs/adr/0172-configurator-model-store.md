# ADR-0172: Configurator model store

**Status:** accepted (2026-11-24) · **Spec:** ECM-001, ECM-002, ECM-003, ECC-025, ECA-058 (T11.1) · **Builds on:**
ADR-0001 (project database), ADR-0064 (parts database file), ADR-0093 (scripts)

## Context

The configurator (Phase 11) keeps a *model*: libraries of components, parameters, commands and forms, and
configurator projects that instantiate them. A model is chosen at start, and the user can switch between previously
used model files (ECM-002, ECA-058). A model can also be started empty, holding only the system libraries.

A library imports system libraries for the disciplines it needs (ECM-001). Libraries and projects are structured
by units, which nest like folders (ECM-003).

Unlike a project, the configurator works with editors: a change is made, then saved or discarded (ECC-027). Scripts
run against a sandbox they may throw away (ECS-004). Projects write every change through at once (ADR-0001), and so
does the parts database (ADR-0064).

## Decision

* **A model file is a database in the project format.** It uses ADR-0001's generic object store, with its schema
  version and migrations, and the extension `.sscm`. Its root object, of class `config_model`, marks the file as a
  model, as the parts database's root does (ADR-0064). A database whose root is anything else is refused. Assemblies,
  units and, in later tasks, classes and instances are objects under that root. No new tables or migrations are
  needed.
* **Assemblies are the model's libraries and projects.** An assembly is a `config_assembly` object with its kind,
  its name and the libraries it imports.
  * Names follow one rule, checked by one function: they start with a letter and continue with letters, digits or
    `_`.
  * Names are unique among an assembly's siblings. Units are `config_unit` objects, with names unique within their
    parent.
  * An object's *absolute name* is its path of names from its assembly down (`Feeder.Motors.M1`).
  * Every project, and every unit inside a project, has its own `config_mechatronic` root (ECM-003).
* **System libraries are part of the program, not rows.** They are base engineering objects, schematic, 3D layout,
  PLC, data source, media source, text and job server. Each is a read-only assembly defined in code, with the object
  types it offers for derivation.
  * An import names a system library or a library of the model.
  * The imported-libraries view draws one edge per import.
  * The model therefore never holds a stale copy of a system library, and an empty model is just the root.
* **Edits are buffered in a unit of work and written on Save.** The model is a `Session` like a project. Undo,
  rules and the read-only flag work as they do everywhere.
  * Its sink does not write: it collects each committed unit's applied changes in order. That includes undo and
    redo, whose applied changes are the inverses.
  * Save writes the collected list to the database in one transaction. Replaying it on the saved state gives the
    current state.
  * Discard throws the list away and reloads the document from the file.
  * A model opened read-only (ECA-058) refuses Save. Its changes reach a file only through export, in a later task.
* **The model connection option** (ECA-058) is a user setting:
  * empty: the model file chosen before;
  * `empty`: a model in memory holding only the system libraries;
  * `any`: ask for a file at start, with a read-only checkbox;
  * otherwise a file path, environment and path variables expanded, read-only unless `;mode=read-write` follows.
  * ECA-058 lists the initial-plus-selection and validation options too. They are parsed and need nothing further,
    since a file in an older format is migrated on writable open.
* **The history and the perspective are user settings.** The model files used before form one list, newest first,
  and choosing one switches the model at once (ECM-002). The perspective the workbench was closed in is reopened at
  the next start (ECC-025).
* **Authorization and server sessions are not decided here.** Configurator users, roles and their rules come with
  the administration tasks (T11.58 onward). A model held by a model server comes with the job server (T11.54). Its
  connection option is refused until then. (Models on the server since ADR-0289.)

## Alternatives considered

* **A schema of its own** (tables for assemblies, units, classes). Every model object would need its own reader,
  writer and migration path. It would also lose what the generic store already gives: undo, rules, the object
  inspector and the export formats.
* **Write-through like projects.** It is simpler, but it contradicts ECC-027's save and discard. It would also leave a
  script's sandbox (ECS-004) with nothing to throw away.
* **System libraries copied into each model.** Every model would carry, and in time disagree on, the program's own
  types. Defining them in code keeps them in step with the program that implements them.
