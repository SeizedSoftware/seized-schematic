# ADR-0130: Device and routing-connection list import

**Status:** accepted (2026-11-20) · **Spec:** MFG-034, MFG-035 (T8.13) · **Builds on:** ADR-0111 (harness exchange and
its synchronisation), ADR-0113 (pre-planning import), ADR-0065 (project parts store)

## Context

Panel builders receive device lists and wiring lists as spreadsheets or delimited text. MFG-034 imports them:

* devices become unplaced functions, given a function definition by their part's main template or by a mapped
  definition;
* connections become unrouted connections when both ends exist.

MFG-035 shows a synchronisation first:

* statuses New, Identical, Changed, Additional (only in the project) and Invalid (connections only);
* an action per row.

The harness exchange (ADR-0111) already does this for its own file: it compares functions by full DT and
connections by their ends, creates unplaced functions with `function::create` and connections with
`unplaced::new_object`, and applies the rows' actions. Its "deleted" rows are limited to the file's harnesses.
Reading delimited text and spreadsheets, and the field assignment idea of column to property, exist for the
pre-planning import (ADR-0113).

## Decision

* **A list becomes a harness exchange `File`.**
  * A field assignment scheme maps each column (by header, or by 1-based number without headers) to a property key
    or to one of the import's own fields:
    * full DT, part number, order number, type designation, function definition;
    * for connections: source DT and point, target DT and point.
  * Each data row becomes one file function or connection. Other mapped keys become its properties.
* **The synchronisation is the harness exchange's, with a scope** (`Scope::Devices`, `Scope::Connections`).
  * Project items the list lacks are reported as Additional (`Status::Deleted`): every function with a DT for a
    device list, every connection for a wiring list.
  * Properties are compared for every key the list carries that the class defines.
  * Part numbers are compared on top: a function whose part rows lack the list's part is Changed.
* **Parts are looked up in the open parts database:**
  * by part number;
  * failing that, by order number, then by type designation (MFG-034's alternative matching).
  * A part found is copied into the project's store and referenced by the function.
  * A new function takes the mapped definition, or else its part's main template's.
  * A row with neither is refused with its DT named.
* **Schemes are project settings, one list per kind.** A predefined "Default" scheme maps the columns "Device tag"
  and "Part number" (devices), and "Source", "Source point", "Target", "Target point" (connections).
* **Connections created take the default connection definition of `unplaced::new_object`.**

## Consequences

* The device import, the wiring import and the harness exchange share one comparison and one apply. A fix in
  either serves both.
* Functions are keyed by full DT. A device list naming several terminals of one strip by terminal designation
  (MFG-034) needs the designation in the DT. Levels, main/auxiliary terminals and the paragraph-separated point
  designations are not read; KNOWN-GAPS records this.
