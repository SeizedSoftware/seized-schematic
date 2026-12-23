# ADR-0124: Model views

**Status:** accepted (2026-11-20) · **Spec:** P3D-049…053, AUTO-045, GED-048~ (T8.15) · **Builds on:** ADR-0007 (page
content), ADR-0118 (3D viewport), ADR-0119 (layout spaces), ADR-0120 (part models), ADR-0121 (signatures)

## Context

A model view is a framed 2D picture of a layout space on a page (P3D-049). It is defined by:

* the layout space and its basic items;
* the viewpoint: six orthogonal and four isometric;
* the style: wire frame, hidden lines, hidden lines simplified, shading, shading simplified;
* the scale: automatic, fit or manual;
* the rotation, with the option to keep texts upright;
* the item label texts (P3D-050, P3D-051).

A model view goes out of date when its layout space changes, and is updated only on request. A frozen view never
updates (P3D-052). Views are listed and numbered project-wide (P3D-053).

Pages are printed, exported to PDF and DXF, and drawn in the editor from their elements (ADR-0007). None of these
have a GPU. The 3D viewport (ADR-0118) renders with one.

Part models carry their triangles and their B-rep edges as polylines (ADR-0120). Cuboids built from dimensions carry
their twelve edges.

The routing network (ADR-0121) already decides "outdated" by comparing a signature of what it was built from with the
current one, and keeps no counter that every command would have to bump.

## Decision

### The view object

* A `model_view` page element holds:
  * the frame, as its rectangle geometry;
  * its name, description, layout space and basic items;
  * its viewpoint, style, scale mode and scale, and rotation;
  * the keep-texts-upright and align-to-mounting-surface flags;
  * the frozen flag;
  * the content offset;
  * the signature it was last generated from.

### Content

* **What a view draws is generated, ordinary page elements:**
  * lines;
  * filled polygons for shading;
  * property texts.
* **Linking:** each generated element is a child of the page, carrying the id of its view (`model_view_of`), and texts
  also carry their item. Printing, PDF and DXF draw them like any element.
* **Updating** deletes the view's generated elements and generates them again. Manual elements on the page are never
  touched.

### Projection (seized-geom, CPU)

* Every drawn item contributes its model in world coordinates. Its edges are the model's B-rep edges plus
  silhouette edges: mesh edges between a front-facing and a back-facing triangle.
* The view direction comes from the viewpoint, in layout space axes. With *align to mounting surface*, it comes from
  the first basic item's mounting surface, so a tilted panel shows true lengths.
* **Visibility:**
  * a depth buffer of all triangles is rasterised at 0.1 mm on paper;
  * each edge is sampled every 0.1 mm, and a sample is visible when nothing lies in front of it beyond a tolerance;
  * visible and hidden runs become separate lines.
* **Styles:**
  * Wire frame: every edge, hidden ones too, solid.
  * Hidden lines: visible runs only.
  * Shading: projected triangles as filled polygons, flat-lit, far to near, with their visible edges on top.
  * The *simplified* styles draw each 3D macro insertion as the cuboid of its bounds.
* Isometric views take no dimensions or texts (P3D-050).
* **Scale:**
  * *automatic* picks the largest scale of the standard series (1:1, 1:2, 1:2.5, 1:5 and their decades) at which
    the content fits;
  * *fit* picks the largest 1:n that fits;
  * *manual* uses the stored scale.
* **Placement:** the content is centred in the frame, then moved by the content offset and rotated in 90° steps.
  Texts keep their angle when the upright option is set.

### Out of date

* A view stores a hash of what it was generated from:
  * every drawn item's model hash, world transform and label properties;
  * the view's own settings.
* The view is out of date when the current hash differs. The page shows the notice for any out-of-date view.
* Update refuses frozen views.

### Labels

* The Display tab rows (property key, position) give each drawn item a text at its projected bounds.
* The texts of one item are docked to the first, using the existing text docking (GED-031), so they move as one
  block.

## Consequences

* No GPU on any output path. The projection is O(triangles × buffer area) per update, which suits panels with
  hundreds of parts.
* 2D drilling views and copper unfolds (T8.20, T8.26) become view kinds of the same object with their own
  generators.
* The plan's "revision counter" is replaced by the signature, as for the routing network: there is no new
  invariant on every command.
