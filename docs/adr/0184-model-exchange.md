# ADR-0184: Model exchange, the shared common model and site merging

**Status:** accepted (2026-11-30) · **Spec:** ECM-030, ECM-031, ECC-022, ECA-069, ECU-066, ECU-069 (T11.17) ·
**Amends:** the Phase 11 plan's sketch of this ADR (a ZIP holding one JSON document per assembly)

## Context

Several people, and several sites, develop one configurator model. Each holds a complete model file (ADR-0172).
They need to:

* move assemblies between model files (export and import, in three modes);
* develop against a shared common model: publish, fetch and apply, discard;
* merge the work of two sites;
* export a whole information model into an empty installation.

The model file itself is a SQLite database. It is not something two people can merge.

## Decision

* **The model exchange file (`.sscmx`) is one UTF-8 JSON document.** It holds:
  * the format name and version;
  * the exported assemblies by name;
  * every object below those assemblies, one per line, sorted by assembly and then by id.

  Each object carries its id, class, parent and properties (`key` or `key[slot]`), with values in the store's JSON form.
  The model root is not exported: assemblies are re-parented to the importing model's root.

  Line-wise diffs and merges in a version control system are the point of the sorted, one-per-line layout. A ZIP, as
  the plan sketched, would defeat them and would need a new dependency; one text file does neither.
* **Objects keep their ids across exchange.** The id is how an import, and a three-way merge, recognise an object that
  was renamed, moved or changed. Absolute names are only shown.
* **Export includes the dependencies.** The libraries a chosen assembly imports, directly or not, go with it (ECM-030:
  checked and auto-included). System libraries are built in and never exported.
* **Import modes** (ECM-030), over the chosen assemblies:
  * **Add.** Incoming objects missing locally are inserted. Nothing local is removed. A property that differs on both
    sides is a value conflict.
  * **Overwrite.** Each incoming assembly replaces the local one of the same name. Its objects take the incoming
    properties and parent; local objects below it that are not incoming are removed.
  * **Merge.** A three-way merge against a common base (an exchange file), per object and per property:
    * one side changed: that side wins;
    * both changed alike: nothing to decide;
    * both changed differently: a value conflict;
    * the other side added an object: it is added; a local addition stays;
    * the other side deleted an object: it is deleted, unless it was changed locally (a conflict);
    * a local deletion stays.
* **Relational conflicts** are found after the merge is planned:
  * a class to be deleted while project components of it remain;
  * two different objects of one kind with one name under one parent.

  They cannot be resolved by choosing a value. The user fixes the model, exports again and re-runs the import.
* **Resolving value conflicts.** Each conflict is resolved by taking the source file's value, keeping the internal
  model's value, or entering a merged value. The choice can be made global for all value conflicts. The changes
  apply only when no conflict is left open. The import is one undoable action.
* **The shared common model** (ECM-031) is an exchange file at a path everyone can reach (a user setting), with a
  history file beside it (`<file>.history.jsonl`, one publication per line: time, user, comment, assemblies).
  * **The base** is the common model's state at the last fetch. It is kept beside the working model file as
    `<model>.base.sscmx`.
  * **Publish** writes the working model's assemblies to the common file and appends the comment to the history. It is
    refused while the common file changed since the last fetch ("fetch first"), so nobody's publication is overwritten
    unmerged.
  * **Fetch and apply** merges the common file into the working model with the base as the common ancestor. Changes
    without conflicts apply at once; conflicts wait for resolution. Afterwards the fetched state becomes the base.
  * **Discard local changes** returns the published assemblies to the base.
* **Sites merge through the same three-way import** (ECC-022). Each site exports its model, and the other imports it
  in Merge mode against the exchange file both started from.
* **Information model export** (ECA-069) is an export of every assembly. Importing it into an empty model in Add mode
  re-creates the model. Equality is the exchange text: two models are equal when their exports are.
* **Commands** (ADR-0176):
  * `config.export_model`: a file name and the assemblies, by name; or the selected root.
  * `config.import_model`: forceful, Overwrite mode; a file, optionally into a given project.

## Consequences

* An object's id is part of the model's identity. Two sites that create an object of the same name independently have
  two objects; a merge reports the clash as a relational conflict instead of joining them silently.
* The base file must travel with the working model. Without it, fetch has no common ancestor and falls back to Add
  mode, reporting every difference as a conflict.
* There is no locking: publish refuses a stale working copy, the way a version control system refuses a non-fast-forward
  push.

## Alternatives considered

* **Merging by absolute name.** A rename would then look like a deletion plus an addition on the other side.
* **One exchange file per assembly in a folder.** It would work just as well for diffs, but the spec's exchange file is
  one file chosen in a wizard.

## Amended 2026-12-24: units left out, one publication at a time (T14.26)

* **An export may leave out units.** The file names them, and an import neither deletes nor changes what the receiver
  has there: missing on purpose is not deleted.
* **Components a class brought** go with the class when an import deletes it. They are no relational conflict, since
  nobody chose them.
* **Publishing holds a lock**, `<common model>.lock` with the user's name, from reading the common model to replacing it.
  Two people publishing at once could otherwise both pass the "fetch first" check. A lock left by a program that ended is
  ignored after two minutes. The new file is written beside the old one and renamed over it, so a reader never sees
  half a file.
* **A model not saved yet** has a base too, in the temporary folder under the model's id.
* **Conflicts are listed** with the attributes first and the relations between objects last, and each leads to its
  object.
