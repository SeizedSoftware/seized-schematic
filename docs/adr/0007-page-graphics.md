# ADR-0007: Page graphics

**Status:** accepted (2026-11-04) · **Spec:** GED (graphical editor), PDAT-014..022 (layers), ROADMAP A3

## Context
Phase 2 puts drawing content on pages: lines, polylines, rectangles, circles, arcs, ellipses, splines, texts, later
images, dimensions, groups and blocks; symbols and connections build on them in Phases 3 and 4. A schematic page holds
hundreds to a few thousand elements. Everything the user changes must be undoable, persisted immediately (ADR-0001),
copyable between pages and projects, and readable by filters, reports and the property editor (ADR-0002).

## Decision
* **Elements are objects.** Each element is an object in the project database with the page (or its group) as
  parent: class `graphical_element` for shapes, `text` for texts, and further classes (`image`, `dimension`, `group`,
  `block_reference`) as they arrive. Format attributes are ordinary properties from the catalog (`line_type`,
  `line_thickness`, `font`, `text_contents`, …) plus a `layer` reference (a layer number since ADR-0008). Edits are
  `Change`s like any other, so undo, persistence, copy/paste and the property editor work unchanged.
* **Geometry is one value.** A new crate `seized-geom` holds the 2D geometry: `Point`, `Shape` (line, polyline,
  polygon, rectangle, circle, arc, sector, ellipse, elliptical arc (added with T2.22), spline, point anchor),
  transforms (move, rotate, mirror, scale),
  bounding boxes, distances, intersections, hit tests and snap points, with no UI and no storage. `seized-core`
  depends on it and stores an element's geometry as one property `geometry` of a new value type
  `Value::Shape(Shape)`, serialized as JSON in the existing `props` table. Moving an element is one property change;
  geometry never spreads over many rows.
* **Units and axes.** Page coordinates are millimetres, origin at the lower left, y up (the graphical coordinate
  system, GED-003). Logical coordinate systems (electrical grid increments from the upper left, fluid and process
  increments) are derived for display and input only; nothing is stored in them.
* **Rendering** reads the document: the editor draws a page's elements each frame from a per-page cache rebuilt when
  the document revision changes (as the navigator's page index does). A spatial index is added when measurement on a
  large page shows a need.
* **Export** libraries (PDF, DXF, images) are chosen in their tasks and stay behind their own module.

## Alternatives
* *Typed side tables for graphics* (one row per element with geometry columns): faster bulk reads, but a second
  persistence path, its own undo encoding and no property-editor or filter support. ADR-0001 keeps this open for when
  profiling shows a need.
* *Geometry as several scalar properties* (`x1`, `y1`, …): fits the existing value types but spreads one edit over
  many rows and has no shape for polylines and splines.

## Consequences
* `Value` gains a variant; formatting, filters and the property grid show shapes read-only (as their kind and
  bounding box) until editing dialogs exist.
* Copy and paste of elements reuses the page-copy machinery (fresh ids, remapped parents and references).
* The geometry crate is pure and unit-tested; snapping and hit testing are tested without a UI.
