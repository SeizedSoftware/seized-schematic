# ADR-0121: The 3D routing network

**Status:** accepted (2026-11-20); how connection points enter the network superseded by ADR-0238; defining, showing and storing them and the network's marker extended by ADR-0239 · **Spec:** P3D-035, RTE-012, RTE-013, RTE-019, UI-012~, PART-028~ (T8.7); RTE-001…028
(T8.8, T8.9) · **Builds on:** ADR-0110 (topology routing), ADR-0119 (3D scene model), ADR-0128 (device logic)

## Context

Wires run in an enclosure through ducts and along drawn paths. Routing (T8.8) finds each connection's track through
a network of paths, from one device's connection point to the other's.

T8.7 provides three things:

* the connection points, with their positions and directions;
* the paths;
* the network that joins them.

The network must follow every edit of ducts and paths without the user managing it. The spec still has an explicit
"Generate" command, and a marker that says when the network is out of date.

## Decision

### Connection points

* **Where they come from:**
  * **The part's connection point pattern (default):** the points are read through the part reference. They stay
    linked to the parts data, so a change in the catalogue reaches every placement.
  * **A local pattern:** a placement with the *local connection point pattern* flag holds its own copies. These are
    children of class `connection_point_pattern_point`, with the same keys as the catalogue pattern. Ticking the flag
    copies the part's points; unticking it removes the copies, so the part's points apply again (P3D-035).
* **Commands:**
  * Defining a point graphically adds a local point. It switches the flag on, copying the part's points first.
  * Changing the routing direction of devices sets every point's direction. It also switches the flag on (P3D-035).
* **Coordinates:**
  * A point's position and vector are in item coordinates.
  * Its world position and direction compose through the item chain (ADR-0119).
  * The vector is normalized when it is used, so relative weights such as X = 0.5, Z = 1 give its angle (P3D-035).
* **Display (RTE-012):** a red cuboid at each point and a red arrow along its direction. The scene builds both from
  the point frames.

### Routing paths

* **Manual paths** are stored objects of class `routing_path3d`, children of their layout space, with:
  * the start and end in layout space coordinates;
  * an optional cross-section;
  * an optional length that overrides the geometric one (RTE-013).

  Their snap points are their ends and middle.
* **Automatic paths are derived, never stored:** each wire duct's centre line runs along its length (RTE-019).
  * Ducts whose ends lie within the project's *distance tolerance for adjoining wire ducts* (default 5 mm) are joined.
  * A duct that ends at another's side is joined to it when the gap between the two ducts lies within the same
    tolerance: a path of the ending duct runs on to the other's centre line, which is half a duct width away.
  * An open duct end gets a short transverse path, so connections can enter there.
* **Routing ranges, wiring cut-outs and curves** join the network under the same rules once their tasks add them
  (T8.10, T8.11).

### The network

* **It is built from the layout space by a pure function:** nodes are path ends and snap points, edges are path
  pieces.
  * Nodes within the tolerance of each other merge into one.
  * A path end that lands on another path's middle snap point splits that path there.
* **It is cheap to rebuild,** so it is never stored.
* **The layout space stores the signature of the routing aids the network was last generated from.**
  * The signature is a hash of every duct's and path's geometry, and of the tolerance.
  * *Generate routing path network* records it, and *Delete automatic routing paths* clears it.
  * The main status bar's routing-network marker (UI-012) shows when the open layout space's current signature differs
    from the recorded one. This keeps the spec's explicit command and marker, which tell the user when to check.
  * Routing (T8.8) rebuilds from the current state whatever the marker says, so it never uses an outdated network.
* **Connection points enter the network** opposite their position (ADR-0238), no longer at the nearest node.
* **Routing reuses ADR-0110's shortest-path search,** with connection filters and manual track specifications, on this
  graph. 3D routing connections are derived objects with the same length and track keys as topology routing
  connections (T8.8).

## Consequences

* Moving or deleting a duct or path never leaves a stale network to route on.
* The routing-network marker is a comparison of two hashes per frame; it is cheap.
* *Generate connection point pattern* (PART-028) writes the local points of a placement into the parts database as a
  new pattern named New_<n>. It needs the parts database open, as other parts commands do.
