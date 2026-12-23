# ADR-0086: Macros

**Status:** accepted (2026-11-14) · **Spec:** MAC-001, MAC-013, NUM-020, NUM-027, FUN-031, CON-026, EDT-048…052
(what macros carry) · **Builds on:** ADR-0007 (page graphics), ADR-0013 (referenced files), ADR-0022 (copying
functions), ADR-0085 (master data management)

## Context

A macro is a reusable piece of a schematic, saved from one project and inserted into others. It comes in three
kinds:
* a window macro: a cut-out of a page;
* a symbol macro: a component with what belongs to it;
* a page macro: whole pages.

Each macro name holds up to 26 variants, A to Z. For a window or symbol macro, each variant names its own
representation type. A macro also carries:
* a name, version, source project and description;
* a preview image;
* a handle, the point that follows the cursor when inserting;
* the data of its page.

Master data (symbols, parts, forms, plot frames) is referenced by name, not copied. When the target project lacks an
item, completing its master data from the pool fills the gap.

Inserting a macro is pasting objects that came from elsewhere. The app already does that in two places:
* the element clipboard (GED-024), with its DT handling (ADR-0022) and the insertion mode of copies (NUM-027);
* inserting a DXF drawing (PAGE-030), which follows the cursor through the same Place tool.

## Decision

* **A macro file is a project database** (`seized_store::ProjectDb`), with the same schema and migrations.
  * It holds one `macro_file` object: the macro's name and kind.
  * Under it, one `macro_variant` object per variant holds:
    * its letter and representation type;
    * its description, version and source project;
    * the handle;
    * "to page scale";
    * the type and scale of the page it came from.
  * The macro's objects sit below their variant. Top-level elements are the variant's children; deeper objects keep
    their own parents.
  * Coordinates are stored relative to the handle, so inserting places the handle at the picked point.
  * The preview image is a PNG carried as a basic file, `previews/<letter>.png`.
  * Reusing the project database gives the format the following for free:
    * schema versions and migrations;
    * transactions;
    * property values of every type;
    * a place for embedded files.
  * One file per macro name:
    * window macros: `<name>.sschwm`;
    * symbol macros: `<name>.sschsm`;
    * page macros: `<name>.sschpm`.

    The spec's `.opwm`, `.opsm` and `.oppm` carry the old product name, which ADR-0036 retired.
* **What is saved** is what copying the selection puts on the clipboard (`copy_set`): the selected elements, their
  groups, and the managed auxiliary functions of the selected components.
  * Unplaced functions are left out (FUN-031), apart from the managed auxiliaries that follow their main function.
  * Connection definition points and block formats with their local tables are objects and properties like any
    other, so they travel unchanged (CON-026, EDT-048…052).
  * The displayed DTs are noted as on the clipboard (ADR-0022) and stored on the variant.
* **Saving a variant that already exists** is refused unless overwriting is confirmed (MAC-001). A new variant joins
  the existing file.
* **Inserting is placing through the Place tool, which repeats until cancelled.**
  * The app's pending insertion becomes `Insertion { objects, dts, kind }`. The kind is either a drawing (placed once,
    no numbering) or a macro (repeated, numbered).
  * A macro's objects therefore get fresh ids, the project's insertion mode for copies with its prompt for
    duplicates (NUM-020, NUM-027), and their displayed DTs carried over.
  * Every inserted function gets `macro_id`, the id of that insertion, and every inserted connection gets `macro`,
    the macro's name and variant.
  * Every inserted object also gets three internal properties: the insertion (`macro.instance`), the macro file and
    variant (`macro.file`), and where the handle went (`macro.handle`). Exchanging a variant or updating a macro
    (MAC-010, T6.4) finds the placed macro's objects through these. It replaces them with the file's variant at the
    same handle, and each new function takes the device tag of the old one with the same function definition, in
    graphical order.
* **Libraries (DEV-019)**: a variant stores its source project's symbol library names in order. On insertion, a
  library the project lacks, both by name and in the pool, is taken from the same position of the project's list.
  When even that fails, the component keeps the name and shows a red X, and the libraries are reported with their
  positions.
* **Master data**: inserting completes the symbol libraries the macro's components name from the pool (ADR-0085)
  when the project lacks them. Forms, plot frames and parts follow the project's own completion.

## Consequences

* A macro file opens with the same code as a project and can be inspected with any SQLite tool. Its size is that of a
  small project database, a few tens of kilobytes.
* Clipboard paste and macro insertion share one path. A fix to DT handling or numbering applies to both.
* Page macros (T6.3) store several pages under one variant and insert them through the page paste path
  (`page_copy::paste_pages`) instead of the Place tool.
* The macro collection (T6.2) indexes the files by reading only their `macro_file` and `macro_variant` objects.
