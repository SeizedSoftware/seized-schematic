# ADR-0238: Entering the 3D routing network opposite the connection point

**Status:** accepted (2026-12-23) · **Spec:** RTE-003, RTE-013, RTE-023, RTE-024, RTE-025, RTE-027, P3D-035 (T14.9) ·
**Supersedes:** in ADR-0121, how connection points enter the network; in ADR-0133, the entry distance · **Builds on:**
ADR-0136 (what an elbow takes off a length)

## Context

A connection entered the routing network at its nearest node. A duct has nodes at its ends, its middle and its junctions
only, so a wire went along the free air to the middle of the duct, and back: two devices 10 mm apart got 613 mm. No wire
could be cut to such a length. The owner decided on 2026-12-23 that wires enter a duct opposite the device, though the
lengths of existing projects change when they are routed again.

The pilot cabinet showed a second cause: a device placed from the 3D mounting layout navigator did not use its part's
connection point pattern. The part reference is on the schematic function, not on the 3D item, and the project's copy of
the part came without the pattern.

## Decision

### Where

* **A connection enters a duct, a manual path or a curve at the place nearest its connection point**, and the path is
  split there. Wiring cut-outs, clamps and routing ranges are entered at their ends, as before: a wire goes through them.
* **The point's direction chooses the path.** Of the paths within 45° of it the nearest is taken, else the nearest of all.
  * The direction is the point's routing direction (up, down, left, right, seen from the front of the device).
  * An automatic one is the direction in which the wire leaves. Where that is out of the front, the designation decides:
    odd up, even down (RTE-025).
  * When the preferred paths do not lead to the other end, the nearest ones are tried. A direction never leaves a
    connection unrouted (RTE-003).
* **A forced entry point** (RTE-023) is entered opposite the source point whatever the direction, and comes first in the
  track.
* A connection that crosses a duct without running along it has the duct as its track, so it counts in the fill.

### How the wire gets there

* **At right angles by default (RTE-027):** out along the point's direction until level with the duct's centre line, then
  across to it.
* **When the duct lies beside or behind the direction,** the wire first leaves the device by the *entry distance*
  (RTE-003): 10 mm, or the minimum bending radius of its part where that is more; at most half the clearance to the
  duct; at least half its own diameter.
* **Diagonally** from the cross-section on that the project setting *Diagonal connection form from cross-section* gives
  (0, the default: never). Pipes are not affected.

### What else counts

* **Minimum bending radius** (project setting, off by default): each perpendicular bend takes off 2r − πr/2, as an elbow
  does. A bend with less room than r is as wide as fits. Other bends, and connections whose part has no radius, are not
  corrected.
* **The additional length** of the pattern's point, else of the pattern, is added at each end, as in the topology
  (CAB-051).
* **The length given for a manual path** (RTE-013) replaces its geometric one; a connection that uses part of the path
  gets that part of it.
* **A specified track (RTE-024)** passes each path from end to end, but joins it where the connection already is on it and
  leaves it where the next path or the target lies on it. Otherwise specifying the duct a wire is in would send it to
  the duct's end and back.

### Connection point patterns

* The pattern is that of the first part with one: the 3D item's own part references first, then those of its device's
  functions.
* Storing a part in the project stores its pattern, and synchronizing the part renews it. A project whose parts were
  stored without patterns gets them with *Synchronize parts*, or when a part is used again.

### Existing projects

* Nothing is recalculated when a project is opened. Lengths change with *Route*.
* The recorded signature of a network includes the entry rule, so the networks of existing layout spaces show as outdated
  until they are routed or generated again.

## Alternatives

* **More nodes along each duct** (every 10 mm, say): lengths stay wrong by the spacing, and the network grows with the
  length of the ducts instead of the number of wires.
* **Splitting the ducts at every device when the network is built:** the network would depend on the devices, so moving a
  device would make it outdated.

## Consequences

* The network itself, its signature's aids and the harness routing that shares its search are unchanged. Each connection
  routes on its own copy, split at its two places.
* The straight way across is measured even where a device is in it: a wire that must go back past its own device is
  longer than calculated. Set the routing direction, or draw a routing path.
* Terminals follow the designation rule like other devices; their internal and external sides are not told apart yet.
* *Generate* clears the outdated marker without routing, as it does after any other change of the network.
