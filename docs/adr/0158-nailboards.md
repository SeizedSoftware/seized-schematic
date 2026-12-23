# ADR-0158: Nailboards and cable drawings

* Status: accepted
* Date: 2026-11-23
* Task: T10.12 (spec HDOC-001, HDOC-003, HDOC-008, HDOC-031, HDOC-036); later HDOC-002, HDOC-004 … HDOC-007,
  HDOC-009 … HDOC-030, HDOC-032 … HDOC-050
* Builds on: ADR-0007 (page graphics), ADR-0124 (model views and their signature), ADR-0155 (harness projects and
  their documents), ADR-0156 (3D documents, paths, routing and lengths)

## Context

A nailboard is the harness laid out flat at 1:1 on the board it is built on: every bundle segment as long as in the
3D model, the branches leaving each other roughly as they do in the car, wires ending at their connectors, dimensions
on the segments. A cable drawing is the same idea for a cable assembly, drawn schematically with real-length
dimensions. Both are derived from 3D documents, go out of date when the source changes, are updated on request, keep
the user's own edits across updates, and are printed and exported to PDF and DXF.

The page model already draws, prints, plots and exports pages (ADR-0007, PDF and DXF output); model views already
derive page content from a 3D source and detect staleness by a signature (ADR-0124).

## Decision

### Documents are pages

* A nailboard or cable drawing is a `harness_document` of its kind (ADR-0155) that owns one **page** of the page
  model, a graphics page at scale 1:1, inside the harness project. Printing, plot frames, PDF (with searchable text)
  and DXF (in millimetres) need nothing new; 1:1 means a 500 mm segment is 500 mm on paper and in the DXF.
* The document records its **sources**: the harnesses (ADR-0156's wire harnesses, T10.11) it is derived from, each
  with its 3D document. A nailboard's sources are all workspace harnesses or all workdesk harnesses, never both; a
  cable drawing may mix them.

### Flattening at 1:1

* The **topology** is the graph of the sources' bundles: their points as nodes, joined within the document's
  connection threshold (ADR-0156), their segments as edges with their true 3D span length. Wires that run through no
  bundle are their own segments, end to end.
* **Directions** come from the projection of the source onto its **best-fit plane** (the plane through the points'
  centroid whose normal is the direction of least spread); a workdesk's XY is taken as is. Each segment keeps its
  projected direction and its **true length**: nodes are laid out from a root by walking the topology, each node at its
  parent's position plus the segment's direction times its length. An edge closing a loop keeps its length in the
  dimension and is drawn to where its node already is.
* The derived page content: bundles as polylines, control points as small circles, wire ends (pins) as circles with
  the connector's name and pin, and an aligned dimension with the true length on every segment.

### Derived objects and updates

* Every generated element carries the source object it was derived from (`nailboard_of`), and the document stores the
  **signature** of its sources (a hash of the harness members' geometry and the parameters), as model views do. The
  document is **out of date** when the stored signature differs from the current one; Update regenerates.
* The user's own edits are stored on the document **relative to the derived control points** (a moved segment as an
  offset of its node, a bending radius per point), so an update re-applies them to the regenerated geometry; an edit
  whose control point is gone is dropped and reported.
* **Bending radius** of a nailboard control point: 0 (a pointed bend) or at least the **original** radius, the actual
  bending radius of that point in the source (ADR-0156); smaller values are refused.

### Display configurations

* Display configurations (layers, colours, labels per object type) are stored settings objects with per-type
  defaults and are applied explicitly; their content is the business of later tasks (HDOC-010 …).

## Alternatives considered

* **A new page type for nailboards**: every exhaustive match over page types would grow a case for a page that draws
  like a graphics page; a graphics page owned by the document carries the same information.
* **Projecting segments without keeping their length**: the board would be wrong exactly where the manufacturing
  drawing matters; a projection's directions with true lengths keep both the look and the measure.
* **Golden PDF and DXF files**: the output embeds dates and font subsets that change for reasons unrelated to the
  geometry; the tests measure the exported geometry (the line's length in DXF units and PDF points) instead.

## Consequences

* A nailboard is printable and exportable from day one, by the existing output.
* Stale detection costs one hash of the sources per check, as for model views.
* Cable drawings reuse the same document and update machinery with their own, schematic layout (a later task).
