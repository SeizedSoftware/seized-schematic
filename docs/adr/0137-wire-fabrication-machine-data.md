# ADR-0137: Wire fabrication machine data

**Status:** accepted (2026-11-20) · **Spec:** RTE-005, RTE-036…039, RTE-041, RPT-045 (T8.21) · **Builds on:** ADR-0122
(wire fabrication), ADR-0005 (schemes)

## Context

Wire fabrication (ADR-0122) lists the routed wires and exports them per machine scheme. Re-exporting is avoided by a
stamp on each routing connection (machine plus hash of the values). Terminations come from connection point patterns
(RTE-004).

T8.21 adds the machines' own data:

* **The legacy termination mapping and the dual-sleeve policy** (RTE-005).
* **Conductor termination processing and machine commands** (RTE-036).
* **Komax termination rows** with their validation (RTE-037).
* **Wire master data per machine** (RTE-038).
* **The labeling texts** (RTE-039) and their format elements (RPT-045).
* **The removal list:** exported wires that were deleted afterwards (RTE-041).

## Decision

### Legacy terminations and dual sleeves

* **Project settings:**
  * a table from connection category to termination;
  * a default termination;
  * the policy *Always use*, *Use when prescribed* (default) or *Never use*.
* **Routing** writes the end's termination from the table when the pattern point names none:
  * the point's category's entry;
  * else the default.
  * The pattern's own termination keeps priority (RTE-004).
* **The wire list** marks an end *dual sleeve* when two or more listed wires share that connection point and the policy
  says so:
  * *Always*: always;
  * *When prescribed*: only when the pattern point's *dual sleeve prescribed* is set;
  * *Never*: never.

### Processing, commands and labels in the scheme

* **A machine scheme gains:**
  * the processing table: termination → single and twin processing (RTE-036);
  * the command table: processing, up to cross-section, command (RTE-036);
  * the Komax termination rows (RTE-037);
  * the wire master data (RTE-038);
  * the labeling (RTE-039).
* Old schemes read with these empty.
* **Commands:**
  * An end's processing is the twin one when the end has a dual sleeve, else the single one.
  * Its command is that of the first command row for the processing whose limit is at or above the wire's
    cross-section (rows by ascending limit).
  * Each exported wire carries its two commands. The machine file writes them after the generic columns.
* **Komax rows are validated:**
  * TerminalKey only for crimp, at most 25 characters;
  * stripping length 0–25 mm;
  * the partial deduction (pull-off) length below the stripping length;
  * compaction 1–15 mm and tinning 1–12 mm, each leaving at least 1 mm below the stripping length;
  * twist only for crimp or tin and at most 2.5 mm².
  * Lengths typed in inch are converted to mm.
* **Wire master data rows** (CadCabel wires, Komax single conductors) fill their colour and cross-section from the
  chosen part's *colour* and *cross-section*. *Update* adds a row for every colour, cross-section and part of the routed
  wires that no row has.
* **Labels:**
  * A label text is a list of format elements: source or target DT, point, designation, colour, cross-section, bundle,
    wire number, routing direction, or literal text (RPT-045).
  * Its preview is the texts joined, cut to the maximum number of characters (default 39).
  * Rittal WT prints source, target and centre texts.
  * Komax prints up to three texts at each end, each at its distance from the end. Each text is rotated 0° or 180° so
    it reads from the end's routing direction, turned over when *invert* is set.

### Export records and the removal list

* **The stamp on the routing connection is replaced by an export record** (a hard-deleted log object under the
  project). It holds the connection, the machine, the hash, the wire's columns and its length, and is written on
  export.
* **Re-export** compares with the record.
* **The removal list** has a line for every record:
  * whose connection is gone, or is no longer a routed wire;
  * or, unless *Only deleted connections* is on, whose wire now differs only in its length.
* It is tab-delimited UTF-16 text with a byte-order mark.

## Consequences

* The machines' native file formats are still not written (ADR-0122). The new data travel as extra columns of the
  machine file.
* Records survive the connection they describe, which the removal list needs. Exporting again overwrites a
  connection's record for that machine.
