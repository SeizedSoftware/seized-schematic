# ADR-0077: Overview reports

**Status:** accepted (2026-11-14) · **Spec:** RPT-016, MD-043, FDEF-055, PART-025, DEV-060, CAB-032, PAGE-005, PAGE-006, PAGE-024, RPT-020 ·
**Builds on:**
ADR-0031 (block formats), ADR-0066 (forms), ADR-0067 (report pages)

## Context

ADR-0067 made report generation generic: one resolver per report type (`report::records`) turns the project into
records, and everything else (blocks, filling, page names, updates) is shared. Only the parts list had a resolver.
T5.20 adds the overview report types.

The summarized parts list also needs packaging units (MD-043). The spec builds them as a calculated placeholder:
the total amount divided by the packaging quantity, plus 0.4999, with no decimals. Block formats could only join
texts.

## Decision

* **One resolver per overview type**, in `report.rs`, each a plain function from the project to records:
  * *Table of contents*: every page in page order, its record the page, with the project. It is generated after
    the other types when all reports are generated (RPT-020), so it lists their pages.
  * *Summarized parts list*: the parts list's records sorted by part number, grouped by it. The form adds them up
    into one line per part by combining in a line and adding up the quantity (MD-051). Summing in the resolver
    would duplicate the fill engine's combining and lose the form's choice of what to merge.
  * *Manufacturer/supplier list*: each short name the project's parts name as manufacturer or supplier, its record
    the first part naming it and its address the project's copy when there is one.
  * *Device tag list*: one record per device, its main function (else its first), with its part references and
    their parts as indexed elements. The device tag list's cross-references and marker stay with T5.21.
  * *Symbol overview*: each symbol of the project's libraries, by library then number.
  * *Forms documentation*: each form the project keeps a copy of, by name.
  * *Plot frame documentation*: each plot frame the project keeps a copy of, by name. The project options
    overview of FDEF-055 has no resolver: project options do not exist yet.
  * *Assembly/module overview*: for each part reference to an assembly or module, one record per position. The
    position row is the record, its part the part, and the assembly and its reference the header objects.

  `report::RESOLVED_TYPES` lists them, the table of contents last; the Reports dialog offers exactly these.
  `records` takes the derived context, since the table of contents needs the page order.
* **Break-up of assemblies and modules (PART-025).** The parts list and the summarized parts list replace an
  assembly or module by its positions' parts, to the level the layers give:
  * the part's own key (parts list or summarized parts list) wins; "from settings" takes the project's setting
    *Break up in (summarized) parts list up to level* (0 keeps it whole). Report templates add their layer in
    T5.25;
  * a broken-up line's record is the position row, so the form reads its quantity and item number. Multiplying
    by the reference's quantity is a calculated placeholder, as for packaging units;
  * a position whose part the project lacks is left out, as a reference whose part it lacks has no part.
  * Supplemental parts ([ext], PART-026) do not exist, so the "include supplemental parts" keys have nothing to
    act on yet.
* **Parts by position (DEV-060).** The device tag list carries a device's part references and parts as indexed
  elements. A record may give an element's objects positions (`Record::positions`): index n is then the object at
  position n, and nothing where none has it. With the project setting *Output parts according to position* the
  device tag list uses the references' positions, so a part the project lacks leaves its index empty instead of
  moving the following parts up.
* **The project's part settings travel with the request** (`report::PartOutput` on `Request` and `Stamp`), as the
  identical-text character does, so `records` stays a function of the project and its arguments.
* **Cable-related parts (CAB-032)** are a choice of each part report, kept in its settings like its filter: cable
  and shield parts, the cable project parts of the length summation, parts of connections outside cables and
  parts of cables' connections. Project settings give a new report its defaults; a block made before has all.
  Restricting cables by their number of connections stays with T5.23 (RPT-021).
* **Page counting (PAGE-006, PAGE-024).** *Number of pages / Page names per property* groups the pages by the
  project's counting property (its key, empty values forming a group of their own) and writes the catalogue's
  three page properties in page order: the group's size, its page names and the page's counter. Only differences
  are written, so running it twice changes nothing. It is a command for custom ribbon groups, as the spec says,
  and runs before a table of contents is generated when the project setting says so.
* **Padded page names (PAGE-005)** apply in reports only: the derived context of report generation
  (`Context::for_reports`) pads `page_name` and the full page name's page to the project's minimum length. The
  main page is padded and the subpage kept (`5.a` → `005.a`). The editor and the pages keep their names.
* **The partial-output form (RPT-020)** is an output setting of the table of contents and the cable overview.
  A block of one structure scope (a sub-output) uses it, the total block the main form. An update finds the same
  form from the block's stored scope, unless the block keeps a deviating form of its own (RPT-028).
* **Title pages** are a page type of their own (graphical and interactive, listed first when the navigator shows
  page types, PAGE-007). The catalogue has no title page form type, so a title page is drawn, its project data
  coming from its plot frame and placed texts.
* **Calculated block formats (MD-043).** A format may hold numbers and the operators `+ - * /`.
  * A format holding an operator is calculated: its properties and numbers are operands, its separators are left
    out. Times and divide bind before plus and minus; there are no brackets, as in the spec's formula editor.
  * A property operand reads as the number at its start ("12 m" is 12, "2,5" is 2.5); an empty property is 0.
  * A malformed calculation gives an empty value instead of a guess: operands and operators out of turn, a
    property that is not a number, a division by zero.
  * The result is written with the format's decimals, rounded half away from zero, and with trailing zeros
    dropped when "variable decimals" is on. The default (two variable decimals) is not stored.
  * The format editor offers Number and the four operators beside Separator, and the decimals when the format
    calculates.

## Alternatives considered

* **A separate formula property per placeholder:** forms, block properties and device tag formats all use block
  formats, and MD-043 builds the formula "in the property format dialog". A second expression model would split
  the editor. Rejected.
* **Summing in the summarized parts list's resolver:** see above. Rejected.

## Consequences

* The device tag list's cross-references and marker are T5.21; report templates add their break-up layer in T5.25.
