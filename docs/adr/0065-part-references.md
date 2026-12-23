# ADR-0065: Part references at main functions

**Status:** accepted (2026-11-13) · **Spec:** DEV-044, FUN-033…035, FUN-042…044, FUN-049…052, PART-034, FUN-001 ·
**Builds on:** ADR-0018 (functions and devices), ADR-0031 (derived properties), ADR-0064 (the parts database)

## Context

A device gets its commercial identity by parts chosen at its main function: up to 50 rows of part number, variant,
quantity and editable *part reference data* (FUN-044, FUN-051). Choosing a part also writes some of its data to the
function (FUN-043), asking when they differ (FUN-050). The project has to keep working without the central database
(PART-001, FUN-034), so the parts it uses travel with it. Reports and the bill of materials (T5.18, T5.26) read the
references, and so do filters and block formats, which see a function's `part_number[n]`.

The catalogue models both sides:
* the function class has 50-slot keys (`part_number`, `part_variant`, `part_allocation`, ...);
* a `part_reference` class has the reference data (`part_ref.*`: quantity, subset length, BOM group, item number,
  allocation, module flag, ...).

## Decision

* **One `part_reference` object per row**, a child of the main function, ordered by `part_ref.position` (1…50). It
  stores:
  * `part_ref.part_number`, `part_ref.part_variant` and `part_ref.count` (quantity, default 1);
  * `part_ref.data_source`;
  * the reference data the user entered.

  Moving a row moves the whole object with its reference data. Deleting the main function deletes its references,
  as with templates. Only a function that `takes_parts` (main functions; main terminals) may have them (FUN-001,
  DEV-044).
* **The function's slot keys are derived** (ADR-0031): `part_number[n]` and `part_variant[n]` of a function read row
  n's reference. Filters, block formats and reports keep addressing the function, and nothing is stored twice.
* **The project's parts store** is a `parts_database` object under the project root (ADR-0064), holding a copy of
  each referenced variant with its function templates. Selecting a part copies it from the central database unless
  the project already holds the same variant; refreshing a project copy is synchronization (T5.11). Removing a
  reference leaves the stored part; reorganizing removes unused ones (T5.11).
* **Reference data defaults from the part.** A `part_ref.X` without its own value shows the stored part's `part.X`
  when that key exists. A value the user typed is stored and shown differently. Clearing it brings back the part's
  value.
* **Transferred data (FUN-043)** is a fixed table of (part key, function key) pairs, applied from the first row's
  part only. The function's technical characteristics come from the part only when the part has no main template, or
  its main template has none.
  * Differences against non-empty function values become *conflicts*. Each is resolved retain, overwrite or attach,
    as in FUN-050's columns.
  * The core computes the conflicts; the dialog only chooses.
* **The part chooser is the parts editor in choosing mode** (FUN-049): the same tree, list, filters and Find, plus
  multi-selection returned to the Parts tab. Pre-filtering (PART-034) and preselection lists (FUN-042) are filters
  composed in front of the editor's own, so every chooser applies them alike.
* **Selection works on the dialog's copy.** The Parts tab edits rows inside the function's properties dialog; OK
  commits rows, reference data, transferred values and the project copies of the parts in one undoable step.

## Alternatives considered

* **The function's 50-slot keys as storage**: no new objects. But reference data per row would need about 60 more
  50-slot keys, moving a row would rewrite every slot, and the BOM would have to scan slots. The catalogue already
  separates the `part_reference` class.
* **References to the central database only** (no project copies): smaller projects, but a project opened without
  the database would lose its parts data and reports, which PART-001 forbids.
* **Transfer by matching key names**: fragile (part and function keys differ in naming), and it would silently
  write unrelated values. An explicit table is reviewable and testable.

## Consequences

* T5.8 (device selection) overlays the stored part's templates onto the device's functions, using the same project
  copy.
* T5.11 (synchronization) compares project copies with the central database by identity.
* T5.26 (bill of materials) iterates `part_reference` objects across functions, part definition points (T5.14) and
  project parts.
* Device protection (DEV-063, ADR-0034) guards references through their parent function: a protected device refuses
  part changes.
