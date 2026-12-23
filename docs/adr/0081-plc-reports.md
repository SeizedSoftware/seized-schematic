# ADR-0081: PLC reports

**Status:** accepted (2026-11-14) · **Spec:** RPT-016, FDEF-052, PLC-003, PLC-010, PLC-024 ·
**Builds on:** ADR-0040 (PLC model), ADR-0067 (report pages), ADR-0080 (connection and cable reports)

## Context

T5.24 adds the PLC reports. FDEF-052 defines three PLC form types: the PLC diagram, PLC card overview and PLC
address overview. RPT-016 describes them as the reportable connection points per card, the cards with their
addressing, and the addresses. The potential overview, the plan's other report here, was already resolved in
T5.23 (ADR-0080).

## Decision

* **Resolvers** live in `report_plc.rs`, called from `report::records` after the connection resolvers.
* **Points per card.**
  * A point belongs to its device's card (PLC-003). `plc::cards` finds every card in one pass, by the same rule
    as `plc::card`: the main box, else the first. It is shared with `card`.
  * Points of no card are not reported.
  * A point drawn on a schematic page and again on an overview page is one point (PLC-010), so overview
    representations are left out.
  * Points sort by plug and connection point designation; cards sort by DT.
* **Records.**
  * *PLC diagram*: one record per point. The card is the header, with its parts and its bus ports as
    communication units. The record also holds the point's connections and their targets, and the sensor or
    actuator that target tracking reaches (PLC-024).
  * *PLC card overview*: one record per card. Its points are indexed, and each point's sensor or actuator sits at
    the same index.
  * *PLC address overview*: one record per point with an address.
* **Editing PLC data from reports (PLC-010).** Report texts remember the point they were read from (ADR-0078).
  A global edit opens the point's component dialog, which already passes the change to the point's other
  representations (`plc::sync`).

## Consequences

* The planning objects of the PLC address overview, and the PCT loop and pre-planning elements of all three
  types, go with pre-planning in Phase 8, as for the other reports.
* The plan's "bus overview" is no report type of the spec: neither RPT-016 nor FDEF-052 has one. The PLC address
  overview stands in its place.
