# ADR-0138: Drilling patterns and cut-outs

**Status:** accepted (2026-11-20) · **Spec:** FDEF-079, FDEF-093, FDEF-094, PART-027, P3D-011, P3D-019, P3D-021 (T8.23
part 1) · **Builds on:** ADR-0072 (parts exchange), ADR-0125 (outlines), ADR-0123 (locked areas)

## Context

Parts carry the holes and cut-outs that must be machined where they are mounted. These are *drilling patterns*: named
sets of cut-outs in the parts database. A part variant refers to one or more patterns at offsets (the Manufacturing
tab). Users also place cut-outs by hand on panels and construction items, and draw areas where nothing may be
machined. The drilling view shows what would be machined.

The parts database already holds connection point patterns the same way: named records with item rows, a part key
naming them, and their own exchange elements. The catalogue has the cut-out item keys (`cutout.*`). It has no class for
the pattern itself or for the part's references.

## Decision

### Records and exchange

* **A drilling pattern** is an object of class `drilling_pattern` at the parts database's root.
  * It has the keys of FDEF-093 under the prefix `drill_pat.`.
  * Its cut-outs are rows of class `drilling_pattern_cut_out` (the catalogue's `cutout.*` keys of FDEF-094). The
    internal position orders them.
* **A part variant's Manufacturing tab** is rows of class `part_drilling_pattern_ref`: the keys of FDEF-079 under
  `drill_ref.`, with `position` ordering them.
* **Exchange** follows the connection point patterns:
  * a package-level `drilling-pattern` element with `drilling-pattern-item` children;
  * `drilling-pattern-ref-item` children of the part or variant element;
  * attributes are the keys without their prefix.
  * A complete export takes along the patterns its parts refer to.
* **Projects find a pattern by name** in their document, as they find connection point patterns.

### Cut-out types and holes

* **Drill types:** drill (diameter), thread (diameter), rectangle, slotted hole (length and height), hexagon and
  octagon (edge length), and user outline (outline name).
  * A rectangle has the subtypes square, chamfered (chamfer) and rounded (fillet radius).
  * The dimensions are the item's 1st, 2nd and 3rd dimension, in that order.
* **A cut-out's positions:**
  * The first position is its X/Y plus the reference's offset, from the item's bottom left.
  * On a length-variable item, a repetitive spacing repeats it every spacing along X while it stays at least the end
    spacing before the item's end.
  * *Drill every n-th hole* then keeps positions 0, n, 2n, … of that series.
  * These three only apply to length-variable items.

### Cut-outs in layout spaces (P3D-019)

* **A cut-out is an object of class `cutout3d`, a child of the mounting surface it machines.** It holds:
  * the type, subtype and dimensions;
  * the angle (none for drill and thread holes);
  * its position in surface coordinates;
  * an outline name for user outlines;
  * the surface item's thickness for NC use.
* It does not change the item's body.
* *From drilling pattern* inserts one cut-out per hole of the pattern at the given position. They are separate objects
  from then on.
* A rectangle's slotted-hole length must exceed its height.
* Units are mm; inch input is converted by the caller.

### Restricted cut-out areas (P3D-021)

* A restricted cut-out area is a locked area with the flag *cut-out*, drawn like a locked area (ADR-0123).
* It refuses cut-outs placed in it.
* It hides and suppresses pattern holes inside it, on the surface it is drawn on and on the opposite side of the
  same item.
* Cut-outs inserted by hand stay.

### Drilling view (P3D-011)

* **The holes of a mounting surface are:**
  * every pattern hole of the items mounted directly on it;
  * the holes marked *always make* of items mounted on those items (a device on a rail), searched upwards through the
    item hierarchy.
  * Holes are given in surface coordinates, without those in restricted cut-out areas.
* **The drilling view** draws them through the components above, with every placement at 50 % transparency.
* The *simplified representation* settings (terminal strips as one block, 3D macros as cuboids) are part 2 of T8.23.

## Consequences

* Holes are recomputed from parts and placements whenever they are needed. Nothing is stored that could go stale.
* The NC export (T8.24) reads surface holes and cut-outs from here.
