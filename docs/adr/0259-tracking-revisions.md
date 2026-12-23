# ADR-0259: Tracking what a revision changes

**Status:** accepted (2026-12-23) · **Spec:** PDAT-048, PDAT-049, PDAT-052, PDAT-056 (T14.16) · **Builds on:** ADR-0090
(revisions), ADR-0098 (working sections)

## Context

ADR-0090 marks drafts and page elements in the session's commit stage, so no edit escapes it. The stage read only the
project's properties. Three things therefore stayed out: the marker text could name nothing but the last revision, deleted
pages were listed with every page block counted whatever the project's page structure, and nobody was asked what a change was
for. Two faults came with it:

* Updating a report deletes its pages and makes them anew. The new pages had no revision data, so completing a project and
  updating one report lost that report's history.
* Every text of an updated report was marked as added, though most rows said what they said before.

## Decision

* **The app gives the session what tracking needs** (`revision::Tracking`): the settings, the display format and the working
  section in use. The marker text template is a block format like any other, evaluated on the marked object.
* **New in report** is a marker of its own with a colour of its own. A report's old and new pages are compared by what each
  text prints. A text no row of the report held before is new; a text that only moved to another row or page is not.
* **A page made anew takes over the revision data and draft mark** of the page of the same name it replaces.
* **Groups.** With "Individually mark modified elements in groups" off, a group has one marker, and so has a page that is
  new as a whole. The marker text stands outside the cloud, or inside when texts are to be highlighted; a group's always
  stands inside, because its cloud is the only one there is.
* **A deletion marker holds everything deleted at its place**, the last deleted at index 1. Deleting the marker itself
  brings it back; "Delete permanently" goes around tracking (`Session::commit_untracked`) and is the only way to lose one.
* **A deleted page keeps its revision data in the same slots as a completed page**, with the working section it was deleted
  in. The revision overview reads both alike; the form property "Output deleted pages" takes them in.
* **Describing a change is asked after the edit, not before.** The commit stage collects what an edit made a draft or
  marked, and the app asks once no other dialog is open. The edit is never blocked, a cancelled question leaves the automatic
  text, and what an undo took back is not asked about. The answer joins the edit's undo step.

## Consequences

* A report whose rows are renumbered shows the renumbered cells as new. That is what changed in print.
* The comparison of projects (PDAT-042) does not mark new texts in reports: it matches objects by id, and reports are made
  anew. The requirement asks for it in change tracking only.
