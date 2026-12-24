# ADR-0133: Routing aids

**Status:** accepted (2026-11-20); the entry distance superseded by ADR-0238, clamps and combs extended by ADR-0243 · **Spec:** RTE-003, RTE-007, RTE-011, RTE-014…017 (T8.17) · **Builds on:** ADR-0121
(the 3D routing network)

## Context

The routing network (ADR-0121) is built from paths. Duct centre lines and manual paths are split at the nodes that
lie on them. Routing takes the shortest track between the nodes nearest a connection's ends.

T8.17 adds aids that must take part in this:

* curves with control points (RTE-014, RTE-015);
* routing ranges, volumes crossed directly or orthogonally (RTE-016);
* wiring cut-outs through a panel, adding an extra length per connection (RTE-017);
* routing accessories: clamps that guide, and ties and protections whose bundle diameter must fit (RTE-007);
* wiring combs, which bring their cut-outs with them (RTE-011);
* the entry from a point near an item into the network (RTE-003).

## Decision

* **All aids are objects under their layout space.** Each one contributes paths to the network, keeping its id as the
  paths' source, so tracks list it like a duct.

### Curves

* A curve stores its points (start, control points, end). Each point has a position, a gradient and a bending factor.
* **The shape is a cubic Hermite spline.**
  * The tangent at a point is its gradient times its bending factor.
  * A zero gradient takes the Catmull–Rom direction from its neighbours.
* Each segment is sampled in 8 straight pieces; these are the curve's paths.
* A negative bending factor is refused.
* **Editing:**
  * add a control point at the curve parameter nearest a given point;
  * move a point;
  * align an end tangentially: its gradient becomes an edge's direction, reversed on request.

### Routing ranges

* A range is a cuboid (frame, width, height, depth). Inside it, any two points are joined directly.
* The project setting *orthogonal routing ranges* (RTE-027's type) measures along the range's axes instead, which is
  never shorter.
* Routing adds the connection's ends as nodes when they lie in a range, joined to every network node in the same
  range and to each other. Ranges therefore take part only where ends or paths meet them.
* Edges through a range carry its id, so the track lists it (RTE-016).

### Wiring cut-outs

* A cut-out is a cuboid on a panel face. It contributes one path through it, along its centre line from 10 mm in
  front of its front face to 10 mm behind its rear face.
  * A panel is thinner than the network's merge tolerance, so a path inside it alone would collapse into one node.
* Its *extra length* (or the project's default, 2 mm, when empty) is added once per connection whose track passes it.
  This happens before the global extra length (RTE-028).

### Accessories

* A **clamp** is a cuboid contributing one path along its length, like a cut-out without extra length.
* A **tie** sits on a path or curve. A **protection** covers paths or curves from start to end. Both have a minimum
  and maximum bundle diameter.
* The bundle diameter of the connections routed through the host is √(Σ dᵢ²), the diameter of a circle with the
  wires' total cross-section area.
  * A check reports a tie or protection whose bundle lies outside its limits.
  * Connections without an outside diameter (RTE-007 needs it on the part) are left out of the sum and named in the
    message.

### Wiring combs

* A comb is a length-variable item (kind "wiring comb").
* Placing it also places a wiring cut-out on its front surface, as its child, so the comb's cut-out takes part in
  routing.

### Entry distance

* A connection enters the network whatever the clearance. There is no 10 mm minimum to fail on, so a point 8 mm from a
  duct routes (RTE-003). ADR-0238 says where it enters and how far it leaves its device first.

## Consequences

* Each aid is one more path source. Signature, outdated marker, tracking and track specifications work for them
  unchanged.
* The bundle check is a heuristic. It ignores fill factors and is stated in the message.
