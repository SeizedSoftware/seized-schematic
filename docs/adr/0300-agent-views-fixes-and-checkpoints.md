# ADR-0300: What agents see, fix and take back

**Status:** accepted (2026-12-24) · **Spec:** MCP-006 (T14.29) · **Amends:** ADR-0198

## Context

An agent saw pages only, with boxes guessed from the number of letters and a distance of 5 mm, and only devices were numbered.
Layout spaces and form pages could not be seen at all.

## Decision

* **A box is what is drawn.** The output paint code draws each element once onto a surface that only remembers what was covered
  (`Renderer::extents`), so a box is exact for any font, line width or image. Contact images are marked as drawn apart from their
  symbol (`Item::apart`) and stay out of their device's box.
* **Devices, texts, graphics and connections are numbered on demand**, counted through in reading order. A connection has no box:
  its number stands at the middle of its longest line.
* **3D views come from the software renderer** the 3D exports use, with a view of the agent's own, so the user's camera, selection
  and scene stay. Numbers stand at the middle of an item's box; boxes are told, not drawn, since they overlap in depth.
* **Form pages are drawn by the form editor's code** in an egui context without a window and painted by the processor. A second
  renderer of form pages would drift from what users see. The image has the user's theme and egui's own fonts.
* **`view.show` zooms** to the objects with half their size around them, at least 20 mm.
