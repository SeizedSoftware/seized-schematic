# ADR-0048: Device cross-references

**Status:** accepted (2026-11-10) · **Spec:** EDT-001…005, EDT-011, EDT-013…016, EDT-018, EDT-025, EDT-028,
EDT-036, EDT-038, DEV-048, PAGE-043, PAGE-047 · **Builds on:** ADR-0014 (plot frames), ADR-0023 (device identity),
ADR-0045 (plot-frame locations of interruption points)

## Context

The placements of one device refer to each other, so a reader finds a coil's contacts and a contact's coil across
many pages (EDT-003). A reference is a location in a plot frame (EDT-001); the project decides how it is written
(separators, rows, full structure identifiers, abbreviation; EDT-014, EDT-015) and which representation types refer to
which (EDT-018). Pair cross-references (EDT-005) and per-component display modes (EDT-002) refine it. ADR-0045 already
wrote interruption point locations as `/page.column`.

## Decision

* **Derived, never stored.** A function's `cross_reference` is computed when read (`xref::text` through
  `derived::value`): the references are always current, after any edit, move or DT change, with nothing to update.
  The starter symbols show it below the DT. A structure box's `cross_reference_main_aux_function` works the same way
  (`xref::box_text`).
* **Who refers to whom** (`xref::targets`). A device is a DT (`function::device_of`, ADR-0023). Only placed
  functions in the multi-line, single-line, overview and pair cross-reference representations, on logic pages, take
  part. The main function refers to every auxiliary function; an auxiliary function refers to the main one. A main
  function's list is sorted by connection point designation: numeric first, then by length, then alphabetically; ties
  keep graphical order. Between representation types the project's matrix decides: multi-line↔single-line (off by
  default, and between a main and an auxiliary function the main one must be multi-line), overview→schematic (on),
  schematic→overview (off), and optionally only the first reference of each type.
* **Pairs** (EDT-005). A pair cross-reference contact on a multi-line page and an auxiliary multi-line function of its
  device pair up when they have one function definition and the same designations. They refer to each other, and the
  main function no longer refers to the wired twin.
* **Exclusions** (EDT-025). A device connection point that takes its DT from the device box around it neither shows a
  reference nor gets one; the box's reference covers it.
* **One location formatter** (`xref::location`): page, then column, then row (the row only with the new *Show row*
  setting, and only where the frame numbers its rows), or page, row, column with *swap*. Outside the frame it gives the
  page only.
  * A full structure identifier leaves out the blocks equal to the referencing page's; when any differ it replaces
    the separator ahead of the page (`=AA1+BC1/2.5`).
  * Without page, or the same page with *suppress identical page*, the page is dropped and the separator ahead of it
    stays only if the settings say so.
  * Parentheses and per-page-type prefixes (on references to main functions) complete it.
  * Interruption points write their locations through the same function: the general separators, rows and swap,
    with their own page-names-only and full-structure options.
  * `xref::layout` is the one matrix layout (by row, or by column), shared by both.
* **Per component** (EDT-002, EDT-013): display mode *automatic* (only when the displayed DT is not empty; adopting
  components show none), *never* or *always*; references per row or column; a manual multi-line cross-reference above
  the automatic one, typed in the component dialog.
* **Interruption point targets** (EDT-016). With the settings, a pair's or star's reference shows the functions its
  partner's connections reach on the partner's page (`-K1:A1`), beside or below it.
* **Navigation** (EDT-036, EDT-038).
  * Go to (cross-referenced) on an interruption point lists every point of its name; on a structure box, every box of
    its DT.
  * Go to (counterpiece) reaches a pair partner and a structure box's main placement.
  * A connection entry goes to its first definition point.
* **PDF jumps** (PAGE-043, PAGE-047). Each component's symbol area carries up to three internal links: the left third
  to the next placement of its device's sequence (every representation, graphical order), the middle (of an auxiliary
  function) to the main function, the right third to the previous placement. With the scheme's *simplified jump
  function*, the whole component links to its first cross-reference. The writer maps every page before writing, so a
  link can land on a later page.
* **Measured.** 50 references among 10,000 functions cost 146 ms because `function::device_of` built every device of
  the project. It now compares the stored device identifier first: 24 ms (release). Page content is cached per
  document revision, so this is paid once per edit, not per frame.

## Alternatives considered

* *Storing references and updating them on change:* every DT edit, move, page rename, or settings change would have to
  find and rewrite the affected functions on every page; derived values cannot go stale.
* *An index of devices kept with the document:* faster still, but the measured cost after the identifier filter does
  not justify a cache and its invalidation yet.
* *Rows always shown when the frame has them:* the spec's own examples (EDT-001 "page 2 plus column 8", EDT-016
  "7.8") write page and column for frames that number their rows, and EDT-015's swap example writes the row. A
  setting resolves this; it is off by default.

## Consequences

* Contact images (T4.10) build on `xref::targets` and the same locations.
* Remainders:
  * T4.10: contact image labels and sizes.
  * T4.27 (done there): abbreviation rules for DTs (the targets of interruption points leave out the structure
    identifiers equal to the referencing page's, without full structure identifiers), the suppressed document
    type separator, references at supply connection points (PLC supply points between overview and schematic).
  * T4.27: the zoom of PDF jump targets (krilla 0.8 writes no XYZ zoom), the red frame and the held jump area, the
    display property of structure boxes.
  * Phase 5: auxiliary functions of the device definition listed first, device tag lists as targets with their marker,
    and report and device-page jumps.
  * Phase 6: the external prefix of subprojects.
  * Phase 7: additional representation types.
  * Phase 8: panel layout references and their markers.
