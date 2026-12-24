# ADR-0250: Outlines edited as pages, and drawn to length

**Status:** accepted (2026-12-24) · **Spec:** MD-054…059, MFG-006, MFG-036, P3D-016 (T14.13) · **Changes:** ADR-0125
(the editor window) · **Builds on:** ADR-0027, ADR-0075, ADR-0076 (master data as pages of an editing project),
ADR-0019 (property arrangements), ADR-0128 (device logic)

## Context

The outline editor of ADR-0125 was a window with typed coordinates and a preview. The spec asks for an editor "like the
plot frame and form editors": drawn with the mouse, parts of it selected, turned and flipped with a copy, definition
points placed by clicks and opened by a double-click.

## Decision

* **An outline opens as a page** of an outline-editing project beside the real one, as symbols, forms and plot frames
  do. Lines, polylines with arcs, rectangles, circles, arcs, snapping, undo, copying, rotating and flipping are the
  graphical editor's own; the outline's own transforms and its element list are gone. The outline file stays the master:
  `outline_page` puts an outline on a page and reads it back, and saving writes every open file.
* **What an outline holds besides its drawing are elements**: the origin, each definition point, each NC record at its
  start point, each drill hole and fin. They are moved and deleted like anything drawn. The type, the description and
  where the zero point stands on the sheet are a property of the page.
* **Nothing is refused for being drawn wrongly**, except a record's start point near a corner, a fin off a straight
  segment and a second record for a machine, which are refused where they are clicked. A mounting surface entered the wrong way
  round is warned about at once. Check says the rest, and what no longer fits after the outline was changed.
* **One NC record is drawn at a time**; Next and Previous change it without a step to undo. Its colours say where the
  cutter is: red in the sheet, green above it, blue a pilot hole.
* **Diameters come from the machine's default scheme** (its tool table), never typed.
* **An extrusion outline is a cross-section.** A user-defined rail or a wiring comb takes one: its x runs across the
  item, its y away from the surface, its origin on the line the item is placed along. The item keeps a copy of the
  outline, so that its length can be changed without the macros folder. Its definition points become the item's logic:
  surfaces that face out of the outline, mounting lines for guide rails, the field of an NC mounting surface. Without
  any, the item has its top as a surface, as a box-shaped rail has.

## Consequences

* Polylines keep their arcs in outline files, drilling pattern frames and tool paths; a copper form still takes straight
  lines only, because its bends come from the bending radius.
* An outline changed after it was used in a layout space does not change the items drawn from it: place them again.
* Positions in a cut-out count from the outline's origin.
