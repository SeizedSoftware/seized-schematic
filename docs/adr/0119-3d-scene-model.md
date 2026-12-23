# ADR-0119: The 3D scene model

**Status:** accepted (2026-11-20) · **Spec:** P3D-001, P3D-002 (T8.2); P3D placement and device logic requirements
(T8.4–T8.6) · **Builds on:** ADR-0106 (2D panel layout), ADR-0118 (3D viewport)

## Context

Phase 8 builds enclosures in 3D: layout spaces hold enclosures, mounting panels, rails, ducts and devices, placed on
one another. The same device appears in schematics, in the 2D panel layout (ADR-0106) and in 3D. It must be one
device with one bill-of-materials count however often it is shown.

A layout space is not a page. It has no frame, scale or page structure, and it is opened in the 3D view (ADR-0118),
not in the page editor.

## Decision

### Layout spaces

* A layout space is an object of class `layout_space` under the project, stored like every other object. It is not
  a page.
* **Properties:**
  * its name: the next free number by default, which the user may change or extend (P3D-002);
  * a description;
  * the structure identifier blocks of device tags, on the layout space itself;
  * in macro projects, the macro properties.
* **Coordinates:** right-handed, Z up, in mm, as the camera of ADR-0118. The view draws the three axes in X red, Y
  green and Z blue from the origin.
* **Its content is its subtree.** The objects placed in a layout space are its children: placements, and later
  routing paths and grouping objects.

### Placements

* **A device placed in 3D is a function of the representation type *3D mounting layout*.**
  * It lives beside the device's other functions (schematic, 2D panel layout) and belongs to the same device by its
    device tag, as ADR-0106's 2D placements do.
  * Reports count part references, not functions, so the bill of materials counts the device once.
  * The new representation type is appended to the list, so the stored codes of the existing types do not change.
* **A placement stores a rigid transform relative to the item it is mounted on:** a translation in mm and a rotation
  as a unit quaternion, both f64. The parent link makes up the logical hierarchy: enclosure, mounting panel, rail,
  device. World transforms are derived by composing along the chain and never stored, so moving an enclosure moves
  everything on it.
* **The grouping signs S<n> and MP<n>** (enclosure and mounting panel) are properties of the placements that carry
  them.
* **Device logic lives in the part's 3D macro, in local coordinates** (T8.3, T8.4): placement areas, handles,
  mounting surfaces, points, lines, grids, base points, connection points. Placing matches a handle of the placed
  item to a mounting surface, point or line of the target, which gives the relative transform.
* **Length-variable items** (rails, ducts) are a profile swept along a stored length, so cutting them to length changes
  one property.

### Deleting a layout space

Deleting a layout space removes its subtree (P3D-001). A device that also has a function elsewhere, for example a
mounting panel drawn in a schematic, stays in the project through that function. An item that existed only in the
layout space is gone with it. No special rule is needed: the device model already treats each function as one
appearance of the device.

## Consequences

* Copy, undo, the navigators, the property dialogs and the project database need nothing new for layout spaces.
* Layer assignment by layout space (PDAT-018) works on its subtree.
* The 3D view's scene is built from a layout space: the axes now, and the placed items' meshes once T8.3 stores part
  models.
