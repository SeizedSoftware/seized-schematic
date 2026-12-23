# ADR-0129: Copying layout spaces and saved layout space views

**Status:** accepted (2026-11-20) · **Spec:** P3D-007, P3D-010, P3D-059, NEWS-017 (T8.13) · **Builds on:** ADR-0119
(layout spaces), ADR-0120 (part models), ADR-0123 (collision checking)

## Context

A layout space owns its items as its subtree (ADR-0119). Items know their device by the device tag blocks copied
onto them when placed (T8.6), not by an object reference. Their models live in the project's `models` folder, keyed
by hash (ADR-0120). Element groups (P3D-023) are tags: a random UUID shared by the members' text property.

P3D-007 copies, cuts and pastes layout spaces, naming the target automatically (highest number plus one) or as
typed, overwriting a namesake on request, and optionally renumbering device tags and grouping signs. P3D-010 saves
up to ten views per layout space: a camera and the shown/hidden state, each applied on its own. Copying a single
layout space does not carry its saved views. NEWS-017 adds a compression rule removing view entries for items that
no longer exist.

P3D-059 asks for navigation and measuring in a read-only session with placement disabled. The application already
has one edit gate, `AppState::can_edit` (read-only open, rights, write protection), and the layout space navigator
enables its editing commands by it.

## Decision

### Copying

* **A copy is the layout space's subtree, cloned with fresh ids, parents remapped.**
  * Saved views are left out (P3D-010).
  * Every text property whose value is the id of a copied object is remapped to the copy's id, so references
    inside the layout space keep pointing inside it. References to objects outside the subtree are kept.
  * Any other UUID text, such as an element group tag (P3D-023), gets a fresh UUID, the same one throughout the
    paste, so the copies form their own groups instead of joining the source's.
  * Routes are not copied: they belong to their connections, which stay where they are.
* **Numbering is a choice of the paste, not of the copy.**
  * With *Number*, each distinct device tag among the copied items gets the next free number of its stem, the
    text before its trailing digits, over the project's functions, items and the copies made so far.
  * Items sharing a tag keep sharing the new one.
  * Grouping signs are renumbered the same way per prefix (S, MP), using the existing next-sign rule.
  * Without *Number*, the copies keep their tags and so show the same devices again.
* **The target name is automatic (the next number) or typed.**
  * A typed name that exists is refused unless *Overwrite* is set; then the existing layout space is deleted in
    the same command.
* **Cut is copy, then delete.** Both are one undo step each.
* **The clipboard holds the cloned objects and the models they use.** A paste into another project stores the
  models in that project first, so the copy draws there.

### Saved views

* **A saved view is an object under its layout space**, with:
  * a tile number (1–10) and a name ("View n" by default);
  * the camera (target, azimuth, elevation, roll, scale) as numbers;
  * the hidden items' ids;
  * two flags: apply the viewing angle, apply the visibility.
* **Saving onto an occupied tile** replaces it. The confirmation is the dialog's job.
* **Applying a view:**
  * sets the camera when the angle flag is on;
  * when the visibility flag is on, sets every item of the layout space hidden or shown as stored.
* **Compression rule `3d.view_references`** ("Remove invalid items and connections from layout space views",
  under "3D data") drops stored ids that are no longer items of the view's layout space.

### Read-only sessions

* No separate viewer mode: a read-only session is the existing one.
* Navigation, saved views (applying only) and Measure stay available. Every 3D command that changes the
  project is disabled by `can_edit`.
* Applying a view's visibility changes stored data, so in a read-only session only the camera is applied.

## Consequences

* Copies need no knowledge of each 3D object kind: the id remapping covers present and future references within a
  layout space.
* A text property that happens to equal a copied object's id would be remapped. Ids are random UUIDs, so this does
  not happen by accident.
* Saved views travel with whole-project copies and backups, as they are ordinary objects.
