# ADR-0140: NC machine exports

**Status:** accepted (2026-11-20), milling paths, fins and records changed by ADR-0251 · **Spec:** MFG-004, MFG-005,
MFG-007…MFG-013 (T8.25) · **Builds on:** ADR-0126
(machining exports), ADR-0125 (outlines and NC records)

## Context

ADR-0126 builds one machine-independent machining list per run and leaves *drill exceptions, tool tables and
protection rules* as shared stages between the list and the writers.

T8.25 adds the stages and three machine families:

* **Perforex BC / Secarex:** milling and drilling of housings and flat parts, and cutting length-variable items to
  length.
* **Perforex LC:** laser cutting.
* **Steinhauer ModCenter:** CNC files.

The machine vendors' file formats are not public. There is no machine or reference file to check output against.

## Decision

### The stages (shared, in order)

1. **Drill exceptions (MFG-004).** Every scheme, NC-DXF and drilling template included, has a table of rules.
   * A rule matches a drill type, a subtype (rectangles), its dimensions (0 matches any) and an outline name.
   * It replaces the match with another cut-out, or with an *NC program replacement*: a named machine sub-program run
     at the cut-out's position.
   * Each replaced cut-out counts as an *alternative export* in the summary.
   * The DXF and template writers cannot draw a sub-program, so a program-replaced cut-out is listed as not exported
     there.
2. **Tool resolution (MFG-008, MFG-009).** NC machine schemes have a tool table and tool-selection rules.
   * **The tool table:** the number, drill type (drill, thread cutter, milling cutter), whole-number diameter, Z high,
     two negative Z lows, pilot drill and materials. *Active* applies to milling cutters only.
   * **Drill holes:**
     * a drill of the exact diameter;
     * else, above the *mill larger holes* limit, a milled round cut-out;
     * else the next smaller or larger drill, as chosen.
   * **Threads:** a thread cutter of the diameter. Else one of two choices:
     * the core hole only (DIN 13-1), drilled as a drill hole;
     * the next smaller or larger cutter.
   * **Milled cut-outs** use the active milling cutter of the smallest diameter.
   * Every substitution counts as an alternative export. A cut-out without a usable tool is listed as not exported, with
     its reason.
3. **Protection rules (MFG-005), BC/Secarex and Steinhauer.** Let *c* be the larger of the cutter diameter and the pilot
   drill diameter.
   * A slot needs a height of at least c + 0.2 mm.
   * A rectangle's shorter side needs at least c + 2 mm.
   * A hexagon's or octagon's edge needs at least c + 2 mm.
   * A rounding or chamfer smaller than the cutter radius is dropped: the corner is milled square.
   * A refused cut-out is listed as not exported, with its reason.
4. **Fins (MFG-010)**, on milled rectangles whose shorter side is at least 20 mm.
   * Per side, 1, 2 or 3 fins above the three length thresholds (defaults 100, 250 and 500 mm).
   * One fin fewer when a chamfered or rounded side's straight length is shorter than the fin width plus twice *c*.
   * Fins are placed evenly along the side.

### Schemes

* **The three families are new export kinds:** `perforex_bc`, `perforex_lc` and `steinhauer`, each a serialized scheme
  like ADR-0126's.
* **Perforex BC / Secarex (MFG-007, MFG-011):**
  * the format (DOS, Windows up to 1.9x, Windows from 1.9x);
  * the outline prefix (`BC_`);
  * the extent (Perforex, Secarex, or both).
    * Perforex covers the surface fields.
    * Secarex covers length-variable items, as cut lengths only, without hole coordinates.
  * the material table: up to 10 numbers in the *from 1.9x* format, else 3. The defaults are steel, stainless steel and
    aluminium.
  * tools, tool selection, fins, drill exceptions.
  * the field description:
    * each machine-software field is generated automatically or from properties;
    * values are cut to the field's length for the format, and each cut is reported.
* **Perforex LC (MFG-012):**
  * the same, with the prefix `LC_`;
  * thread cutters only, and no drill-hole fallback;
  * laser fins (width 0.1 mm and height 2 mm by default);
  * the start-hole distance (default 1.5 mm).
    * Each cut contour's pierce point lies that far inside the contour, from the middle of its first straight edge.
* **Steinhauer (MFG-013):**
  * CNC numbers with a decimal point or a decimal comma;
  * file names numbered, by item designation, or from properties, with the extension `.CNC`;
  * tools, tool selection, fins, drill exceptions.
  * Program replacements are written as sub-program calls.

### Writers

* **One file per field, in `seized-io`.** These are plain text in our own documented layout. They name every value the
  spec asks for:
  * header fields;
  * material;
  * tools by number;
  * drill and thread positions;
  * milled contours as polylines with bulges, with their fins and pierce points;
  * sub-program calls.
* **The layout is not verified against the machine software.** A post-processor or a corrected writer is expected once
  a real machine file is available. KNOWN-GAPS records this.
* **Steinhauer** is written as ISO G-code:
  * G81 drill cycles;
  * G01, G02 and G03 contours;
  * L-calls for program replacements.

## Consequences

* The stages are pure functions on the machining list. They are tested without any writer.
* A writer change for real machine formats leaves the list, the stages and the schemes alone.
