# ADR-0243: Routes, routing aids, pipes, nets and busbars with the mouse

**Status:** accepted (2026-12-24) · **Spec:** RTE-007…011, RTE-014…018, RTE-020…024, RTE-026, RTE-029…032, MFG-046, FLU-034, FLU-044 (T14.10) ·
**Builds on:** ADR-0133 (routing aids), ADR-0135 (busbars, nets, bundles), ADR-0136 (free routing), ADR-0236 (mouse commands), ADR-0242 (route control)

## Context

Routing aids, forced entries and bends were made from typed coordinates in the layout space navigator. The 3D view had
commands that pick (ADR-0236), but only for points, faces, edges and items, with a fixed number of steps.

## Decision

* **One command, `Command::Wiring`, carries all of them** in a module of its own. It says what its steps pick, and the
  tools of the 3D view ask it instead of a fixed list, because a curve and a choice of several paths have no fixed
  number of steps. The space bar, or **Finish**, ends those.
* **What can be picked is worked out once per change of the project**: the lines wires run along, the grips of a curve,
  range or pipe, and the unrouted wires the wiring manager lists.
* **A grip moves along one arrow at a time**: point, arrow, place. The place is caught by snap points, projected onto
  the arrow, and by the grid, or is a typed distance. X, Y and Z change the arrow.
* **A running command keeps its keys.** O, G, B, X, Y, Z and the space bar belong to it while the mouse is over the view,
  even if a shortcut of the program uses them.
* **Routing aids are always drawn and can be clicked.** A wire comes before the path under it, and that before the item
  behind it. A click on a wire selects its connection in the navigators.
* **Their shape has a dialog of its own** (tabs Curve and Format), since a list of points does not fit the property list.
* **An accessory takes its part with it.** A clamp, tie or protection with a part owns a device with the next free tag,
  so that the part is in the bill of materials and goes when the accessory is deleted. The part gives a clamp its size
  and a tie or protection its limits, two new properties of parts.
* **In the routing path view a path without a filter counts as open to every connection.** It stays highlighted when the
  view is limited to some values.
* **The fill capacity is worked out when asked**, not with every redraw: it needs the network, which is slow in a large
  cabinet. Ducts turn see-through and show a coloured floor, manual paths a see-through cuboid of their cross-section.

### Nets, busbars and bundles

* **Bridges, jumpers and other fixed connections join points into blocks.** Optimising a net joins blocks, not points, and
  leaves the fixed connections alone.
* **Chains are measured through the ducts for nets of up to 40 points**, and as straight lines above that: routing every
  pair of a large net takes too long.
* **Nets above the maximum are skipped** and listed in the system messages.
* **Manual optimisation colours the net's items** (red open, yellow one wire, green two) and shows the others
  transparent, hidden ones of the net too. An item with several net points lists them at the click.
* **A phase busbar without a 3D macro asks for its size when it is picked up**, proposed from the points it joins, and
  lies down on those points when it is placed near them.
* **A bundling scheme is a filter, a sorting and a new-bundle criterion, each a scheme of its own**, edited in the
  program's filter editor and in one dialog for criteria. The grouping sign criterion orders enclosures before mounting
  panels.
* **Commands that take items run on the selection, else on the next frame dragged**: free routing and phase busbars.
  Escape or another command ends the wait.
* **A clamp whose part has a 3D macro is an item with a device**, not a cuboid. A 3D macro holds the routing paths saved
  with its items, and the network takes a path that belongs to an item.
* **A wiring comb may take its section and opening from an outline.** The cut-out lies under a surface of the comb,
  "Wiring comb front", moves with it, and has a tag of its own below the comb's.
* **While a cut-out is resized, the view shows how far each side is from its neighbour**, else from the edge of the panel.
* **An elbow has an angle and a radius of its own.** It moves along the segment before it, and the segment
  after it still ends where it did.
* **Tubes at a device with a screw connection leave at the fitting's points**, one each, in the order the connections
  were made, so that routing again changes nothing.
* **A hose line has a type code before it is routed.** The length is left out until then, and no project part is made.

## Consequences

* The typed fields for routing aids in the navigator are gone. It lists the aids, selects them and opens their
  properties and filters.
* A command that needs the project's state for its steps can be added in the same way.
