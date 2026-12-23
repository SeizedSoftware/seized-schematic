# ADR-0083: Manufacturing data export and labeling

**Status:** accepted (2026-11-14) · **Spec:** RPT-036 to RPT-044, PART-025 ·
**Builds on:** ADR-0066 (forms and fill engine), ADR-0067 (report records), ADR-0061 (workbooks), ADR-0005 (schemes)

## Context

Label printers and external reports need the project's data as files: one label per terminal, wire or device, a
parts list for purchasing. A scheme describes such a file (RPT-036). Its report type is the same as a form type,
and its data is the same data a report of that type outputs.

## Decision

* **The report's records, not a second query.**
  * `labeling::records` asks `report::records` for the scheme's report type, with the scheme's parts settings over
    the project's (RPT-043). The scheme's settings rule:
    * break-up of assemblies and modules, up to a level;
    * combining a device's parts;
    * the part categories.
  * A property element is a block format evaluated on the object of one of the form type's data elements, the
    same as a form placeholder.
    * Index 0 joins every object of the element with the element's separator: the parent, for example all
      terminal parts of a strip.
    * Indices 1 to 10 address one object.
  * Formatting: length unlimited, limited or fixed (optionally right-aligned), and line breaks kept or blanked
    (RPT-039).
* **Calculations have their own expression.**
  * The block format's calculation has no parentheses, and RPT-040 needs them. A calculation element therefore
    holds a small expression (`labeling::Expr`):
    * property keys, with `:slot`;
    * numbers;
    * `+ - * /` with the usual precedence, unary minus and parentheses.
  * Its result is rounded to the decimal places. Too few digits are padded with the filler character; *variable*
    never pads. A minimum number of digits before the point is filled with the filler (4 and "0" give 0001).
* **A pure engine.** `labeling::run` turns records into pages of header, label rows and footer tokens.
  * A token is a value (a property or calculation, one cell in a spreadsheet), a literal (a separator) or a break.
  * Pages break when the rows per page are full, after every row for *page break*, and when the device tag
    changes for *page break at DT change* (RPT-037).
  * Header and footer show on the first and last page, or on all pages. They take their values from the page's
    first record.
  * Repetitions per label and of the whole output, and an output in each displayed language, are run options
    (RPT-044).
  * The output functions:
    * `to_text` puts adjacent labels side by side with the scheme's separator and separates pages with a form
      feed;
    * `cells` gives a value per cell, the labels side by side (RPT-038: label 1's properties, then label 2's);
    * `to_xml` names every value.
  * Text is written in the assignment lists' character sets (PLC-061); umlauts can be transliterated.
* **Schemes are user schemes** of the group `labeling.schemes`, holding the scheme as JSON.
  * Four schemes ship read-only: device tags, terminal labels, wire labels and a parts list.
  * *New* fixes the report type for good (RPT-036).
* **The run scope** is the page navigator's selection: records with an object on a selected page, or every record
  when no page is selected (RPT-044).
* **Workbooks** have one sheet per page, named after the page's device tag (RPT-042). `list_file::write_xlsx` now
  writes any number of named sheets; the assignment list and the bill of materials use the same function.
* **Templates** (`seized_io::workbook_template`) are edited in place, without an office suite (SYS-008).
  * Every part of the template the export does not touch is kept as it is: styles, drawings, printer settings
    and the macros of an XLSM.
  * The cells holding `#header`, `#label` and `#footer` are where those groups start. Each marker a used group
    needs must appear exactly once.
  * Values go left to right from the marker, label rows downwards. A footer below the labels moves down with
    them, and each written cell keeps the style the template gave it, else the marker's.
  * Written columns are fitted to their widest value.
  * The sheet named after the output language is filled, else the dialog language's, the alternative language's,
    or the first sheet. The other language sheets stay as they were.
  * At a device-tag page break each page fills a copy of that sheet, named after the tag. The stale calculation
    chain is dropped.

## Consequences

* The *action* element is kept and output as nothing. It is the hook for a customer extension (RPT-037), and
  scripting comes with Phase 6.
* The scope is the pages the page navigator selects (`AppState::selection`). Functions selected in other
  navigators do not narrow it.
