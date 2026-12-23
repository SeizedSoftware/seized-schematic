# ADR-0136: Free routing and pipings

**Status:** accepted (2026-11-20) · **Spec:** RTE-021, MFG-046, FLU-034, FLU-044 (T8.20) · **Builds on:** ADR-0121 (3D
routing), ADR-0133 (curves), ADR-0109 (hose line configurator)

## Context

Routing (ADR-0121) runs a connection through the network of ducts, paths and aids of its layout space. Every curve of
the space is part of that network (ADR-0133).

T8.20 needs three more ways of laying a connection:

* **Free routing:** a connection runs along its own curve outside the network. It leaves and enters its connection
  points tangentially, and its length follows the curve when the curve is reshaped (RTE-021, FLU-034).
* **Pipings:** pipes run as straight segments joined by 90° elbows. Their segments, elbows and bend radii are edited
  afterwards (MFG-046).
* **Hose lengths:** a hose line's length comes from the route of its connection and goes into its type code (FLU-044).

## Decision

### Free routing

* **Free routing creates a curve of the connection's layout space.** The curve is flagged with the connection it
  routes, so it belongs to that connection alone.
  * The network leaves flagged curves out, so no other connection is routed along them.
* **The curve's shape:**
  * It starts at the source point and ends at the target point.
  * Its start gradient is the source point's direction (P3D-035). Its end gradient is the reverse of the target point's
    direction, so it enters the target along the way the point faces.
  * Both end gradients are scaled to the distance between the ends.
  * A curve has at least three points (RTE-014). The one control point lies midway between the points a third of that
    distance out along each end's direction, and its gradient comes from its neighbours.
* **The route lies along the curve:** its polyline is the route's points, its length is the route's length (with the
  extra lengths of RTE-028), and its track is the curve.
* **Route keeps it free:** Route routes a connection that has a free curve along that curve. So New control point,
  Change curve run and Align (RTE-015) followed by Route update the length.
  * The application routes the curve's connection again after each curve edit.
* **Delete route** also removes a connection's free curve.

### Pipings

* **Free routing a pipe connection (definition *Pipe*) makes a piping run instead of a curve.**
  * A piping run is a polyline of axis-parallel segments, flagged with the connection.
  * It leaves the source along the source point's direction by a stub of 20 mm. It then runs along X, Y and Z in turn
    to the target's stub, and enters the target.
  * Collinear and repeated points are dropped. Collisions with other items are not avoided.
  * The interior points are the elbows. Each elbow carries a bend radius, 0 meaning the default.
* **Length:** the polyline's length, with each 90° elbow of radius *r* shortened by 2*r* − π*r*/2.
* **Editing:**
  * *Move segment*: both ends of a segment move by an axis-parallel distance, so its neighbours stretch.
    * It is refused for the first and last segments, which end in connection points.
    * It is refused when a neighbouring segment would not stay axis-parallel.
  * *New bending position*: the segment is divided into thirds and the middle third moves by the given offset, which
    gives four new elbows.
  * *Delete bending position*: the elbow's point is removed, and its neighbours are joined by a straight segment.
  * *Bend radius*: set per elbow. An elbow whose radius is below its part's *minimum bending radius* is reported as too
    tight; the viewport shows it bright blue.
* **Re-routing:** Route keeps a piping run like a free curve, and Free routing again recomputes it.

### Hose lengths

* **After routing, each hose line gets the length of its connection's route:**
  * the connections that carry the hose line's DT;
  * of those that are routed in 3D, the longest;
  * in the hose scheme's length unit.
* **The type code is then written again** through the configurator's write-back (ADR-0109), so it changes whenever the
  routed length does.

## Consequences

* A freely routed connection keeps its own shape, which edits change. The network is unaffected.
* Pipings are orthogonal by construction. Elbow angles other than 90°, snapping and design mode are left out;
  KNOWN-GAPS records them.
* The screw connection point of a fitting placed at a device is not substituted for the device's own point (FLU-034).
  KNOWN-GAPS records it.
