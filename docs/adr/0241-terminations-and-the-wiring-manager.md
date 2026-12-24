# ADR-0241: Terminations by technical data and the live wiring manager

**Status:** accepted (2026-12-23) · **Spec:** RTE-004, RTE-006, PART-028 (T14.10) ·
**Builds on:** ADR-0122 and ADR-0137 (wire fabrication), ADR-0238 (routing)

## Context

Routing took a crimp's part only from the part numbers typed into the connection point pattern, checked nothing but the
cross-section, and left a line of English text. The wiring manager was a fixed table that had to be told what to list.

## Decision

* **What a part is follows from its data.** A part with a sleeve length is a sleeve, one with crimp contact data or in
  the product subgroup *Crimp contact* a contact, one with a minimum or maximum conductor cross-section and no product
  group of its own kind a cable lug. The parts database has no property that says so.
* **The pattern's part number wins.** Without one the parts of the project, then those of the parts database, are
  matched: sleeves by cross-section or AWG and the length nearest the point's stripping length without exceeding it,
  cable lugs by the narrowest range, contacts by the contact type, version and plug diameter of the device's own part.
  A part chosen from the parts database is stored in the project with the routing step.
* **Permissible conductor types** is a number in the pattern. Its digits are the conductor classes permitted (IEC 60228:
  1, 2, 5, 6), so 125 permits 1, 2 and 5; empty permits all.
* **Each fault is a check rule** (24006 cross-section, 24007 conductor class, 24008 number of wires, 24009 no part,
  24010 no track). Routing stores the first one's number and arguments, so the list shows it in the program's language
  and a check run finds the same faults.
* **The cross-section is compared in mm²**, converted from the connection's own unit. A value without a unit of its own
  counts as mm².
* **Exported** means that a machine has the wire as it is now; a change makes it *Routed* again. **Non-exportable** is
  what the chosen machine's scheme would refuse, worked out before any export.
* **The manager follows the selection made last**, wherever it was made, and computes its rows again when the project,
  the settings or that selection change. For a layout space it lists the connections with at least one end placed there.
  Connections with neither end placed appear for a device, a page or the entire project.

## Consequences

* A contact is only chosen for a device whose part carries contact data; otherwise a crimp takes a sleeve.
* The first part reference of a connection that is not allocated to an end is its wire: diameters and bending radii no
  longer come from a sleeve.
