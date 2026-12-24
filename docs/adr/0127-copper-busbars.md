# ADR-0127: Copper busbars

**Status:** accepted (2026-11-20) · **Spec:** MFG-021…MFG-027 (T8.26) · **Builds on:** ADR-0125 (outlines),
ADR-0128 (device logic), ADR-0138 (cut-outs), ADR-0119 (items) · **Changed by:** ADR-0252

## Context

Bent copper rails are cut from straight rail parts and bent along a *form*: a path drawn in the outline editor
(MFG-022). Placed rails are reshaped in the 3D view: length, angles, bends inserted or moved (MFG-026). They are grouped
into copper bundles (MFG-025), and they pass their holes on to rails mounted on them (MFG-027). Bending tables, unfolds
and the copper exports follow in T8.27.

## Decision

### Forms (MFG-022)

* **A form is a third outline kind, `Form` (`.sscho3`).** It holds lines and polylines only.
* **Its check asks for one open chain:**
  * no closed outline;
  * no vertex shared by more than two segments (a fork);
  * no second, separate chain;
  * no arcs, circles or illegal elements.
* **The form's path** is the chain's points in order, starting at the end nearest the outline's origin. The origin
  becomes the placed rail's handle.

### A placed rail

* **A bent busbar is an item with the busbar function definition and the copper flag `copper3d`.**
* **Its path** is the form's points, stored on the item in its own XY plane, starting at its origin. Each leg is a
  straight run from one point to the next. A point between two legs is a bend.
* **It also stores:**
  * the cross-section: width and thickness from the part, or a 3D macro;
  * the bending radius;
  * the bending style: *flat* (the width stands out of the path's plane) or *edgewise* (the thickness does);
  * the part's delivery length;
  * the *prefabricated* flag (the catalogue key `prefabricated`);
  * its copper bundle.
* **Its model** is one cuboid per leg, across the in-plane extent and out of plane by the other. It is regenerated
  whenever the path changes. Bends are drawn as the legs' meeting corners; the radius is used in the lengths, not the
  drawing.
* **Each leg's top face is a mounting surface** (named `Leg n`). Further rails are placed on it (MFG-024), and its
  cut-outs are the leg's.
* **The unfolded length** is measured along the neutral axis, with the material's thickness in the bending plane, *t*:
  * the legs' lengths;
  * less 2·(r + t/2)·tan(θ/2) for each bend;
  * plus (r + t/2)·θ for each bend.
  * The bending tables (T8.27) correct this per angle.
* **Placing (MFG-024):**
  * The rail's frame takes the target mounting surface's axes: its Z is the surface normal, so it lies parallel to the
    surface, wherever the surface faces.
  * Its handle sits at the picked point.
  * A part without width and thickness, or a form that is not one chain, is refused.
  * So is an unfolded length beyond the delivery length.

### Reshaping (MFG-026)

All of these are refused on a prefabricated rail and refused past the delivery length. The model and the leg surfaces
follow.

* **Change length:** the first or last leg is lengthened or shortened along its own direction. A leg is never shorter
  than its bends need.
* **Change angle:** the legs after a bend turn about its point, so that the bend takes the new angle.
* **Change bending position:** a bend point moves along one of its legs by a distance. The start and end points stay
  where they are.
* **New bending position:** the leg containing the distance *d* from the start is split there. The rest of the path
  turns about the new point by the angle.

### Copper bundles (MFG-025)

* **A bundle is an object of class `copper_bundle` under its layout space**, with a name and a number.
* **Every rail names its bundle.** A layout space remembers its active bundle:
  * a rail placed without one gets the active bundle;
  * with none active, a new bundle is created and made active.
* **Copy (paste or duplicate)** of rails makes new bundles: one per bundle the copied rails came from.
* **Unite** removes a rail from its bundle.
* **Deleting a bundle** deletes its rails.

### Inheritance (MFG-027)

* **A rail mounted on another rail's leg surface inherits the cut-outs the lower leg has**, where:
  * they lie within the upper rail's leg footprint;
  * and the two legs are parallel (their normals agree).
* **Inherited cut-outs are derived, never stored.** They follow every move and vanish when the lower rail is deleted,
  so no update setting or command is needed for consistency. The *Automatic multiple cut-out* setting can turn the
  inheritance off.

## Consequences

* Copper rails reuse the item, device logic, cut-out and outline machinery. T8.27 adds the bending tables, the unfold
  views and the exports on top of the path and the unfolded length.
* Drawing bends as corners keeps the mesh simple. The visual radius is a later refinement.
