# ADR-0050: Offline device numbering

**Status:** accepted (2026-11-10) · **Spec:** NUM-033…037, NUM-023, FUN-014, PAGE-019 · **Builds on:** ADR-0038 (the
numbering-format engine), ADR-0020 and ADR-0021 (adoption, the DT context of boxes), ADR-0022 (copying functions)

## Context

Online numbering (ADR-0038) gives each new device the next free DT. Offline numbering renumbers many existing devices
in one go: those of the selection, or the whole project. It works per identifier, with a format, a start value and an
increment, in graphical order, and shows an editable preview first (NUM-033…037). Devices span placed and unplaced
functions on several pages. Devices nested in a device box carry the box's DT in their own (`U1-K9`).

## Decision

* **A planner in core, `numbering_offline`.** The app only collects the range and shows the dialog.
  * `functions(Range)`:
    * `Project`: every function, placed or not.
    * `Pages`: the placed functions on the selected pages.
    * `Functions`: the editor's selected components, or every function of the devices selected in the device
      navigator.
  * `devices(range)` takes each device whose **main function is in the range**, with all its functions (placed
    elsewhere or unplaced; `function::device_of`). An auxiliary function alone brings nothing. So numbering one page
    changes other pages only where an auxiliary function of a numbered device lies (NUM-033's acceptance).
  * Graphical and external functions are no part of a device. External ones still count when clashes are checked
    (NUM-034).
  * Devices inside a device box are left out (NUM-034): their stored identifier holds the box's DT. Applying the
    numbering refreshes the touched pages the way every DT edit does (ADR-0021), so a box renumbered from U1 to U10
    takes its coil from `U1-K9` to `U10-K9`.
  * An unplaced main function is placed by its device's graphically first placed function.
* **Rows per identifier** (NUM-035). Each row has:
  * a format name, and whether it is numbered at all;
  * *only marked*: only "?"-flagged devices are numbered, and the flag goes;
  * a start value and an increment;
  * *group*: every identifier starting with the row's (K: K, KT, KA) shares its counter. The row with the exact
    identifier wins over the longest group.
  * Devices keep their own letters (KT stays KT) and, when the format keeps prefixes, their prefix.
  * Rows are remembered per identifier in the project (`project.numbering.offline.rows`).
* **Offline formats are named formats of the same engine.** `project.numbering.offline.formats` maps a name to a
  description and a `Format`. A built-in *Default* format (identifier and counter) is always there.
  * NUM-036 adds counter options: *by columns* (else by rows), *page counter* (restarts at the start value on each
    page) and *subcounter* (restarts whenever the rest of the value changes).
  * NUM-036 also adds *keep counter* to the format: the old counter stays and only the rest changes.
  * The order is graphical: pages in navigator order, then rows top to bottom (or columns left to right) by the
    insertion point. Unplaced devices come last.
* **Named online schemes** (NUM-023). `numbering::Scheme<T>` (a description and a value) and `Schemes<T>` serve
  both kinds: the device groups' formats online, one format offline. Exchange files carry one scheme with its name.
  * The numbering formats dialog selects, creates, copies, deletes, imports and exports schemes. OK writes the
    edits into the selected scheme and makes its formats the project's.
* **The preview is the plan** (NUM-037).
  * `plan` returns one proposal per device: the old and new identifier, and an error. `check` marks clashes: with a
    function outside the numbering in the same structure, or with another proposal. It runs again after every edit
    in the preview.
  * *Use original DT* restores a row. Applying refuses while any row has an error.
  * The changes set every function of the device that has its own DT; adopting functions follow through the
    refresh. Everything is one undo step.
* **The dialog's range** comes from the editor's selected components when the editor has the keys. Otherwise it is
  the pages selected in the page navigator, else the whole project. *Apply to entire project* overrides it. The
  device navigator's *Number DT…* passes the selected devices.
  * The function filter (shared with the device navigator) limits the main functions (NUM-035).
* **Pasted pages follow the insertion mode** (PAGE-017, PAGE-019, NUM-027). Their devices go through
  `renumber_copies` like pasted elements. When the project asks each time, the structure adaptation dialog offers
  the mode.

## Alternatives considered

* *Numbering every function individually:* auxiliary functions would need matching rules of their own. They share
  the device's DT by definition, so the device is the unit.
* *Numbering nested devices too (stripping and re-adding the box prefix):* this duplicates what the refresh
  already guarantees for any box rename.
* *Offline formats inside the online scheme:* they are chosen per identifier per run, not per device group. They
  share the engine, not the storage.

## Consequences

* The preview has a row per device (the number of its functions in a column) rather than one per function.
* Remainders:
  * T4.21: numbering cables whose DT is built from source and target.
  * T4.28: numbering devices controlled by PLC.
  * Phase 5: the preview's configurable columns, copying and pasting DT cells, and errors in the message log.
