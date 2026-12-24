# ADR-0159: Harness reports

* Status: accepted
* Date: 2026-11-23
* Task: T10.13 (spec HDOC-053, HDOC-055, HDOC-057, HDOC-058); later HDOC-054, HDOC-056, HDOC-059 … HDOC-069
* Builds on: ADR-0061 (the list file writers, xlsx among them), ADR-0067 (report pages of schematic projects),
  ADR-0155 (harness projects and their documents), ADR-0156 (lengths)

## Context

A harness project reports its wires, cables, parts, connectors and harnesses: a wire list for the cutting machine, a
bill of materials for purchasing, a cable report for the assembly line. The reports are tables the user reads,
sorts and exports to text, CSV, XML (opened formatted in a browser through a style sheet) and spreadsheets, and they
change with the 3D documents they come from. The same columns appear in tables placed on nailboards and in the
keyword sets of external processing (later tasks).

Schematic projects already have report pages (ADR-0067): reports laid out as pages of a page template. Harness
reports are not pages in the harness tool; they are tables of their own.

## Decision

* A **report** is a `harness_document` of kind Report (ADR-0155) recording its **type**, its **sources** (harnesses
  of 3D documents, as nailboards record theirs, ADR-0158) and its column settings. A report type is a **function
  from the harness model to rows**.
* The rows are **stored with the report** and only change when it is updated (HDOC-054), so a list that went to the
  workshop stays what it was. A report is **out of date** when that function would store something else now; the
  window says so and offers Update, and Update in the project tree covers reports as it covers drawings.
  * Stored is every column a row has a value for, before sorting and filtering, and once per part its free
    properties and master data. Columns, their order, sorting and the filter choose from that and need no update.
  * What decides the rows (type, sources, electrical configuration, options) updates the report in the same undo
    step: a changed option shows its rows at once (HDOC-056).
  * Exports and external processing write the stored rows, and an export of an out-of-date report says so. A report
    that was never updated, such as one from before this rule, is not exported: an empty list would be taken for a
    project without wires.
* A row is either a **main** row (a cable, a harness), a **sub-entity** row (the cable's wires) or a **totals** row,
  so the table can colour them (HDOC-053) and the exports can keep their order.
* Each report type has **one column registry**: the columns it offers, each a key, a caption and a function from the
  row's object to its text. The report's own columns are an ordered subset of the registry; tables in drawings,
  exports and external processing take their columns from the same registry.
* **Lengths** in columns come from ADR-0156's functions: Length = raw length + the document's global
  extra length + the pins' fixed extra lengths + embedded lengths; the per-end length types (stripping, residual, …)
  are reported as *from* (the end at a connectable object or special component) and *to*.
* **Exports** write the rows in their order and the columns in the report's order:
  * txt: tab-separated with an optional header row;
  * csv: RFC 4180 with an optional header row;
  * xml: one element per row with one child per column, the column key as its name and free properties prefixed
    `userdef_`; the type's **XSLT style sheet** is written beside the file and named by an `xml-stylesheet`
    processing instruction, so a browser opens it formatted;
  * xlsx: through ADR-0061's workbook writer.
  * xls (added with T14.24): a small writer of our own, `seized_io::xls`, for programs that read nothing newer. It
    writes values only, in as many sheets as the format's 65536 rows ask for.
  Exports are deterministic (no dates or ids), so they are compared with golden files.
* **Report templates** are the report's type, columns and settings stored as a settings object and applied when a
  report is created from them (later task).

## Alternatives considered

* **Report pages (ADR-0067) for harness reports**: they lay reports out on paper, which harness reports do not need
  until they are placed in drawings; tables are what the spec's report environment shows.
* **Working the rows out whenever a report is shown** (the first version of this decision): it needs no Update and no
  status, but a report then changes under its reader, and nobody can tell that the project moved on since the list
  was sent. The specification has both.
* **A signature of the sources, as nailboards have** (ADR-0158): cheaper to compare than the rows, but it also changes
  with things a report does not show. Comparing the rows themselves is exact, and costs one update per change of the
  project while a report is open.

## Consequences

* A new report type is a row function and a column registry; the table, the exports and the command line need
  nothing new.
* Golden-file tests pin the export formats.
