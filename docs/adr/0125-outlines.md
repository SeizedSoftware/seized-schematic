# ADR-0125: Outlines

**Status:** accepted (2026-11-20), the tool path changed by ADR-0251 · **Spec:** MD-054…059, MFG-006, MFG-036 (T8.22) · **Builds on:** ADR-0085 (master
data), ADR-0133 (wiring combs and cut-outs)

## Context

User-defined rails and profiles are extruded from a 2D outline. Machined cut-outs are milled along one. Both outlines
are master data: files in the macros folder, edited in an editor of their own. They carry more than geometry:

* **Extrusion outlines** carry definition points that become the extruded item's logic (MD-055, MD-057):
  * an origin;
  * guide rails, optionally with a direction;
  * mounting surfaces;
  * NC mounting surfaces;
  * field sizes;
  * wiring comb points.
* **NC outlines** carry one closed contour and machine-specific milling records (MD-058, MFG-006).
* **Perforex and Secarex NC files** can be turned into outlines (MFG-036).

## Decision

### Model and file

* **An outline is a value of its own (core `outline.rs`), stored as one TOML file:**
  * `.sscho2`: the extrusion type;
  * `.sscho1`: the NC type;
  * in the macros folder (`user.macros_dir`) unless the user names another.
* **The type is fixed at creation.** The file extension and a `kind` field both say it. Loading a file whose kind and
  extension disagree is refused, and there is no setter for the kind.
* **Elements:**
  * line, polyline, rectangle, circle, arc;
  * spline and ellipse, which are read but illegal and removed by Clean up;
  * a block, which Clean up dissolves into its elements.
* **Scale is 1:1, in mm.**

### Contours and checks

* **Chaining:**
  * Elements are chained end to end into contours within 0.01 mm.
  * Circles and rectangles are closed contours of their own.
  * Arcs and polylines take part in chaining.
* **Orientation** is the sign of the shoelace area over the contour's polyline. Arcs are sampled.
* **Check (MD-059)** reports:
  * illegal elements;
  * contours left open;
  * duplicate elements (the same geometry twice);
  * contours nested inside an inner contour;
  * the count rule: at least one closed contour for extrusion, exactly one for NC.
* **Clean up** removes illegal elements and dissolves blocks.

### Definition points (extrusion)

* **Each point has:**
  * a kind: guide rail, guide rail with alignment, mounting surface, mounting surface NC, field size, wiring comb
    front, wiring comb rear;
  * a counter;
  * for paired kinds, a subcounter of 1 or 2;
  * a position;
  * for an aligned guide rail, a direction.
* **Numbering:** a new point takes its kind's next counter. Paired kinds take subcounter 1, then 2 at the same counter.
* **Pairs** (mounting surfaces, NC mounting surfaces, field sizes, wiring comb front) must lie on one straight
  segment of a contour. Pair 1→2 must run clockwise around an outer contour and counter-clockwise around an inner one.
  * A pair that does not is *warned*: kept and reported by Check, so the user can correct it (MD-055 allows "rejected
    or warned").
* **The origin** is a point of the outline (default 0, 0).

### Transforms (MD-056)

* **Rotate:** the selected elements and points about a point by an angle.
* **Flip:** about the axis through two points.
* With *copy*, the result is added and the original kept. Without it, the original is replaced.
* **Copy outline:** a new file with the same content and a new name.

### Wiring comb cut-outs (MD-057)

* A comb outline's front pair gives the cut-out's width and position along the profile. The distance from the front
  line to the rear point gives its depth.
* Placing the comb as a length item of a given length places a wiring cut-out with that width and depth and the comb's
  length (ADR-0133's cut-out).
* *Change length* resizes the cut-out with the comb.

### NC records (MD-058, MFG-006)

* **An NC record holds:**
  * a machine (by key);
  * a description;
  * a milling cutter diameter;
  * the approach: tangential arc, or vertical straight with a distance;
  * the start point;
  * drill holes (position and diameter from the machine's list);
  * fins (position and width).
* **A second record for the same machine is refused.**
* **The start point:**
  * It must lie on a straight segment of the contour.
  * It must be at least the minimum distance (2 mm, or the cutter radius if larger) away from every corner and every
    arc or rounding. Otherwise it is refused with the message the status bar shows.
* **The tool path** is the contour from the start point round to it again. Which side of it
  the cutter runs on is ADR-0251's: inside, by its radius. Its program steps are the segment end points.
  * Plunge and retract are at the start point.
  * A fin is the gap where the path lifts over the fin's width on a straight segment, with an automatic pilot hole.
* **Output:** the record is stored in the outline file. Converting it to a machine's program is the NC export's job
  (T8.24/T8.25).
* **No feasibility check is made** (MFG-006).

### Perforex and Secarex files (MFG-036)

* NC files are read as ISO/DIN 66025 programs:
  * `G0`/`G1` lines;
  * `G2`/`G3` arcs with `I`/`J`;
  * `G81` drill cycles with a tool diameter `D`.
* **An outline file** (one closed milled contour) becomes an NC outline file in the chosen folder. The contour is the
  milled path, and an NC record for the chosen machine is attached, starting at the program's first plunge point.
* **An item file** (drill cycles only) becomes a drilling pattern for T8.23. Until then, it is reported as a list of
  holes.

## Consequences

* Outlines are independent of projects. A project refers to them by file name (parts and length items).
* The machines' own program dialects are read only as far as ISO/DIN 66025 goes. KNOWN-GAPS records the rest.
