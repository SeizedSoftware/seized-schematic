# ADR-0155: Harness projects

* Status: accepted
* Date: 2026-11-23
* Task: T10.5 (spec HPRJ-001, HPRJ-006, HPRJ-007, HPRJ-016, HPRJ-018, HPRJ-020, HPRJ-032, HPRJ-039); later HPRJ-002,
  HPRJ-008 … HPRJ-015, HDOC-060
* Builds on: ADR-0001 (project storage), ADR-0005 (settings layers), ADR-0064 (parts copy in the project), ADR-0087
  (the project type setting), ADR-0095 (leases, locks and journal), ADR-0153 (libraries and connections)

## Context

A harness project holds variants (mechanical configurations, each with electrical options and configurations) and,
per variant, documents: 3D workspaces and workdesks, 2D nailboards and cable drawings, reports, and attached
documents (HPRJ-001, HPRJ-006). Documents are opened, copied, renamed, revised, promoted, exported and updated one by
one (HPRJ-018), several users may work in one project, each on their own document (HPRJ-002), and a project attaches
one or more libraries through their connection files, one of them active (HPRJ-016).

The plan proposed one data file per document under the project's data directory, so that a user could hold one
document for writing while others read the rest.

## Decision

### A project type, not a new store

* A harness project is a project of the existing storage (ADR-0001): `<Name>.opl` and `<Name>.opldata/project.db`,
  opened, backed up, restored and deleted like any project. Its **project type** (`project.type`, ADR-0087) is
  `harness`. The project type decides which editors the project opens with; schematic pages are not offered.
* The **project folder** is `<Location>/<Name>/` (HPRJ-007): the wizard creates the folder and the project in it.

### One database, documents as objects

* **Variants** are objects of class `harness_variant` under the project root, in their stored order, with name,
  creator, description and the stamps (HPRJ-020).
* **Documents** are objects of class `harness_document` under their variant, with a kind (workspace, workdesk,
  nailboard, cable drawing, report, attached document) and a name; their contents (placements, paths, drawing
  objects, …) are their children. Project-level attached documents hang under the root.
* **The document is the lock unit.** ADR-0095 locks every object a unit changes and the page it is on; for a harness
  project the document plays the page's part: editing anything in a document locks the document. Two users edit two
  documents of one project at once; the second user of one document gets the conflict dialog naming the first.
* **Rejected: one file per document.** It would split one project into several databases with no transaction across
  them, while several operations span documents (updating a nailboard from its workspace, promoting a revision, the
  data exchange writing several workspaces). The leases, locks and journal of ADR-0095 already give the per-document
  isolation the spec asks for, in one database.

### Files and revisions

* Attached documents are files in the project's `documents/` folder (ADR-0001), the `harness_document` object naming
  the file.
* Revisions (HPRJ-014, HPRJ-015) are frozen copies of a document's subtree, stored in the same database under a
  revision object and read-only (a later task).
* Project templates (HPRJ-008) and backups (HPRJ-012) are the existing basic projects and project backups.

### Libraries

* The project's **library connections** are a list of connection file paths (ADR-0153) stored as a project property,
  with one active library. The part navigator shows the active library first (HPRJ-016).
* Placed library parts are copied into the project's parts copy (ADR-0064), so a project opens and reports without
  its libraries.

### Settings

* The three settings levels of HDOC-060 are layers of ADR-0005: application settings are the user and company
  layers, project settings the project layer, document settings properties of the document object.

## Consequences

* Backup, restore, delete, recent projects and multi-user editing need nothing new for harness projects.
* A conflict is reported per document, not per object, in harness projects.
* The cable-assembly flavour (HPRJ-006, HPRJ-088) is a harness project whose variants hold cablespaces only; it is a
  later task.
