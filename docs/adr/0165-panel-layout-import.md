# ADR-0165: Panel layout import

**Status:** accepted (2026-11-24) · **Spec:** HWS-051 (T10.60) · **Builds on:** ADR-0119 (the 3D scene model),
ADR-0120 (part models), ADR-0157 (the integration hub)

## Context

A harness workspace can show the control cabinet its wires run into. The schematic project's layout spaces hold
it: enclosures, mounting panels, rails, ducts, busbars, routed connections and devices, each a function with a
transform relative to what it is mounted on (ADR-0119). The import is one way and only from a project: the
exchange file carries no layout. Terminals and other connectable objects become native harness parts that wires
connect to. Everything else is geometry to route around and look at.

A re-import adds what the layout gained and removes what it lost. The enclosure always stays. The user may have
moved the enclosure in the harness, and new parts must land where they belong relative to it.

## Decision

* **Non-native geometry is its own class.** A `harness_panel_space` under the 3D document stands for a layout
  space. Its `harness_panel_item` children are enclosures, enclosure parts, mounting panels, rails, ducts, busbars
  and routed connections. Each holds:
  * the source object's id;
  * its kind;
  * its model hash, the model copied into the harness project's model store;
  * a routed connection's polyline.

  They are not placements: they have no part, no pins and no bill-of-materials entry. Library-part logic never
  sees them.
* **Transforms follow ADR-0119.** An enclosure keeps its own transform, under the same keys as a placement, so
  Move and Rotate treat it as rigid. Every other item keeps its transform relative to its enclosure, and its world
  transform is derived. Moving the enclosure moves its geometry without touching it.
* **Devices are native placements.** A terminal, connectable object or special component whose part is in the
  project becomes a placement. It carries:
  * the source id and space;
  * the hub key (its full device tag), so the hub shows it placed;
  * a simple constraint making it a slave of its enclosure (HWS-051), so the enclosure moves it too.

  A part the project lacks is stored from the open library first. A device whose part is in neither is reported and
  not placed. What the source says of a placed device (its name, function text, harness and accessories without
  graphics) is set as for one placed from the hub; labels stay unplaced.
* **Wires follow their devices** (amended 2026-12-24, T14.23). The first and last control points of a wire or cable
  between devices a layout space placed are slaves of those devices, so moving the enclosure takes them along.
* **One import.** The layout spaces are chosen on a tab of the hub's data filter, beside the wire harnesses, and both
  come in with one step for Undo.
* **Re-import works by source id, per layout space.** An item already there stays where it is. A new one is placed
  through the enclosure's current transform, composed with its transform relative to the enclosure in the layout.
  An item the layout no longer has, or whose kind is no longer imported, is removed. An enclosure never is.
* **Visibility is per enclosure.** The enclosure's Advanced section hides kinds: enclosure parts (with the
  enclosure's own body), mounting panels, rails, ducts, busbars and wires. The viewport draws no transparency, so
  hiding the body is how its content shows.

## Alternatives considered

* **Import everything as placements of generated parts.** Every geometry would then need a stored part. It would
  appear in parts lists, the bill of materials and the tasks list as something to replace. The spec calls the
  geometry non-native for exactly this reason.
* **Store world transforms and move content explicitly.** Moving the enclosure would then rewrite every item. It
  would also need a constraint per item, while the derived transform already does the job without one.

## Consequences

* The enclosure is the one panel item Move, Rotate and the anchor rules handle; the rest follow it.
* Models are copied once per hash into the harness project, so the harness project stands alone without its
  source.
