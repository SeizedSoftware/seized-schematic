# ADR-0061: The assignment list

**Status:** accepted (2026-11-13) · **Spec:** PLC-020, PLC-027, PLC-029…033, PLC-061, PLC-063 · **Builds on:** ADR-0040 (the PLC
model), ADR-0060 (PLC addressing)

## Context

The assignment list (PLC-029) shows every PLC address of a CPU. That includes:
* addresses used by PLC points;
* *free* addresses not on any point: added in the list, returned from a point (PLC-027), or imported.

The list edits addresses, data types, symbolic addresses and function texts. It reassigns selected addresses
(PLC-020) and exports which card occupies which byte of a CPU (PLC-033). Points can return their address to the
list and take a free one from it (PLC-027).

## Decision

* **Used rows are derived** (`plc_list::rows`). There is one row per addressed active I/O point and its
  counterparts (ADR-0040 identity). It shows:
  * CPU and address;
  * data type;
  * the automatic symbolic address and automatic function text;
  * the card's DT and plug:designation;
  * the direction;
  * the deletion mark.
* **Free rows are objects** of class `plc_free_address` under the project.
  * They carry the CPU's full name and a PLC point's address data under the same keys: address, data type,
    symbolic address and its group, function text, signal range, deletion mark.
  * The property registry mirrors those definitions from functions.
* Rows sort by CPU, then by address, naturally; free rows without an address come last.
* **Editing** (`apply_edit`) writes only the fields that changed:
  * to every point of a used row: the symbolic address and function text as their manual values (overriding the
    automatic ones), the data type, group and deletion mark;
  * or to the free entry.
  * The dialog shows changed values in yellow, with the old value on hover.
  * *Add row* inserts a free row of the CPU shown; a symbolic address needs a data type.
  * *Delete row* deletes free rows only. Used rows stay; they can be marked for deletion.
* **Reassign** (PLC-020):
  * It works on the selected rows of one CPU, in list order.
  * It uses the format and increments of an addressing type chosen from the CPU's scheme.
  * It starts from a typed address, with or without identifier.
  * No configuration values are used, because the list has no card data.
  * The new addresses go to all points of each row and to free entries.
* **Return and use** (PLC-027), from a PLC point's fields:
  * *Return address* removes the address, manual symbolic address and manual function text from the point and its
    counterparts. It adds a free row with the address and the automatic texts.
  * *Use free address* gives the point and its counterparts a free row's address, symbolic address, function text,
    data type and signal range, and deletes the free row. A supply point takes the texts only where it has them.
* **Address space** (PLC-033):
  * Per CPU, the cards with start address and data length occupy `start .. start + ⌈length / 8⌉` bytes per
    direction. The outputs of a mixed card use its second start address.
  * One line per byte, from the first to the last occupied: byte, input card DT, output card DT.
  * Written as CSV (`;`) for a `.csv` file name, else tab-separated text.
* **The dialog** opens from *Project data > PLC > Assignment list…*:
  * a CPU filter;
  * the table: CPU, DT, connection point, direction, then the editable address, data type, symbolic address,
    group and function text;
  * Add row, Delete row, Mark for deletion;
  * reassign: addressing type, start, Address;
  * the address space export, enabled once the list is filtered to one CPU;
  * OK writes all edits as one step.

* **Blockwise use** (PLC-027, *Use addresses…*):
  * *To* holds the selected points in graphical order.
  * *From* holds the addresses ticked in the Select list: free ones first, by CPU, then used ones.
  * OK gives each point its address, pair by pair, in one step.
* **List formats** (PLC-061, PLC-063) are a scheme's *Format of assignment list* (`plc_list_format::ListFormat`):
  * the character set (ANSI as Windows-1252, ASCII as code page 852, Unicode as UTF-8);
  * umlauts allowed, or written as ae, oe, ue, ss;
  * the XLSX header row, file name, and header and footer text;
  * the row elements: address, function text, symbolic address (manual else determined), determined symbolic
    address, group, data type, separator and ignored text;
  * the address elements: identifier, byte, bit, separator. Empty means the address as the project writes it.
  * Each value has a length mode: infinitely variable, limited, or fixed with right alignment.
  * A variable or limited value must be followed by a separator unless it ends the row; the scheme is refused
    otherwise.
* **Writing a list** (PLC-031):
  * One CPU's rows: its points and free addresses, whatever the dialog shows.
  * A `.xlsx` file name writes a one-sheet workbook of text cells. With the header option, the element names
    form the first row.
  * Anything else writes text: the header, a line per row with values and separators, the footer, encoded in the
    character set.
* **Function texts** (PLC-032):
  * Split at line breaks into parts, in each language, part-major and language-minor, over the function text
    elements.
  * Surplus parts join the last field with spaces. A part too long for a limited or fixed field goes on in the
    next one. An empty translation exports the shown text.
  * The languages are the displayed ones, so the project language until translation settings come (Phase 6).
* **Reading a list** (PLC-030):
  * Text lines are split by the format, skipping header and footer lines; XLSX cells are read by column, skipping
    the header row.
  * Addresses are read back through the address elements. Function text parts are joined with line breaks.
  * Rows synchronise into the CPU, matched by address (blanks ignored) or by symbolic address. A match overwrites
    the existing row's data through the same edit path; other rows become free addresses.
  * Without *all identifiers*, only addresses in the scheme's formats are taken. *Keep line breaks* keeps function
    texts that differ only by line breaks and blanks.
* **XLSX** (`seized_io::list_file`) is written as a ZIP of stored entries with inline strings, and read from stored
  or deflated entries (flate2, already in the build), with shared and inline strings.

## Alternatives considered

* *Free addresses as unplaced PLC points:* they would appear in the PLC navigator, numbering and checks as
  functions, which a free address is not.
* *Storing the list as a table:* used addresses live on the points. A second copy would have to follow every
  change of a point.

## Consequences

* T4.27: filters, configurable columns, copy and paste with spreadsheets, sorting by column. Writing function text
  edits back to the path text a point took them from; for now they become the point's own.
* Phase 5: *Generate with device* (parts). Phase 6: translation settings, which give the displayed languages a
  list exports and imports; the import preview with yellow shading.
* Importing into a new CPU is importing into the CPU name typed in the dialog's filter: a CPU box of that name
  appears when one is drawn. The dialog for configuration project, station and CPU with prior values comes with
  T4.27.
