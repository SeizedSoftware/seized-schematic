# ADR-0012: Dimensions

**Status:** accepted (2026-11-05) · **Spec:** GED-004, GED-061..069 · **Amends:** ADR-0007

## Context
Dimensions (GED-061) measure between picked points: linear (horizontal or vertical), aligned, continued, incremental
and baseline chains, angular and radius. A dimension is one element with a value, dimension lines, terminations and
help lines; it can be moved whole, its value moved alone, its measured points dragged or stretched (the value follows,
GED-066), and its look set per dimension (Dimensioning, Lines and Format tabs, GED-068/069) with project defaults for new
ones (GED-067). The page scale changes the size of its text and terminations, never its value (GED-004).

ADR-0007 stores each element's geometry as one `Shape` and draws, hits, snaps, transforms and stretches through it.

## Decision
* **The geometry of a dimension is a shape.** `Shape::Dimension` holds what was picked: the kind (linear, aligned,
  angular, radius), the chain (single, continued, incremental, baseline), the measured points, the direction of the
  dimension line, its signed offset from the measured points, and the value's moved position if any. Moving, rotating,
  mirroring, scaling and stretching work on those points like on any other shape, so the value always follows the
  geometry (GED-066).
* **`seized-geom` derives the drawing:** for each segment the dimension line (or arc), the help lines, the
  terminations' positions and directions, the measured value (in mm or degrees) and where the value text goes. Hit
  tests, bounds and snapping use these lines.
* **Look is properties, not geometry.** Prefix and suffix, a manual value, unit, precision, suppressed zeros,
  fractions, two units, value placement, help line extension and distances, suppressed lines and the termination type
  are properties of the dimension class with project settings as defaults (copied onto a new dimension, so changing
  the defaults leaves existing dimensions as they are, GED-067). `seized-core` formats the value from them.
* **Dimensions are elements of their own class** (`dimension`) on the standard dimension layer (101), so layers,
  formats, selection, groups and copying treat them like other elements; the value text's colour is the dimension's
  own (GED-061).
* **Text and terminations scale with the page.** Their sizes are given at 1:1 and multiplied by the page scale when
  drawn (GED-004).

## Alternatives
* *A dimension as a group of lines and a text:* simple to draw, but the value would not follow edits of the lines,
  and properties per dimension (tabs) would have no owner.
* *Geometry as properties (points as separate coordinates):* breaks the one-geometry-value rule of ADR-0007 and every
  shape operation would need a second path for dimensions.

## Consequences
* DXF export (T2.26) can write dimensions as DIMENSION entities from the stored points, or explode them into the
  derived lines and text.

## Amendment (T2.22): values per segment

A chain's segments may have their own prefix, suffix and automatic or typed value (GED-068). Each of these four
dimension properties has a per-segment twin (`dimension_segment_prefix`, ...) with open slots: slot `n` is segment
`n`, counted from 1 in the order the segments are drawn. An empty slot takes the dimension's own value, so a chain
without overrides stores nothing extra and the existing single-slot properties keep their meaning. A separate key was
chosen over giving the existing keys slots of their own because a property's slots are either the single slot 0 or
the numbered slots from 1 (ADR-0002); mixing a default in slot 0 with overrides in 1.. would change that rule for
every property. Moving or deleting measured points does not renumber the overrides.
