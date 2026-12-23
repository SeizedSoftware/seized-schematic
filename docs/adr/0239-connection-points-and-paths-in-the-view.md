# ADR-0239: Connection points and routing paths in the 3D view

**Status:** accepted (2026-12-23) · **Spec:** P3D-035, PART-028, RTE-012, RTE-013, RTE-019, UI-012 (T14.9) ·
**Builds on:** ADR-0121 (the network), ADR-0235 (picking), ADR-0236 (commands of steps), ADR-0238 (entering the network)

## Context

Wire lengths follow the connection points and the paths, so both have to be easy to see and to correct. Until now their
coordinates were typed into the layout space navigator, and nothing showed how a placement's points differ from its
part's.

## Decision

* **Four commands** in the menu *Routing* above the view, made of steps like all others:
  * *Draw routing path* goes on from the end of the last path until Esc.
  * *Routing path properties* picks a path; its length and cross-section are edited in the properties dialog.
  * *Define connection point* takes the wires' direction from a face and the position from a point. *Change connection
    point direction* takes the point, or an item for all of its points, and a face.
  * Offsets in X, Y and Z are added to what is picked. Three typed numbers are a point: of the item for a connection
    point, else counted from the first pick.
* **Paths are caught through the ducts.** The snap points of automatic paths lie inside their duct, where the usual
  check for what is in front would refuse them. While a path is drawn or picked, all paths and their snap points are
  drawn over the scene and the nearest within reach counts, hidden or not.
* **The table compares, it does not link.** A row is as the part, changed, on the part only or on the placement only.
  Points match by what identifies them: designation, plug, bus interface, level and internal/external index. The state is
  computed whenever it is shown and never stored.
* **Without a local pattern only the identifying values can be edited.** They are stored at the placement, keyed by what
  the part calls the point, so the part's geometry still reaches every placement. When the part no longer has the point,
  the entry is without effect.
* **Adapt connection point pattern** makes the pattern local. Where several rows have the designation of a point of the
  schematic device, those on a level the device does not have it on go; other rows stay, because the spec removes only
  contradictory ones. Points only the device has are added without a position.
* **A point without a position lies where its designation puts it:** odd ones at the top, even ones at the bottom. An
  empty field in the table is no value, not 0.
* **Generate connection point pattern** writes `New_<n>` into the parts database and opens it there. The project is not
  changed: which parts get the pattern is decided in the parts database.
* **The marker "~" in the main status bar** looks at all layout spaces, not only the open one, and is computed once per
  revision of the document. *Generate routing path network* takes the layout spaces chosen in the navigator, else the
  open one, and reports them together. A layout space with several separate networks is named, because wires do not get
  from one to another.
* **Column schemes have one implementation** (`column_schemes`) for the plug table and this one.

## Consequences

* Points outside the item's own box are accepted with a note, since a part's box can be smaller than the device.
* The names of the points are drawn only when the view is near enough to read them; the one under the mouse shows its
  plug and designation at any distance.
* Several points are not moved together: each is defined again or edited in the table.
