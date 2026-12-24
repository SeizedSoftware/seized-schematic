# ADR-0281: Paths drawn where they run, and the levels of a cable

**Status:** accepted (2026-12-24) · **Spec:** HPRJ-026, HPRJ-052, HWS-003 to HWS-006, HWS-025 to HWS-027, HDOC-061,
HDOC-073 (T14.23) · **Builds on:** ADR-0156 (paths and routing), ADR-0280 (the mouse)

## Context

A routed wire was drawn straight from pin to pin, whatever it was routed through: only its length followed the route.
What lay in a cable tray lay on its axis. A cable's content was tied to the ends of the cable, so a branched end could
not be shown, and a ribbon cable was a round tube. The document tree listed objects by kind and knew no pins, wire ends
or levels.

## Decision

* **`harness_course` derives how each path is seen** from its route, whenever the scene is made. Nothing of it is
  stored, so a conductor taken out of a tray, or an electrical configuration switched, closes the gap by itself.
  * What is in a bundle or cable is hidden by it, unless the bundle shows its true content.
  * What is in a twist winds round its middle. The length of a turn follows from the twist factor, so the drawn wire is
    as long as the counted one.
  * What is in a tray or duct lies in rows from the wall its routing direction names, thickest first.
* **Points of a routed path's own** lie before or behind its organizers; `harness_path.lead_points` says how many lie
  before. They count in its length. Without that number the points a path was drawn with rest until it is unrouted.
* **A level of a cable is a path through the level above it.** `harness_levels` takes an end of one, along points, to a
  pin or a free place, with all that is in it. The drawing command goes on with the open ends once the cable is placed,
  outer levels first; the right button leaves a level where it is. Then Assign wires to pins opens for each part that
  has wires on its grouped pin.
* **A ribbon cable is a band.** `seized_geom::band` bends or folds it at its points. A band can turn sideways only by
  a fold, so a ribbon cable with a folded point runs straight between its points. It narrows behind a branch.
* **The tree is worked out in the core** (`harness_tree`): objects under what they belong to, pins with the wire ends on
  them, wires with their two ends. A pin's row does what the pin does in the view.

## Alternatives considered

* **Storing the drawn course** with the path would need every command that moves an organizer to renew it.
* **Drawing hidden wires inside bundles** costs triangles nobody sees, and a click on a bundle would take a wire.

## Consequences

* A double fold is drawn as two creases over one point; the small square of cable between them is not drawn.
* A conductor that is thicker than its tray is wide sticks out of it, as spec HWS-026 allows cables to overflow.
