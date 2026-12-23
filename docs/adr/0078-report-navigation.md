# ADR-0078: Report navigation and global editing

**Status:** accepted (2026-11-14) · **Spec:** EDT-010, EDT-011, EDT-015, EDT-018, EDT-036, EDT-038, EDT-061, PAGE-043,
PAGE-047 · **Builds on:** ADR-0048 (cross-references), ADR-0067 (report pages), ADR-0077 (overview reports)

## Context

Report pages (ADR-0067) were plain generated graphics: a text on a parts list did not know which part or device it
came from. T5.21 needs that link both ways:
* jumps from report entries to their objects, in the editor (EDT-038) and in PDF (PAGE-043);
* Go to lists holding report entries (EDT-036);
* main functions referring to their device tag list entries (EDT-010);
* editing the source object from its entry (EDT-061).

## Decision

* **A generated text remembers its source.** The fill engine keeps, per row and placeholder, the object the
  placeholder read (`form_fill::Placed::source`; a combined row keeps its first record's). Report generation
  stores it on the text as `report_source` (the object's id). `report::source_of` and `report::entries_of` read
  the link either way.
  * Special texts and sums read no single object and have no source.
  * The link is by id, so it goes stale only until the next update, which makes the texts anew.
* **Navigation follows the link.**
  * The counterpiece of a report entry is its source (EDT-038), so Go to (counterpiece) jumps from a report to
    the object.
  * A function's Go to list includes the report entries read from its device's functions (EDT-036). Starting
    from an entry starts from its source.
  * Go to (part assemblies) lists the report entries read from the device's parts.
  * PDF: an entry links to its source's place, a table of contents entry to its page's top (PAGE-043). The
    three-way jump sequence includes report entries, since it is the Go to list.
* **Device tag list references (EDT-010, EDT-011)** are part of a main function's cross-reference, after its
  other references:
  * only with the display matrix's *… to device tag list* on for the function's page type, and for main functions whose display is
    "always", as the spec says;
  * with *Auxiliary functions to device tag list*, the device's auxiliary functions refer to the main function's
    entries too;
  * each reference is the entry's location with the project's *device tag list marker*, one per report page.
  * The reverse reference is a new derived function property, *Placement* (`cross_reference_placement`): the
    function's own location. A device tag list form shows it to point back to the schematic.
* **Global editing (EDT-061)** is a user setting, on by default. A double-click on a report entry opens its
  source instead of the placeholder text:
  * a page's properties;
  * a function's or connection's global properties;
  * a part: the parts editor, found by its number.

  Other sources (forms, plot frames, symbols) open the placeholder text, as the spec excludes them. The entry's
  report block is updated once the dialog (or parts editor) closes. Its open pages open again by name, since an
  update makes the pages anew.

## Alternatives considered

* **Keeping report pages and patching edited rows in place:** updates already regenerate a block whole (ADR-0067).
  A second, row-level path would have to repeat sorting, combining and page breaks. Rejected.
* **A separate cross-reference property for device tag list references:** EDT-010 shows them "at main functions"
  with the other references, behind the per-type prefix. Rejected.

## Consequences

* Reports from another project (EDT-038) do not exist; source projects are T5.35.
* Device pages and the device tree in PDF are `[ext]` (PAGE-044); jumps to them do not exist.
* Auto-updating reports when a page opens (EDT-061's user setting) is left out: updates replace the pages, so
  opening a page would close and reopen it. The block updates after a global edit, and manually.
