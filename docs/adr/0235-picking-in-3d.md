# ADR-0235: Picking in the 3D view

**Status:** accepted (2026-12-23) · **Spec:** P3D-008, P3D-012, P3D-027, P3D-039, P3D-048 (T14.8) · **Builds on:**
ADR-0118 (the 3D view), ADR-0120 (models with faces and edges), ADR-0245 (drawing part models)

## Context

The 3D view drew items and could not say which one was under the mouse, so every 3D command took typed coordinates.
Placing, moving, measuring, mounting aids, wire routing and the harness editor all need the same answers: which item,
which face, which edge, which exact point, which mounting surface. Each asks while the mouse moves, so an answer has to
be there within a frame, and a preview must not rebuild the scene.

## Decision

* **One service, in two layers.** `seized_geom::pick3d` knows geometry only: a `Picker<T>` holds the bodies of a scene
  (an id of the caller's choice, the model, where it stands) and answers for a `Ray`: `faces` (every item under the
  mouse, the nearest first), `face`, `edge`, `snap` and `framed`. The application's `pick3d_ui` turns the mouse into
  what a command's step wants (`Want`: a point of a mounting surface, any point, the ground, an edge, a face, a
  length-variable item, where moved items go) and returns one `Pick` with all that is known about it.
* **On the processor, from the stored models.** A body's box is tested first, then its triangles. Items of a cabinet are
  mostly boxes with a dozen triangles; an imported model with 100,000 is tested only while the mouse is over its box.
* **The picker is built with the scene,** from the same items and transforms, so what is drawn is what is picked. The
  scene's key holds the items' ids for that reason.
* **Snap points** are ends and middles of straight edges, centres of round ones, and the mounting aids: mounting points,
  base points, grid crossings, ends and crossings of auxiliary lines. They count within 8 points of the screen, whatever
  the zoom. A point hidden behind another item is not taken. Aids win over corners.
* **What a command draws goes over the scene, not into it.** `Viewport3d::overlay` holds lines, areas, points and texts
  in scene coordinates, painted each frame. Hovering and previews never rebuild a scene.
* **The view reports, commands take.** `Viewport3d` gives the hover position, the click and the drag as rays with the
  modifiers. A command takes them; harness documents and part windows keep taking clicks as they did.

## Alternatives considered

* **Picking on the graphics card** (drawing ids into a texture). It gives the item, not the face, edge or point, needs a
  copy back from the card, and cannot be tested without one.
* **A tree over the triangles.** Worth it when a measurement says so; testing the boxes first leaves few triangles.

## Consequences

* Harness commands can use `Picker` with their own ids: it knows nothing of layout spaces.
* Items drawn as simplified blocks (P3D-011) cannot be picked, because they are not items.
* Picking is as exact as the tessellation: a round face is its triangles.
