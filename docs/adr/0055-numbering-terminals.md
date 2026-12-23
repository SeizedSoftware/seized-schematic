# ADR-0055: Numbering terminals

**Status:** accepted (2026-11-10) · **Spec:** TRM-034, TRM-035, TRM-008 · **Builds on:** ADR-0038 (numbering
formats), ADR-0039 (terminals and strips), ADR-0054 (strip editing)

## Context

*Number terminals* gives the terminals of strips new designations in a sequence (TRM-034). The options come with
rules:

* PE/PEN, N and SH terminals: kept, numbered, or kept while holding their place in the count.
* Terminals allowing the same designation: kept, numbered alike, or numbered individually.
* Alphabetical elements: kept, kept after the new number, or overwritten.
* Only marked terminals (empty or "?"), with or without filling the gaps.
* Start value, increment, prefix and suffix.
* Whether the order may change.

The designations come from a scheme (TRM-035): the online format, or a table whose nth row is the nth terminal's.
Multi-level terminals of a strip that allows it share a number (TRM-008).

## Decision

* **Core `terminal_numbering::number`** returns the changes for a set of strips; the app commits them as one step.
* **Slots.** Each strip is first broken into slots, the things that take one value, in sequence order:
  * a terminal;
  * a group of associated distributed terminals (they always share their designation);
  * with *allow same designations within multi-level terminals* on the strip definition, a whole multi-level
    terminal. A partly selected one keeps its first terminal's designation.
* **The sequence** (TRM-034):
  * *Like sorting*: the strip order.
  * *Page-based*: devices by the graphic key of their first terminal: page, then the plot frame's report direction.
    *Alternative orientation* goes across it. The editor's page-based sort shares this key (`graphic_key`).
  * *Level-based*: level by level, each in strip order.
* **One counter per strip** hands out values: `prefix + counter text + suffix`, or the next table row.
  * The counter text is the terminals designation group's counter from the online numbering format, so its digit
    count applies.
  * When filling gaps, values the strip's unmarked terminals use are skipped.
  * A table that runs out stops the strip's numbering.
* **The rules apply per slot**, in this order:
  1. the extent;
  2. the non-floating category of its first terminal (PE/PEN before N before SH);
  3. multiple terminals;
  4. only marked;
  5. alphabetical elements.

  With *keep alphabetical elements*:
  * consecutive terminals with the same old number share the new one (`1, 1+, 1PE` → `2, 2+, 2PE`);
  * a designation of letters only is appended whole.
* **Keeping the order.** Without *allow change in sorting*, terminals without a sort code first get one from their
  current place, so new designations cannot reorder the strip.
* **Schemes are user settings** (`user.terminals.numbering.schemes`, with the last one used): a TOML map from name
  to `Online` or `Table(rows)`.
  * The built-in *Numeric* scheme cannot be deleted.
  * The settings dialog reuses the scheme toolbar with import and export.
  * A table is edited as one row per line, so a column pasted from a spreadsheet fills it, and *Quantity* sets its
    length.
* **Entry points:** *Tools > Numbering > Number terminals…* on the selected terminals' strips, else all; the strip
  and terminal menus of the strips navigator; and the strip editor's toolbar, where the dialog opens inside the
  editor over its selection.

## Alternatives considered

* *Reusing offline device numbering (ADR-0050):* that numbers DTs per identifier with a preview. Terminal numbering
  numbers designations within one DT, with rules the device numbering does not have.
* *A table edited as a grid of cells:* pasting a spreadsheet column into one multi-line field already gives the
  rows, without a clipboard parser.

## Consequences

* Remainders:
  * T4.19: numbering pins.
  * T4.20: the cable-based sequence.
  * T4.28: numbering terminals controlled by PLC.
  * Phase 5: the *according to device definition* and *Initiators* schemes, which take designations from function
    templates.
