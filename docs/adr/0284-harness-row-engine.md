# ADR-0284: One row engine for harness reports and drawing tables

**Status:** accepted (2026-12-23) · **Spec:** HDOC-019, HDOC-023, HDOC-025 to HDOC-028, HDOC-034, HDOC-052 to HDOC-057
(T14.24) · **Changes:** ADR-0159, ADR-0163

## Context

A report and a table on a drawing answer the same question, "which wires, parts and protections, with which values".
They were two programs: each table kind had its fixed columns, the reports had others, and a keyword known to one was
unknown to the other. Filters existed for tables only, sorting for neither, and the choice of an electrical configuration
changed no drawing and no report.

## Decision

* **Entries, then cells.** `harness_report_types` lists the entries of a report type: what a row is about. One function
  in `harness_report_cells` computes a cell from an entry and a keyword. Reports, drawing tables, balloons and the
  external processing files all use both. A table adds only what needs the drawing: item numbers and raster cells.
* **Shown columns carry their sorting.** Columns are stored as `key`, `key:asc` or `key:desc`. The order of the columns
  is the order of the sort keys. Numbers sort as numbers, with or without a unit, other texts naturally (`W2` before
  `W10`).
* **One filter** (`table_filter`), a tree of conditions that reads and writes as text. It works on the visible
  columns. Totals add up what is shown.
* **A table has settings of its own, or none.** Without its own it follows the display configuration and changes with
  it; the first edit gives it a copy. Settings are stored as one JSON text, so a new option needs no new property.
* **The electrical configuration belongs to the drawing or the report.** Its sources are filtered by it before
  anything is drawn, listed, compared or hashed.
* **Balloons are bound to their part by an offset.** Update finds the part again and keeps the offset, so a moved
  balloon stays where it was put, relative to its part.

## Consequences

* A new keyword appears in every report type, table and export at once, and in `docs/report-keywords.md`.
* Drawings with an electrical configuration show less than before at their next update. This is what was asked of them.
* The spec says "without pins" and "without wires" for two table options and leaves open which is which. They are named
  by what they show: "Show pins without wires" and "Show wires without pins".
