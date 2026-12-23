# ADR-0097: External editing

**Status:** accepted (2026-11-18) · **Spec:** PRJ-058…065, AUTO-046, API-033, PART-036 *(rest)*, PART-005 *(rest)*
(T6.36) · **Amended by:** ADR-0261 (all object types, languages, sub-objects, the import range) · **Builds on:** ADR-0005 (schemes), ADR-0083 (spreadsheet templates), ADR-0092 (actions)

## Context

Users export project data or parts data into a file, edit it in a spreadsheet or text editor, and import it back
(PRJ-058). The edits change properties, and rows added on purpose create functions or parts (PRJ-063).

* A scheme chooses one object type, the file type, the target, a template and the exported properties in order
  (PRJ-061, PRJ-064).
* Informational columns (the full device tag, the function definition, the position, the full page name, the page
  type) are exported but ignored on import.
* The export dialog writes the file, optionally starts the application, or does a round trip: it edits in the
  external application, then reloads (PRJ-065).
* Actions do the same without the dialog (AUTO-046, API-033).

What exists:

* `seized-io` reads and writes XLSX (`list_file`) and fills spreadsheet templates at marker cells
  (`workbook_template`, ADR-0083: labeling).
* The property registry knows every class's properties: type, read-only flag and category.
  `props::parse_value` turns edited text into a value of a property's type. Multilingual texts are set per
  language.
* Object ids are UUIDs. The spec's keys are integers (`17/1234`), which our ids are not.

## Decision

* **A row's key** is its first column, `<object type>/<object id>`, where the id is the object's UUID. A key
  with id `0` is a new object (PRJ-063). The object type codes are fixed: 13 pages, 17 functions, 24 connections,
  117 parts. They are written in the file, so they never change.
* **Schemes** live in the scheme group `external_edit` (ADR-0005). They hold:
  * the object type, chosen when the scheme is created and never changed;
  * the file type: XLSX, tab-delimited UTF-8 text, tab-delimited UTF-16 text ("Unicode"), or the XML exchange
    file;
  * the target file and the template, both with path variables;
  * the header mode: none, the property name, or complete as `<object type> / <property>`;
  * the application to edit with;
  * the columns, as an ordered list of property keys.

  Columns of computed informational values have keys of their own in the `info:` namespace: `info:dt_full`,
  `info:position`, `info:page_full`, `info:page_type` and `info:definition`. A shipped `Default` scheme exists for
  each object type.
* **What is changeable.** A column is changeable when its property is a stored, editable property of the class.
  Informational and read-only columns are written but never read back. The import changes only changeable
  columns whose text differs from what the export would write now, so an untouched column never rewrites a value.
* **Language (PRJ-065).** One language per export: multilingual properties are written and read in it, and an
  import replaces only that language. "All languages" is not offered.
* **The import** reads the file's rows by key:
  * An unknown type, or an id the project lacks, is reported and skipped.
  * Rows of new functions create unplaced functions with the row's properties, the device tag included.
  * Rows of new parts are created in the parts database.
  * New pages are refused, because a page needs its type and structure, which the page dialog gives.
  * All changes are one undo step, and every refused row is listed.
* **Parts data** goes through the same scheme kinds, with object type parts.
  * Records are identified by object id (default) or by part number and variant.
  * The import mode is to add new records, replace existing ones, or both (PRJ-065, AUTO-046).
  * Replacing is complete: the record's exported properties take the file's values, and empty clears.
* **Templates (PRJ-059).**
  * An XLSX template is filled at `#H#` (the header row) and `###` (the data rows) by the labeling template filler,
    generalised to take its markers.
  * The columns are fitted, and the template's other cells, styles and macros are kept.
  * The per-column format table (`#RO#`, `#RW#`, `#ID#`, …) is not read: all data cells take the `###` cell's
    format.
* **Round trip (PRJ-058, PRJ-065).** "Edit in external application and reload" writes a temporary file and starts
  the scheme's application on it, or the system's handler when the scheme names none.
  * With an application of its own, the process is watched. When it ends, the user is asked whether to import,
    unless `ImmediateImport` is 1.
  * The system handler cannot be watched. The dialog stays open and offers Import when the user says the editing
    is done.
* **Actions (AUTO-046, API-033).**
  * Exports: `ExternalEditExport`, `ExportPagesForEdit`, `ExportFunctionsForEdit`, `ExportConnectionsForEdit` and
    `ExportPartsForEdit`, with `ProjectName`, `CompleteProject`, `ConfigScheme`, `Language`, `Destination`,
    `ExecutionMode` and `ImmediateImport`.
  * Imports: `ExternalEditImport` (`ProjectLink`, `DataConfigurationFile`) and `ImportPartsFromEdit`
    (`IMPORTMODE`, `IDENTIFYBYNAMEINSTEADOFID`).
  * A project that is not open is opened and closed again (`resolve_project`).

## Consequences

* A file exported by one project imports into another only for new rows: keys carry UUIDs.
* The spreadsheet's named import range (PRJ-062, PRJ-063) is not needed: every row with a key is imported, so
  rows added below the data need no range to be widened.
* The XML exchange file is Seized Schematic's own (`<rows>` of `<row key>` with `<value property>`), not another
  program's format.
