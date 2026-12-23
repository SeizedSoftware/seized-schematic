# ADR-0261: External editing of every object type

**Status:** accepted (2026-12-23) · **Spec:** PRJ-058, PRJ-059, PRJ-061…065 (T14.16) · **Amends:** ADR-0097 (external
editing) · **Builds on:** ADR-0083 (spreadsheet templates)

## Context

ADR-0097 covered pages, functions, connections and parts, one language per file, and imported every row with a key. It
refused new pages, had no sub-objects, and read only the `#H#` and `###` cells of a template.

## Decision

* **Object types** are a table of codes in `external_edit`: also cables, structure boxes, path function texts, potential
  and pipeline definitions, graphical connections, and the other records of parts management. The codes are
  written into files and never change.
* **Sub-objects** (function templates, drilling patterns, accessories, …) come out in one of two ways, by their column: in
  rows of their own below their object, keyed in the second column, or, with an index, as columns beside the object's own.
  The first is for adding and removing, the second for editing the same one of every part.
* **The file names its columns.** The first row holds the property keys. An import reads the columns by it, so a file comes
  back without its scheme, and moved or deleted columns do no harm.
* **Languages.** "All languages" writes one column per language. An import replaces only the languages it holds.
* **New objects** are made from a copied row with the id `0`. A page is made by its full name and
  type, a function by its device tag, a record by its number. What a user draws (texts, boxes, connection symbols) is not made from a row: it has a place on a
  page, and a file cannot show one. Such rows are refused with that reason.
* **The import range.** An exported workbook has a defined name over its rows, and the import reads only the rows inside it,
  as PRJ-062 describes. A workbook without the name is read whole: many programs drop defined names when saving.
* **Formats.** A template's format sheet gives a cell per marker: `#ID#` keys, `#RO#` columns that are not read back, `#RW#`
  those that are, `#HD#` added header data. Without it all take the format of the `###` cell.
* **Calculate formulas** sets the workbook to calculate when it is opened. The program starts no spreadsheet to do it: the
  exported file is the same with or without one installed, and every spreadsheet program follows the flag.

## Consequences

* Keys carry UUIDs instead of numbers. `0` is the only id a user writes.
* A user who adds rows below the data must widen the name, or the import leaves them out. It names each row left
  out.
* An external program that opens the file before calculating (a script reading cell values) sees formulas without values.
