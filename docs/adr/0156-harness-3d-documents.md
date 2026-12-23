# ADR-0156: Harness 3D documents, paths, routing and lengths

* Status: accepted
* Date: 2026-11-23
* Task: T10.6 … T10.9 (spec HPRJ-024 … HPRJ-026, HPRJ-034 … HPRJ-037, HPRJ-052 … HPRJ-057, HPRJ-080, HPRJ-093,
  HPRJ-094, HWS-001, HWS-002, HWS-022 … HWS-024)
* Builds on: ADR-0110 (topology and its shortest paths), ADR-0118 (3D viewport), ADR-0119 (3D scene model), ADR-0120
  (part models), ADR-0154 (pins), ADR-0155 (harness projects)

## Context

A harness is designed in 3D documents: workspaces (free 3D), workdesks (Z locked, imitating a manufacturing drawing)
and, in the cable-assembly flavour, cablespaces. Parts are placed (connectors, clips, grommets, …), wires run between
pins, bundles carry wires, and wires are routed through bundles. A wire's length, the bundles' diameters and the
bending radii follow from the geometry. The 2D documents and reports derive from these documents.

Phase 8 built a 3D viewport (ADR-0118), a scene model of layout spaces with placements as rigid transforms
(ADR-0119), part models from STEP (ADR-0120) and a routing network for panel wiring (ADR-0121). Harness paths differ
from panel routing paths: they are smooth curves through control points, they have diameters, and the user decides
which bundle a wire runs through.

## Decision

### One 3D document model

* Workspace, workdesk and cablespace are one model: the content of a `harness_document` (ADR-0155) of that kind. The
  kind sets a **mode**: a workdesk places objects in its XY plane (Z = 0 unless typed), snaps to its grid and keeps
  active dimensions; a workspace places freely. A workdesk converts to a workspace by changing its kind (HPRJ-040).
* Coordinates are those of ADR-0119: right-handed, Z up, mm.
* **Placements** are objects of class `harness_placement` under the document: the part (number and variant, the part
  copied into the project's parts copy, ADR-0155), a rigid transform (translation and unit quaternion, the keys of
  ADR-0119), and a parent placement for anchored objects (HPRJ-071), whose world transform composes along the chain.
* The document is shown in the existing 3D viewport (ADR-0118). A placed part is drawn by its 3D window (ADR-0160),
  its STEP model (ADR-0120), or a box of its kind's default size when it has neither.

### Paths

* A **path** (wire, bundle, cable, surface protection, …) is an object of class `harness_path` with ordered child
  control points (`harness_control_point`: position, optional bending radius) and its two ends (a pin of a placement,
  an auxiliary pin, or free).
* Its **interpolation** is one of two, evaluated in `seized-geom`:
  * **Spline:** a centripetal Catmull–Rom curve through the points (α = ½), which passes through every point and
    never overshoots into cusps or self-intersections between them;
  * **Rounded corners:** straight segments joined by circular arcs, the arc at each inner point of the point's own
    bending radius, else the path's, else none; a radius too large for the neighbouring segments is reduced to fit,
    and that reduced value is the point's **actual bending radius**.
* Curves are sampled to a polyline for drawing and length; the length of a Rounded-corners path is exact (lines and
  arcs), a spline's is sampled to a tolerance of 0.01 mm.

### Routing

* "Routed through" is an ordered list, per wire or cable, of **bundle segments** (a bundle and the index of the span
  between two of its control points). A bundle's content is every path routed through any of its segments.
* The **containment rules** (which path kinds may run through which: wires into bundles and cables; cables into
  bundles; …) are one function in the core, used by manual routing, auto routing and the tasks list alike.
* **Auto routing** searches the graph whose nodes are bundle control points and whose edges are bundle segments,
  joined where two bundle ends lie within the document's connection threshold, for the shortest way between the
  points of the graph nearest to the wire's two ends; it is ADR-0110's shortest-path search on that graph.
* **Unrouting** clears the list, honouring the target toggles (into bundles, into cables, through control points).

### Diameters and lengths

* A bundle's **diameter** is computed from its content by the **table method**: the smallest enclosing circle of n
  equal circles of the content's root-mean-square diameter, from the circle-packing table for n ≤ 30 and by the area
  with a packing factor of 0.8 beyond; an empty bundle has its editable empty diameter.
* A wire's **Length** is computed, never stored: raw length (the length of its routed path: its own ends to the
  first routed segment, the routed segments, and on to its other end) plus the document's global extra length, plus
  the fixed extra lengths of both pins (ADR-0154), plus embedded lengths (loops, HPRJ-082), rounded as the project
  setting says. Reports, the tooltip and the 2D documents read the same function.

## Alternatives considered

* **ADR-0121's derived network for harnesses**: panel routing paths are derived from ducts; harness bundles are
  objects the user draws and edits, and wires are routed through them by choice, so the "routed through" list is
  stored.
* **Bézier paths with explicit handles**: more control, but the spec's two interpolations are through-point curves
  and corner fillets; Catmull–Rom needs no handles.
* **Storing lengths and diameters**: they would go stale whenever a point moves; computing them is cheap.

## Consequences

* Everything a 2D nailboard or report needs (paths, lengths, diameters, bending radii) is a function of the 3D
  document, so outdated 2D documents are detected by comparing the source's signature (ADR-0158).
