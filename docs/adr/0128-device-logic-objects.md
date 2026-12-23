# ADR-0128: Device logic objects

**Status:** accepted (2026-11-20) · **Spec:** P3D-027…033, NEWS-017~, PART-022~ (T8.4) · **Builds on:** ADR-0119
(3D scene model), ADR-0120 (part models)

## Context

ADR-0119 decided that device logic lives with the 3D item in local coordinates. It listed what that logic is:
placement areas, handles, mounting surfaces, points, lines, grids and base points. Placing (T8.6) matches a handle
of the placed item to a mounting element of the target.

This ADR settles four things:

* how the logic is stored;
* the frame conventions that make the match a single formula;
* how mounting surfaces are generated from a model;
* what the extended handle logic checks.

## Decision

### Storage

* **Logic elements are objects of class `logic3d`, the children of the item they belong to.**
  * They travel with the item through copy, undo, macros and deletion.
  * Their kind is a text property: `placement_area`, `handle`, `mounting_surface`, `mounting_point`,
    `mounting_line`, `mounting_grid` or `base_point`.
  * They carry a name and a description.
* **Each element has a frame relative to its item.**
  * The frame is stored with the same seven placement properties as items (ADR-0119): translation in mm and a unit
    quaternion.
  * World frames compose through the item chain, exactly as items do.
* **Per kind:**

| Kind | Stored with it |
|---|---|
| Placement area | Size. Its nine handles are derived, never stored. |
| Mounting surface | Size, its outline in surface coordinates, and the field size (NC reference) as a rectangle in surface coordinates. |
| Mounting line | Length along the frame's X axis. |
| Mounting grid | Increments and line counts in X and Y; 0 lines means up to the surface's end. The grid sits on a mounting surface: it is a child of that surface and takes the surface's frame. |
| Handle | The *all mounting points permitted* flag and its list of permitted mounting point names. |
| Mounting point, base point | Nothing beyond name, description and frame. |

### Frame conventions

* **Every mounting element's Z axis points out of the target**, towards where a placed item sits:
  * a surface's normal;
  * the alignment of a point or line.
* **A placement area's Z axis points out of the item's mounting face**, towards the target.
* **The handles of a placement area** share its orientation and lie in its plane. There are nine automatic handles:
  * the four corners;
  * the four edge midpoints;
  * the centre.
* **Placing handle frame *H* (item coordinates) onto mounting frame *T* (world)** gives the item's world transform
  *T* · *F* · *H*⁻¹, where *F* is a half turn about X: X stays, Z faces Z.
* **Rotating the placed item** in 90° steps or by any angle turns *T* about its Z axis before the formula is applied.
* **Moving a placement area by *v*** translates its frame by *v* along its own Z axis. A negative value therefore
  puts the macro deeper into its target (P3D-031).
* **Turning a placement area round** rotates its frame half a turn about its Y axis.
* **Rotating a placement area** turns its frame about its own Z axis.

### Mounting lines and grids

* **Mounting lines:** a position along a line is its frame translated along X by the distance, clamped to the line's
  length. All items on one line therefore share its alignment (P3D-029).
* **Mounting grids:** a grid's intersections are the only frames it offers (P3D-030). A position snaps to the nearest
  intersection, and a position farther than the tolerance from every intersection is refused.

### Generating mounting surfaces

Generating mounting surfaces (P3D-027) is offered for items whose function definition is a door-type body:
mounting panel, door, panel, partition, floor sheet or flange plate.

* It groups the model's planar face groups (ADR-0120) by plane. Faces are coplanar within 0.01 mm and 0.1°.
* It keeps every plane whose area is at least half the largest one's. For a door this gives its inside and outside.
* **The surface's frame:**
  * Z is the face normal;
  * X is the item's X axis projected onto the plane, or Y where X is normal to the plane;
  * the origin is the bottom-left corner of the plane's outline in that frame.
* **The outline** is the 2D convex hull of the plane's vertices.
* **Adjust X axis (P3D-027)** works from two points:
  1. It projects both points onto the surface.
  2. It turns X towards the second point.
  3. It moves the origin to the bottom-left of the outline in the new axes.

### Handle logic

* **With the extended handle logic on:**
  * a handle whose *all mounting points permitted* flag is off fits only mounting points whose names are in its
    list (P3D-028);
  * a handle with the flag on fits every mounting point.
* **With the extended handle logic off,** every handle fits every mounting point.

### Base points

* **Automatic base points** are named after their position, for example *Housing exterior, top left front*. They are
  generated:
  * for a floor profile, its four corners;
  * for a cover profile, its four corners;
  * for a housing, the eight corners of its exterior and of its interior.
* **User-defined base points** may take any name, including an automatic one. Accessory placement looks base points
  up by name.
* **A name already used by a base point of the same macro gives a duplicate warning.** The user then places the point
  anyway or renames it (P3D-032).

### Visibility

The mounting-aid toggle (P3D-033) draws each element as a small coloured cuboid, or a thin bar for lines:

| Element | Colour |
|---|---|
| Handles | orange |
| Mounting points | magenta |
| Base points | cyan |
| Mounting lines | yellow |
| Grid intersections | blue |
| Mounting surfaces and placement areas | translucent green and grey outlines |

## Consequences

* T8.6 places items with one formula for every kind of mounting element.
* Logic elements are ordinary objects: the navigator lists them under their item, and the property dialogs edit their
  name and description.
* Elements are selected in the navigator; picking them in the 3D view waits for 3D picking.
