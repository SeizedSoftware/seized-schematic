# ADR-0280: The mouse in harness 3D documents

**Status:** accepted (2026-12-24) · **Spec:** HPRJ-003, HPRJ-005, HPRJ-026, HPRJ-062, HPRJ-065, HPRJ-074, HPRJ-078
to HPRJ-080, HPRJ-087, HWS-001, HWS-002, HWS-023, HWS-024 (T14.23) · **Builds on:** ADR-0156 (paths), ADR-0160 (part
windows), ADR-0169 (keys by place), ADR-0235 (picking), ADR-0236 (commands with the mouse)

## Context

A workspace took clicks, tested them against the boxes of placed parts, and had everything else in fields: a move was
typed, a control point had a list, a wire's pins were chosen from a drop-down. Nothing showed what a command would do.
The scene was made again each frame. The library's part window already had handles, frames and previews of its own.

## Decision

* **What is drawn is what is picked.** `harness_scene_ui` makes the scene as meshes that each name their object, and
  keeps them as the shapes the pointer is read against. Both are made again only when a stamp changes: the document's
  revision, how its objects look, and what is hidden. Hovering changes none of these.
* **One way of aiming.** Every command that waits for a point (drawing, placing, measuring, the hub, dragging a point)
  asks `harness_aim`. The three design aids decide what it may take. A key point within the pointer's reach comes
  first, then a face, then free space: the level plane through the point before, or an upright one where the view is
  level. A lock holds the point to an axis or a plane through the point before; a key point then gives how far.
* **Pins and mounting points are taken through their part,** because they lie inside it. Other key points must be seen.
  A part in hand does not go onto pins.
* **Previews are marks over the scene** (ADR-0236): the path as it would run, the part in hand, the outlines of what a
  handle moves with everything that follows it, the fixed lengths it changes, and why it would be refused.
* **The handles are the part window's.** `handles3d` holds shapes, handles, frames and marks for both.
* **Motions are the panel's commands.** A dragged handle ends in the same function as the typed value, so constraints,
  anchors, the grid and fixed lengths hold for both.
* **Keys have two more places:** the 3D view of a harness document, and a nailboard or cable drawing. The narrower
  place wins. While a command waits for points, it takes X, Y, Z, R, T, G and the arrows for itself.
* **A point added to an organizer or taken out of it takes the routes with it.** Routes name segments by number.

## Alternatives considered

* **`pick3d::Picker`** picks models with faces and edges. Harness scenes are meshes made from paths, windows and
  primitives; converting each into a model for its faces would cost more than testing its triangles.
* **The 3D panel's `Command` steps.** They end in layout space changes and know mounting surfaces, not pins or paths.

## Consequences

* The keypad's views (HPRJ-003) are on the number keys as well: egui does not tell the two apart.
* Reading the pointer tests every triangle of the document. It was not measured on a document with large imported
  models.
