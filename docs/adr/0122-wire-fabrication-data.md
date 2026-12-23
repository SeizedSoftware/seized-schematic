# ADR-0122: Wire fabrication data

**Status:** accepted (2026-11-20) · **Spec:** RTE-033, RTE-034, RTE-035, RTE-040, API-052, AUTO-035~ (T8.10) · **Builds
on:** ADR-0005 (schemes), ADR-0121 (3D routing), T8.9 (terminations)

## Context

Routed 3D connections carry everything a wire fabrication machine needs:

* the colour and cross-section;
* both ends' device tags and connection points;
* the length;
* the terminations;
* the track.

The spec lists one generic *wires parts list* and five machines (Rittal WT, Steinhauer PWA, CadCabel, Metzner
Triathlon, Komax Zeta). Each machine is configured by company schemes with its own limits and tabs (RTE-034, RTE-035,
RTE-040).

An export must not repeat wires that were already made unless asked to (RTE-034). The same export is driven from
the dialog, the `exportProductionWiring` action and the production data API (API-052).

## Decision

### The wire list

* **Derived from the routed connections; never stored.**
  * A wire is a routed 3D connection (ADR-0121) with a track.
  * Its columns are those of RTE-033: colour, cross-section, source and target device tag with connection point,
    length, terminations, routing directions, bundle, connection designation and track.
* **Order:**
  * Wires are numbered consecutively in the list's order.
  * The list is sorted textually by bundle, then by source and target, so the same project always gives the same
    list.

### Machines and schemes

* **One `Machine` enum with six members:** the generic list and the five machines.
* **Each machine owns:**
  * its default limits (RTE-040's table);
  * its file naming, either free or fixed by the manufacturer;
  * which tabs its scheme shows.
* **Schemes:**
  * Each machine is configured by scheme sets of group `wire_fabrication.<machine>` (ADR-0005), stored as company
    schemes.
  * The shipped scheme is named after the manufacturer.
  * A scheme holds the file path and name, the character set (generic list only), the limits, the routing direction
    texts, and Komax's subdirectory rule.

### Limits

Limits are applied in the export and never written back to the project:

* a wire shorter than the minimum is output at the minimum;
* a wire beyond the maximum length or cross-section, or a bundle above its wire count or total cross-section, is not
  exported, and the reason is reported.

### Export state

* The routed connection records what was exported: the machine, plus a hash of the exported values.
* **Without re-export, a wire whose hash is unchanged is skipped.** A wire whose data changed counts as new.
* **With re-export, every wire is output again.**
* Deleted connections have no routed connection, so they are never exported.

### Writers

* **They live in `seized-io`, behind one function per output:** the rows go in, the files to write come out.
* **The generic list:**
  * a tab-separated text file with a header row;
  * written in the scheme's character set: ANSI (Windows-1252), ASCII (unrepresentable characters replaced) or
    Unicode (UTF-16LE with BOM).
* **The five machines:**
  * they get the same columns, written semicolon-separated in UTF-8, under each machine's file name;
  * the machines' native formats are not given by the spec, and WT needs a template made in its own software, so no
    native format is produced;
  * KNOWN-GAPS records this until manufacturer format documents are available.
* **Komax "From properties" subdirectories:** a sequence of elements, each a property of the layout space or the
  project, a free text, or a directory separator. Evaluating it gives a relative path that may contain nested folders.

### One export function

The dialog, the action and the API all call the same core function:

* inputs: the scheme, the connections (all or selected), and the re-export flag;
* outputs: the rows, the not-exported list with reasons, and the export-state changes.

The app writes the files and commits the state.

## Consequences

* The wire list and the limits are unit-tested without files.
* The writers are tested on bytes.
* Adding a native machine format later replaces only its writer.
