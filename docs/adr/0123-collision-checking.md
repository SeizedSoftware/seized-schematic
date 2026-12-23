# ADR-0123: Collision checking

**Status:** accepted (2026-11-20) · **Spec:** P3D-020, P3D-037, P3D-038 (T8.12) · **Builds on:** ADR-0070 (check runs),
ADR-0119 (3D scene model), ADR-0120 (part models)

## Context

3D items must not overlap (P3D-037). The check has two jobs:

* while editing, it colours the two items, reports the collision in the status bar and refuses the end point;
* afterwards, a check run reports every colliding pair.

Some contact is not a collision:

* items that only touch;
* an item resting on the surface it is mounted on;
* intentional overlaps, such as a monitor integrated into a door, which are modelled as an item mounted in another.

Parts may define mounting clearances, which count as part of the item (P3D-038). Mounting surfaces may also have
locked areas where nothing may be placed (P3D-020).

Nearly every item placed so far is a cuboid built from dimensions (T8.5, T8.6). Imported STEP models (T8.3) are
arbitrary meshes.

## Decision

### Shapes

* **Each item is tested as an oriented box:**
  * the item's model bounds in its own coordinates, placed by its world transform;
  * for a cuboid item, the box is the item exactly;
  * for an imported model, it is the model's bounding box in the model's own axes.
* **Two boxes collide when a separating-axis test finds no separating axis.**
  * The test checks the 15 axes of two oriented boxes.
  * Each box is first shrunk by the touching tolerance (0.01 mm), so touching faces are not a collision.
* **Mesh-exact testing (the planned `parry3d` narrow phase) is not adopted now.**
  * It would add a dependency and only changes results for imported models whose boxes overlap but whose surfaces
    do not.
  * KNOWN-GAPS records that imported models are tested by their boxes.

### Pairs that are never collisions

* An item and an item it is mounted on, at any depth (parent chain).
* Two items of one element group.
* An enclosure's body, door or one-piece enclosure and anything in that enclosure. These parts are hollow, but their
  boxes enclose the interior.

### Mounting clearances (P3D-038)

* When clearances are on, an item whose part defines mounting clearances is tested with its box inflated:
  * left and right along X;
  * above and below along Y;
  * front along Z.
* The same inflated boxes are drawn as transparent bodies.

### Where boxes come from

* **The core takes a `bounds` function** from item to local bounds.
* **The application** answers from the loaded models.
* **The check run** answers from the item's stored dimensions. These are the placement area, the front surface's
  depth and a length-variable item's length and profile. Without file access, an imported model without them is not
  checked by the run.

### While editing

* A command that places or moves items works out its changes first.
* The collision check applies them to a copy of the layout space's items and tests the changed items against the
  others.
* If any pair collides and collision checking is on (a user setting, default on):
  * the command is refused with *"collides with <x>"*;
  * the pair is kept for colouring.

### The check run (ADR-0070)

* Rule 24001 reports *"3D graphic of the placement collides with {2}"* for every colliding pair in every layout
  space, once per pair.

### Locked areas (P3D-020)

* Locked areas are rectangles of a mounting surface, stored as its children.
* A device whose placement area would overlap one is refused.

## Consequences

* The test is exact for cuboids, and conservative for imported models: it may report an overlap their surfaces do
  not have.
* Adding a mesh narrow phase later changes only the pair test.
