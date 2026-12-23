# ADR-0067: Report pages

**Status:** accepted (2026-11-13) · **Spec:** RPT-015, RPT-016, RPT-018…020, RPT-022, RPT-023, RPT-027, RPT-028,
MD-011, PAGE-005 · **Builds on:** ADR-0065 (part references), ADR-0066 (forms and the fill engine)

## Context

A report is project data put on pages through a form: the parts list, the terminal diagram, the table of contents.
Generation has to:
* split the data into *report blocks* by the report type's page sorting (the whole project, or per structure
  identifier, RPT-018);
* name the block's pages from a start page, by the subpage rules (RPT-019, RPT-020);
* fill the form (ADR-0066);
* keep enough to update, delete or freeze the block later (RPT-022).

Reports must be real pages: printed, exported to PDF and navigated like any other.

## Decision

* **A report block is an object** of class `report_block` under the project root. It holds:
  * the report type (its form type key);
  * the form, and whether updates use that form rather than the settings' (RPT-028);
  * the block key: the structure identifier values it covers, empty for a total block;
  * the start page and its structure;
  * creator and date.

  Its pages are ordinary pages of type Report whose `report_block` property names the block. Updating deletes the
  block's pages and makes them again at the same start; deleting removes block and pages.
* **Generated content is ordinary page content.** The form's graphics become graphical elements, its placeholder and
  special texts become free texts, all flagged `report_generated`. Printing, PDF, find and the graphical preview
  need nothing new. Users edit reports by updating them, not by editing the texts (the flag makes them read-only to
  editing commands, as in RPT-022).
* **Records come from a resolver per report type** (`report::records`), the only report-type-specific code. The
  parts list resolves every `part_reference` (ADR-0065) to a record of its part (the project's copy), its reference
  and its device, sorted by device tag and row. Later report types (T5.19…T5.25) add resolvers; the blocks, page
  names, filling and storing stay common.
* **The output-to-pages settings** (RPT-020, MD-011) are one project setting per report type: form, page sorting,
  subpage style, blank pages, rounding and the "combine" and "minimum rows" options. They are serialized like the
  other per-type project settings, and a project copy of the chosen form is stored on OK (ADR-0066).
* **Page names** follow RPT-020:
  * the first page of a block takes the start name, or the next free main name when it is taken;
  * with a subpage style the later pages are its subpages (1, 1.1, 1.2), and with "from first page" the first is a
    subpage too;
  * without one, every page takes the next free main name;
  * without a start, a block goes after the last used main name plus the blank pages, rounded up.

## Alternatives considered

* **Report pages drawn from stored filled data, not page objects**: less to store, but every consumer of pages
  (print, PDF, DXF, find, preview, navigator) would need a second path to draw them.
* **Generated texts as special texts bound to the data**: they would update live, but RPT-022 and MD-026 want
  reports updated explicitly, and frozen pages must keep what they showed.

## Consequences

* T5.19 adds filters, sorting and page-break schemes per block; T5.20…T5.25 add report types as resolvers (the overview types: ADR-0077).
  * Implemented as `ReportSettings` on the request: a filter, sorting keys, page-break keys, numbering-restart
    keys and a typed page description. The block keeps them as JSON, so updates apply them again.
  * The filter tests one object merging the record's objects, its own record first, so criteria may name part,
    part reference and device properties alike.
  * Sorting is stable and natural over the keys, read from the first record object that has each one.
  * A change of the page-break value starts a new page in static and dynamic forms.
  * Each filled page knows its header objects and its first and last data names. A page without a typed
    description gets its form's automatic one (MD-038).
  * The numbering-restart keys are stored for the bill of materials' position numbering (T5.26), which applies
    them.
* T5.18's dialogs (Reports tab, Select report, Output to pages) drive `report::generate`, `report::update` and
  `report::delete`, which are pure functions returning changes.
* Templates (T5.21) store blocks' settings and regenerate them in order; the table of contents is generated last.
