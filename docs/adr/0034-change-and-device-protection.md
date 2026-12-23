# ADR-0034: Change protection and device protection

**Status:** accepted (2026-11-05) · **Spec:** DEV-062…064, DEV-066, DEV-067

## Context

**Change protection** (DEV-062) locks pages, functions, structure identifiers and similar objects against any change
or deletion. Everything below a protected object is locked too: a protected page's functions show "change
protection (hierarchical)".
* Protection comes from several sources that add up and are removed independently: manual protection, and
  automatic protection from pre-planning, filed-off subprojects, completed working sections and 3D import.
* Automatic protection can be lifted temporarily for corrections (DEV-067).

**Device protection** (DEV-063/064) keeps a device's functions in the project:
* Deleting a protected placed function only returns its placement, and pages deleted around protected functions
  leave them unplaced.
* DT adoption leaves the device tags of protected devices alone.
* Assigning onto a protected function is refused. A protected source passes its data and protection to the target
  and is then removed.

The spec catalogue has `change_protection`, `change_protection_hierarchical` and `device_protection` on functions,
all read-only. It has no place for the sources.

## Decision

* **Sources are stored, indicators are derived.** `change_protection_sources` (a comma list of source keys) and
  `change_protection_suspended` are hand-written definitions on pages, functions and structure identifiers.
  `change_protection` (the object's own) and `change_protection_hierarchical` (its own, or that of the page or group
  above it) are derived values (ADR-0031): they are computed when read and cannot disagree with the sources. Manual
  protection cannot be suspended; the automatic kinds can.
* **The session enforces change protection for every edit.** `Session` passes every change list through
  `protection::guard` before applying it, whatever made it: a dialog, a tool, the command line, undo or redo. It
  refuses to set a property of a protected object, to remove or move one, or to insert into one. The three
  protection properties themselves are always writable, so protecting, lifting protection and undoing either
  always work. Enforcing it in each command instead would leave every command that forgets the check unprotected.
* **The guard keeps device-protected functions from being deleted.** Removing one is refused, unless the same
  change list first removes its protection, which is how assign hands a protected source over. The deleting
  commands turn the deletion into unplacing: deleting elements on a page, and deleting pages
  (`page::delete_pages`).
* **DT adoption skips any page that has a protected device among the components it would change**, as DEV-064
  says: no device tag of that page changes.
* **Device protection is per function**, set for whole devices by the activate and deactivate commands (DEV-066). A
  device whose functions mix protected and unprotected ones is reported by `protection::mixed_devices`, for the
  check run.
* **Copies are not change-protected.** Copying a protected page, element or function gives a new object without the
  protection sources, because the original's protection describes its own history (filed off, revised). Device
  protection is kept: the spec stores it with the main function, so that copies and macros carry it.
* **What protection may cover:** change protection is set on pages, functions and structure identifiers. Elements
  inherit it from their page or group.

## Consequences

* A protected page or identifier refuses project-wide operations that would change it: renumbering, renaming an
  identifier everywhere, updating path designations. The operation fails with a message naming the protected
  object, and nothing changes. Skipping protected objects instead is a choice for those operations to make when
  they meet automatic protection (subprojects in Phase 6, pre-planning in Phase 7).
* The automatic sources are recorded now so that the dialog and the guard already handle them. They get set by
  their features: subprojects and working sections (Phase 6), pre-planning (Phase 7), 3D import (Phase 8).
* Blocking part changes on protected devices arrives with parts (Phase 5), and the check run for mixed devices with
  the checks (Phase 5). Planning objects are protected when they come (Phase 7).
* **Connection objects (T4.27):** connections, connection and potential definition points and interruption points
  take change protection and device protection (`protection::PROTECTABLE`, `DEVICE_PROTECTABLE`). The points lie
  on pages and inherit their page's protection. A connection hangs under the project, so only its own protection
  covers it; its page's protection already keeps the lines it is derived from unchanged. A device-protected
  connection object cannot be deleted at all, as there is no unplacing it. The protection dialog takes the
  protectable objects of the selection, and the connections navigator opens it on its rows.
