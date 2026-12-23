# ADR-0283: One drawing pipeline for nailboards and cable drawings

**Status:** accepted (2026-12-23) · **Spec:** HDOC-001, HDOC-008, HDOC-011 to HDOC-018, HDOC-031, HDOC-032, HDOC-046
(T14.24) · **Changes:** ADR-0158, ADR-0167

## Context

A nailboard was drawn by one module and a cable drawing by another. The cable drawing had no branches, no marks and no
symbols, and most settings of a display configuration reached neither. Two drawings of the same harness with the same
settings needed every kind of object written twice.

## Decision

* **A drawing is a layout, then a drawing of it.** `harness_drawing_layout` holds the graph: points, segments, wire
  ends and the parts of the harness on them. A nailboard gets its positions by flattening the harness, a cable drawing
  by placing its units in rows. `harness_drawing::update` draws either from the layout and the display configuration,
  and so do dimensions, tables, the raster and the segment edits.
* **Marks and user points are nodes of the graph.** Labels, ties, clips, splices and points added on the drawing lie
  on a segment and split it. Every length is the way through the graph, so it can be measured between any two of them.
* **A cable drawing shows a connector once for each path that ends at it.** Its rows stay straight and no length runs
  through a connector. A nailboard shows each connector once, where it is.
* **One schema of settings** (`harness_display_schema`): each entry has its kind of object, its default, the switch it
  depends on, and the drawings it applies to. The window, the import and the drawing read the same entry, and a test
  sets every entry and fails when the drawing does not change.
* **Applying a configuration draws again.** Nothing is recoloured in place, so an applied drawing and an updated one
  cannot differ. What the user excepted keeps its look in both.

## Consequences

* An existing cable drawing gets the new layout at its next update.
* A new kind of object is added in one place and appears in both drawings.
* Lengths in loops do not count towards a cable drawing's dimensions, as the specification asks.
