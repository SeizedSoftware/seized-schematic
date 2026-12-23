# ADR-0134: Route control and fill capacity

**Status:** accepted (2026-11-20) · **Spec:** RTE-018, RTE-022, RTE-023, RTE-025, RTE-026, CON-014 (T8.18) ·
**Builds on:** ADR-0121 (network), ADR-0133 (routing aids)

## Context

Routing (ADR-0121) takes the shortest track through every path of the network between the nodes nearest a
connection's ends. A routing track specification (RTE-024) forces paths to be passed in order. Every network edge
carries its source: a duct, a manual path or an aid.

T8.18 adds the following:

* **Connection filters (RTE-018):** a duct or aid carries a list of allowed values of one connection property. A
  specification overrides the filter.
* **Routing connections inserted between two points (RTE-022):** they have no counterpart in the schematic, and a
  check run reports that.
* **A forced entry duct or aid (RTE-023).**
* **The routing direction (RTE-025):** written to the routed connection.
* **Fill capacity of ducts and paths (RTE-026):**
  * computed from the routed wires' outside diameters;
  * shown in three colours against a limit and an alert value.
* **Mechanical feedthroughs (CON-014):** checked for a valid counterpart. Point logic already has the point kind and
  its transfer target (FUN-007).

## Decision

* **Filters:**
  * The project setting *connection filter property* names the connection property compared (by default the
    connection colour).
  * A duct, manual path or aid with a non-empty *connection filter* (comma-separated values) is usable only by
    connections whose property text equals one of them.
  * Routing removes the other sources' edges from the connection's network, unless the connection has a
    specification.
* **Entry point:**
  * A connection's *entry point* names a duct or aid.
  * Routing then enters the network at the node of that source nearest the connection's source point. The track
    begins with it.
* **Direction:** routing writes the routing direction of the source point (from its pattern or local point,
  P3D-035) to the routing connection.
* **Inserted routing connections:**
  * A connection is created between two function points unplaced (on no page) and flagged *inserted in 3D*, then
    routed.
  * Check rule 24004 reports it until it is placed in the schematic, which clears the flag's meaning: placed
    connections are not reported.
* **Fill:**
  * A duct's available cross-section is its profile's width × height.
  * A manual path's is its *routing path cross-section*, or else that of a duct it shares a node with.
  * Consumption is the sum of the wire cross-sections π·d²/4 of the connections whose track contains the source.
    Connections without an outside diameter are counted as missing.
  * States: red at or above the limit (project setting, 80 %), yellow at or above the alert value (70 %), green
    below.
  * Ducts with a state are coloured in the 3D view while fill capacity is shown.
* **Feedthroughs:** check rule 24005 reports a mechanical feedthrough point whose number of targets is not 1, or
  whose transfer target is not a mechanical feedthrough point of the same function naming it back.

## Consequences

* Filters and entry points are per-connection network edits. The stored network and its signature are unchanged.
* Fill counts every wire as a solid circle. It ignores duct dividers and filling factors.
