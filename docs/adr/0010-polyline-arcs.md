# ADR-0010: Arc segments in polylines

**Status:** accepted (2026-11-05) · **Spec:** GED-015, GED-033, GED-054 · **Amends:** ADR-0007

## Context
Filleting a corner of a polyline, a polygon or a rectangle turns the corner into an arc segment of a polyline
(GED-015: "a rectangle becomes a four-segment polygon"; the acceptance asks for "a polygon with an arc segment"). The
radius of each segment is then editable in the polyline's properties, and a straight segment becomes an arc by entering
a radius. ADR-0007's `Shape::Polyline` holds only points: every segment is straight.

DXF export and import (T2.26) carry polylines as LWPOLYLINE entities, whose vertices each have a bulge.

## Decision
* `Shape::Polyline` gains `bulges: Vec<f64>`, one per segment (from each point to the next, the last one back to the
  first when closed): the tangent of a quarter of the segment's arc sweep, positive counter-clockwise, as in DXF.
  0 or a missing entry is a straight segment; an all-straight polyline stores an empty list, which is not serialized,
  so existing projects read unchanged.
* `seized-geom` derives each arc (`bulge_arc`) and treats it exactly where it matters: the outline pieces behind
  intersections, nearest points, perpendicular feet and tangent points, the midpoints for snapping, bounds and
  flattening. A mirror negates the bulges; moves, rotations and uniform scaling keep them.
* The polyline's geometry fields list a radius per segment (0 for straight); typing one keeps the segment's direction
  of turn and whether it was the longer way round.
* A corner inserted into a segment (GED-033) makes both new segments straight.

## Alternatives
* *A segment enum (`Line`/`Arc` with centre and angles):* explicit, but redundant with the points (an arc's ends must
  equal them) and needs conversion for DXF.
* *Separate arc elements next to the lines:* a filleted polygon would fall apart into several elements, losing its
  fill and its single selection.

## Consequences
* Fillet and chamfer (T2.17) produce polylines; the rectangle they touch becomes a polygon of four (or more) segments.
* DXF maps polylines to LWPOLYLINE bulges one to one.
