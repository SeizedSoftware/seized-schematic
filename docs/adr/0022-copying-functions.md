# ADR-0022: Copying functions: displayed DTs travel

**Status:** accepted (2026-11-05), amended by [ADR-0023](0023-device-structures.md) (the target structure is each
category's device structure, applied by the refresh) · **Spec:** FUN-031, DEV-065, PRJ-034, PAGE-019, NUM-028

## Context

Copying elements (GED-024) and pages (T1.19) has so far cloned objects with every property, so a pasted component
kept its full DT. Copied from page `=A1` to page `=A2`, a coil showing `-K1` then showed `=A1-K1`: its full DT still
named the source page's structure. The spec says the opposite. Pasted unchanged (NUM-028 "do not modify"), the
displayed DT stays and the full DT takes the target page's structure identifiers. Copied into a project with a
reduced structure, "the tag as displayed never changes; in the identifying part, only blocks that exist in the
target structure are adopted" (PRJ-034).

ADR-0020 and ADR-0021 already keep displayed DTs across page edits. Before an edit, a snapshot notes each
component's displayed DT in its context; after it, `adoption::refresh` gives the components whose context changed
the full DT of their displayed DT in the new context. A component showing no DT re-adopts from its new neighbours.

Copying also has its own semantics (FUN-031):

* Schematic to schematic copies placed functions.
* Schematic or navigator to navigator gives unplaced functions; the placement is lost and the data kept.
* A main function managing its unplaced auxiliary functions (DEV-065) takes them along. The copies are renamed
  with the pasted main function.

## Decision

* **Copying notes the DTs.** Whatever copies functions (the element clipboard, copied pages) notes, at copy time, a
  snapshot of the copied components: displayed DTs in their source context, and which show none. This is the same
  `adoption::Snapshot` an edit notes. The source may be gone or in another project by the time of pasting.
* **Pasting refreshes in the target.** At paste time the note is re-keyed to the copies' new ids and merged into the
  target page's snapshot. The ordinary `refresh` after the edit then completes each copy's displayed DT in its new
  context (page, structure boxes, device boxes) and lets copies showing no DT adopt there. Pasting is one undo step,
  as every page edit.
* **The target structure filters.** Before re-keying, the note drops blocks the target project does not use,
  from the displayed DTs and from the copies' stored DTs (PRJ-034). Until per-category device structures exist
  (T3.13), the device blocks a project uses are its page structure's identifying and describing blocks.
* **Unplaced copies keep their full DT.** Pasting into the device navigator makes every copied function unplaced:
  placement properties removed, parent the project, full DT kept (filtered by the target structure). Navigator
  copies of unplaced functions behave the same.
* **Managed auxiliaries travel with their main function.** Copying a main function that manages its unplaced
  auxiliaries (DEV-065) copies them too. Pasted, they take the full DT the pasted main function ends up with, in
  the same step.
* **"Do not modify" is the only insertion mode until NUM-028.** The insertion mode dialog, with numbering on paste,
  comes with numbering. It will act on the same note: numbering rewrites the noted displayed DTs before the refresh.

## Consequences

* Copies of a device pasted unchanged into its own structure give a second main function with the same DT. The
  device navigator shows it as a problem device (FUN-001), as the spec allows (FUN-031: "device logged as faulty,
  project remains editable").
* Macros (Phase 6) are copies too and reuse the note.
