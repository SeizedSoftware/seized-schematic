# ADR-0139: Drilling pattern frames and the simplified representation

**Status:** accepted (2026-11-20) · **Spec:** MFG-037, MFG-038, EDT-026~, P3D-011 (T8.23 part 2) · **Builds on:**
ADR-0138 (drilling patterns), ADR-0087 (macro boxes), ADR-0125 (outlines)

## Context

Drilling patterns (ADR-0138) can be typed in parts management. More often they are drawn: in a macro project, on a
1:1 page or from an imported DXF/DWG, the item outline and its holes are drawn on reserved layers. A frame then
delimits what belongs to one pattern (MFG-037, MFG-038). Frames are drawn like macro boxes, as rectangles or polygons
(EDT-026).

The 3D view also needs a lighter display for heavy layouts (P3D-011):

* terminal strips as one block;
* 3D macros as plain cuboids.

## Decision

### Frames

* **A drilling pattern frame is an object of class `drilling_pattern_frame` on a page.** Its geometry is a closed
  rectangle or polygon (EDT-026), and its anchor is the leftmost vertex as for boxes. It holds:
  * the pattern's name (required) and description;
  * the subdirectory for outline NC files (empty: the macros folder);
  * manual object assignment with its member list;
  * an active custom origin and its position.
* **Frames are only inserted in macro projects.** In a schematic project they are shown but read-only.
* **Membership:**
  * Like macro boxes: the page's elements whose anchor the frame encloses, or, with manual assignment, the assigned
    elements.
  * The two share one `boxes::enclosed` (moved there from the macro box code).
* **The origin** is the frame's bottom-left corner unless a custom origin is active. *Move origin* sets a custom one.
  Every generated position is relative to the origin.

### Generation (MFG-038)

* **Members are read by their layer.** Four project settings name the reserved layers, defaulting to `NC_ITEMS`,
  `NC_DRILL`, `NC_THREAD` and `NC_OUTLINE`.
* **What each layer gives:**
  * a circle on the drill layer: a drill cut-out of its diameter at its centre;
  * a circle on the thread layer: a thread cut-out;
  * a rectangle on the drill layer: a square rectangle cut-out at its centre, with its width, height and angle;
  * a closed polyline or rectangle on the outline layer: a user-defined outline. It is written as an NC outline file
    named after the frame and its number into the frame's subdirectory, and becomes a cut-out of type user outline
    with its origin at the shape's bottom left;
  * the items layer's outline is the item. Nothing is generated from it, but a frame without one is reported.
* **Other members are ignored and counted.** Shapes that are not closed are reported.
* **The result is a pattern with these cut-outs.** The application writes it into the parts database, replacing a
  pattern of the same name. The scale is 1:1.
* **DXF/DWG drawings** reach a page through the existing DXF import (with its layer mapping). Frames and generation
  then work the same.

### Simplified representation (P3D-011)

* Two user settings, both on by default (GED-050): *simplify terminal strips* and *simplify 3D macros, rails and wire
  ducts*. They say what is reduced. (Amended with T14.13: they were project settings, off by default, and acted on every
  layout space at once.)
* A property of the layout space switches its view, for everybody who opens it. The command *Simplified
  representation* of the layout space navigator and the 3D view sets it.
* **Strips:** the 3D placements of one strip's terminals are drawn as one cuboid around them, labelled with the strip's
  DT.
* **Macros:** a placed 3D macro's top items with their children are drawn as one cuboid of their extent. A
  macro with an enclosure or a mounting panel is left alone: the whole cabinet would be one cuboid.
* **Rails and wire ducts:** each is drawn as the cuboid of its dimensions. What is mounted on it stays.
* The members of a block are still picked where they are, and a block takes the highlight of a member.
* While a net is connected by clicks nothing is simplified, because its terminals are clicked one by one.
* The placements themselves are unchanged. Only the drawing differs, so dependent positions stay.

## Consequences

* Generation is repeatable. Changing the drawing and generating again replaces the pattern.
* The simplified cuboids are turned as the first of their members is.
