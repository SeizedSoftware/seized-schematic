# ADR-0141: Bending tables, unfolds and bending exports

**Status:** accepted (2026-11-20) · **Spec:** MFG-028…MFG-033, MFG-047 (T8.27) · **Builds on:** ADR-0127 (copper
busbars), ADR-0126 (machining exports), ADR-0124 (model views), ADR-0136 (pipings)

## Context

ADR-0127's unfolded length is the neutral-axis length. Workshops correct each bend with measured values from bending
tables per thickness, radius and angle (MFG-028). The corrected length, each bend's radius and its status belong to
the placed rail (MFG-029). The unfold drawing is the bending basis (MFG-030), and bundles join mounting lists (MFG-031).
Copper items go to bending and punching machines as XML and as DXF (MFG-032, MFG-033), and freely routed pipes go to
pipe-bending software (MFG-047).

## Decision

### Bending tables (MFG-028)

* **The bending tables are one company setting**, a serialized set of tables. Each table belongs to one material
  thickness and is a grid:
  * columns are bending radii;
  * rows are bending angles;
  * each cell is a correction in mm.
* **The shipped set** holds a 10 mm table with radius 1 mm, one angle and a correction of 0.
* **Lookup:**
  * the thickness and the radius must match exactly;
  * the angle is the next table angle at or above the bend's.
* **The rail's material thickness is its depth (thickness).** It is the same for flat and edgewise bending.

### Lengths and bending positions (MFG-029)

* **Each bend may have a radius of its own.** It is stored per bend, and the rail's bending radius is the default.
  Inserting a bend gives it the default.
* **The corrected unfolded length** is ADR-0127's neutral-axis length plus the sum of the bends' corrections.
  * It is stored on the rail with each bend's correction, like a duct's length.
  * It is written whenever the rail is placed or reshaped, and by *Update part placements*.
  * When a bend has no table entry, no length is stored. Each bend's status says what is missing. Once the entry is
    added, the update writes the length.
* **Table changes do not update rails by themselves.** The user runs the update, as the spec says.

### The unfold (MFG-030)

* **An unfold is computed from the stored rail.** Without a stored length there is no unfold, and that is reported.
* **Along x (the unfolded length):**
  * each leg's straight part, its length less its bends' tangents;
  * each bend's arc, the neutral-axis arc plus its correction.
* **The unfold's parts:**
  * the outline: a rectangle of the unfolded length by the rail's width;
  * a bending line at the middle of each arc;
  * two extent lines at the arc's ends;
  * a note per bend: direction (up or down by the turning sign), angle and radius;
  * the cut-outs of the legs (placed and inherited), mapped from leg coordinates to the unfold.
* **A copper unfold view is a model view (ADR-0124) flagged `model_view_copper_unfold`.**
  * Its basic item is a busbar or a copper bundle. A bundle's rails are drawn one above the other.
  * Flags show the drilling pattern, bending lines, extents and notes.
  * It updates, freezes and goes out of date like every model view.
  * Extents are drawn dotted.

### Mounting lists (MFG-031)

* **A copper bundle takes the mounting-list flag.** Its list has one row per rail, by legend item. The bundle is the
  header.

### Exports (MFG-032, MFG-033, MFG-047)

These are part 2 of T8.27: three export kinds of ADR-0126's framework.

* **Copper NC (XML):** one file per rail. It holds:
  * the project, the material (default `Cu`), the dimensions and the unfolded length;
  * the bendings (position, angle, radius, direction);
  * the punchings.
  * The scheme's tool list names the stamping tools by type and size. A cut-out without a matching tool is left out
    and reported.
  * Straight rails, with no bends, are exported for sawing.
* **Copper DXF:** the unfold through the NC-DXF writer. Layers and on/off switches cover the bending lines, extents and
  notes, the rectangle, and the cut-outs.
* **Pipe bending:** one XML file per selected piping run. It holds the pipe's points, its bends (radius, angle) and its
  diameter. The machine's software computes the sawing length and bend data.
* **The XML layouts are ours and documented.** Like ADR-0140's machine files, they are not verified against the
  machine software.

## Consequences

* Unfolds, exports and mounting lists read only stored rail data. A table change shows up after *Update part
  placements*, never silently.

## Amended 2026-12-24 (T14.13)

Unfolds follow ADR-0252: bends in two directions, cut-outs of both sides, an arrow at edgewise bends, item labels and
automatic dimensions. The copper exports also take straight busbars, for sawing: their length and width come from the
upper mounting surface. The name a machine keeps an item under follows its own naming rule. The pipe file has the
diameter and the wall thickness of the pipe's part.
