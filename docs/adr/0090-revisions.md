# ADR-0090: Revisions

**Status:** accepted (2026-11-17) · **Spec:** PDAT-035…039, PDAT-051, PDAT-052, PDAT-054, PDAT-055 (reference
projects and the property comparison engine: PDAT-040…050, T6.14) · **Amended by:** ADR-0259 (what tracking marks and asks) · **Builds on:** ADR-0001 (sessions), ADR-0089
(defined working sections come with T6.37)

## Context

A delivered project changes, and every change has to be documented: which pages changed, why, by whom, under which
revision index. While the project is being changed, its changed pages are marked as drafts. When the change is done,
the changed pages are *completed*: they get the revision index, a description and a reason, and lose the draft mark.
Completing the whole project freezes it against further changes.

## Decision

* **Project states.** The project carries its state as a property: *standard*, *revision* (change tracking is on)
  or *completed*. A completed project is write-protected. The open session refuses changes, as it already does for a
  project opened read-only. Removing the protection (PDAT-051), after confirmation, makes the project editable again;
  completing it again restores the protection.
* **Revisions are stored objects.** A `revision` object under the project root holds the name, comment, creating
  user and date. Generating a revision (PDAT-037) needs every page of a revision project to be completed first. It
  turns a standard or completed project into a revision project.
* **Drafts are marked as the change happens.** In a revision project the session's commit pipeline gets one more
  derived stage. Every page an edit touches gets `page_in_draft_mode` in the same undoable step. That covers an
  object added, changed or removed on it, its own properties, and the page itself. This holds whoever made the change
  (the editor, a navigator, a property table), because every change goes through the session. Changes that only set
  revision bookkeeping properties (the draft flag, the page's revision data) do not count, so completing a page does
  not mark it again.

  This replaces the plan's "comparison with the last completed state" for drafts. Comparing would need a stored
  snapshot of every completed page and would report reverted edits as unchanged. Change tracking marks the
  edit itself. Comparison is the property comparison engine of T6.14.
* **Completing pages (PDAT-038).** The catalogue's page revision properties (`*_change_tracking`) are slotted, one
  slot per completion. Completing a page fills its next slot with the revision index, description, reason, user, date
  and, in a revision project, the latest revision's name, then clears the draft mark. The page itself thus carries its
  revision history, and Edit revision data lists it (PDAT-055). The page's current index is its last slot's. The
  project's revisions likewise fill one slot each of the project's revision name, user and date. Page types on the
  project's never-complete list are skipped. Those on its always-complete list are completed even when unchanged
  (PDAT-052).
* **Completing the project (PDAT-039).** In a revision project, every draft page is completed with the given data,
  then the project becomes completed and write-protected. A standard project becomes completed directly.
* **Revision index numbering (PDAT-054).** A scheme of a prefix, a counter and a suffix. The counter counts over a
  character set the way spreadsheet columns do (set A, K, S: A, K, S, AA, AK, …), with a minimum width and a filler,
  or numerically. The next index is proposed after the highest index the project's pages carry that the scheme can
  read.
* **Watermark (PDAT-036).** A draft page shows the project's watermark text at its centre. It is drawn, never stored
  and never selected.

* **Reference projects (PDAT-041, T6.14).** A reference project is a copy of the project files with its file state
  set to completed, so it opens only read-only (PRJ-002). The copy carries its creator, date, whether it is temporary,
  and the original's name. The original keeps an indexed list of its references (path and kind). A reference counts
  as associated only while its file is still there.
* **Property comparison (PDAT-042…046, T6.14).** The current project is compared with another one loaded read-only.
  * Objects are matched by their internal id. Alternative identification by candidate keys (PDAT-044), for
    projects whose ids change on regeneration, is a second matcher in front of the same comparison.
  * A comparison scheme names the compared properties per object class, or all of them, and whether new and deleted
    objects count. Without a scheme, every property of every object is compared. The revision bookkeeping and the
    data the system keeps (properties both internal and read-only, such as connection fingerprints) are never
    compared: they are no change anyone made.
  * A structure identifier replacement scheme (PDAT-045) maps reference identifiers to the project's before values are
    compared, so a renamed identifier is no change.
  * Each difference is one row: the object, the page, the kind (changed, new, deleted), the property and slot, and the
    old and new values. The rows are stored in the project as `comparison_result` objects, replaced by each
    comparison unless results are collected. That way the results dialog shows them again after reopening, and
    "reset to old value" writes the old value back.
  * Comparing can mark the differences (below), and "Add revision markers" marks the stored results again.
* **Revision markers (PDAT-047…050, T6.15).** A page element carries its marker, added or changed, and a marker
  text as properties. In a revision project, the commit stage that marks drafts also marks the elements an edit
  inserted (added) or changed (changed; an added one stays added). When the project creates deletion markers (a
  project property, set on when a revision is generated), deleting a placed element inserts a `deletion_marker` at
  its place holding its name, type, the session's author and the date. Markers are bookkeeping: they make no draft
  and are never compared. The scene draws a revision cloud of arcs around what a marked element draws, in the added
  or changed colour, behind everything and out of reach. Deletion markers are a cross and the name. With markers
  hidden, both go, except that deletion markers still show while invisible elements are shown. Delete revision
  markers clears the markers and removes the deletion markers on the selected pages or the project; deleting
  revision data erases the pages' completions and drafts.

## Consequences

* Draft marking costs one walk from each changed object up to its page, and only in revision projects.
* An undo takes the draft mark back with the edit that set it.
* Deleted pages leave no page to mark; the list of deleted pages and the deletion markers come with the
  revision markers (T6.14).
