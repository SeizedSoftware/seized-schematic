# ADR-0043: Connection properties and connection definition points

**Status:** accepted (2026-11-10) · **Spec:** CON-011, CON-025…032, CON-040…042, CON-044, GED-071 · **Builds on:**
ADR-0037 (connection model), ADR-0042 (connection symbols)

## Context

ADR-0037 made connections data objects produced by the connection update and kept "every property the user or a
definition point put on it" while their pair of ends stays connected. T4.4 brings the properties: designation,
colour, cross-section, length, DT of the cable, function definition, representation type, the end-dependent data and
the line format (CON-026…032, CON-040…042). The spec says:

* Properties are resolved in layers, later overriding earlier: connection points → project defaults → layer →
  terminal targets → potential → piping → signal → net → jumper generation → shield → connection definition point
  (CON shared rules, CON-028).
* Connections are not live; edits to definition points reach them only on update (CON shared rules). Editing a
  placed connection's properties in the navigator writes them to a definition point, placing one if needed
  (CON-026, CON-044). Several definition points on one connection complement or contradict each other; the
  graphically first wins, and a designation of question marks counts as undefined (CON-026).
* DT, function definition and "exchange source and target" reach a connection through a definition point only.
* A definition point is a dynamic connection symbol (CON-011); ADR-0042 put the connection symbols into the special
  library and a class of their own, and handed definition points to T4.4.

## Decision

### A definition point is a special symbol in a class of its own

* The special library gains symbol 7, *Connection definition point*: no connection points, a small diamond, text
  placeholders for designation, colour and cross-section; variant A for vertical lines (texts to the right), B for
  horizontal ones (texts above). Projects whose copy of the library predates it get the symbol with their first
  definition point (`connection_symbol::ensure_symbol`).
* Placed, it is an object of class `connection_definition_point` (the catalog's class), not `connection_symbol`:
  it carries the connection's data under the connection's own keys, which angles and junctions must not list; it
  has no points, so it neither shapes nor blocks a line and is never a target. It is page content
  (`graphics::ELEMENT_CLASSES`) on the new standard layer *Symbol graphic.Connection definition point*, its texts
  on *Property placement.Connection data*, drawn like a component through its arrangement (so the Display tab,
  saved arrangements and direct editing work as for components).
* It lies on a line when its insertion point is on the segment within 1 µm. Placing snaps it onto the nearest line;
  a drag places one on every line it crosses (CON-027).
* What it gives is `connection_data::definition_point_keys()`: the inherited data, the function definition, the DT
  blocks (the cable or conduit) and the line format; its `valid_data` mode filters them (all data, no designation,
  only the designation).

### The update owns a placed connection's data

* Each wanted connection carries its **course** (the autoconnect lines it runs along, from tracking, or for a
  point-wired net the shortest way through the net) and the definition points on it, graphically first first
  (higher, then further left).
* `connection_data::resolve` resolves, per key, from the project defaults (CON-042) and then the definition points:
  the first point giving a value wins; for the designation one of question marks only counts only if no point gives
  a real one. A point's value keeps its own unit: a length from a point without a unit takes none from the
  defaults. Keys only a definition point gives (DT, function definition, representation type, exchange flag) are
  never taken from the defaults.
* The update writes the result onto the connection and **removes** every resolvable key no layer gives: a deleted
  definition point takes its data off the connection. Derived values follow: the colour's multilingual name from
  the project's colour table (CON-030; an unknown code is kept in the source language) and the length in the
  project's length unit (CON-031). A definition point's function definition overrides the one from the connection
  point type; its representation type, unless "not defined", overrides the derived one (CON-040).
* The exchange flag on a placed connection is therefore a result, read-only on the connection. *Exchange source and
  target* (CON-025) writes on the connection's first definition point (placing one in the middle of its first line,
  in the variant matching the line, when it has none, CON-044): the flag turned round and the end-dependent pairs
  swapped from the values the connection has now. A point taking only its designation refuses.
* Definition points join the page fingerprint after the parts of T4.2 and T4.3 (id, place, valid-data mode, every
  key they give), only when the page holds any, so no page goes stale with this change. The project defaults and
  tables reach connections on the next update of their page; Shift regenerates every page (ADR-0037).
* Line format (CON-041): the scene draws a line with the layer, colour, thickness, line type and pattern length its
  connection's definition points give (`connection::line_formats`), else the connections layer's.

### Units, tables and defaults are project settings

* Length units (mm … km, ft, yd, inch, mil, with the synonyms of CON-031) and cross-section units (mm²/sqmm, AWG,
  mm, kcmil/KCM, MCM, inch, µm, µm², "as in project", undefined) are integer choices on the connection keys; the
  project's own length and cross-section units are settings.
* The colour table (code, multilingual name, display colour) and the cross-section table (value, unit) are hidden
  project settings edited in their own dialog, delivered with the IEC 60757 colours and the common mm² and AWG sizes.
  The dialogs of a property only pick from them.
* The electrical defaults of CON-042 are project settings under *Connections/Properties*; the variant of definition
  points placed by hand per page type under *Connections/Default symbols* (CON-044).

## Alternatives considered

* *Definition points as `connection_symbol` objects:* every junction would list the connection's properties in the
  property panel and table editing, and the class would mix objects that shape lines with ones that sit on them.
* *Properties set on the connection kept unless a layer overrides them:* a deleted or emptied definition point would
  leave its data behind, and connections would hold values no definition point shows. The spec routes every edit of
  a placed connection through a definition point, so the update can own the data.
* *Definition points assigned to the line nearest them, wherever they are:* a point moved off a line would silently
  attach elsewhere; requiring it to lie on the line keeps it with its connection and leaves it inert when the line
  goes (CON-001: the definition point remains).

## Consequences

* Reports, numbering and the navigator read connections only; they never resolve layers themselves.
* Later layers slot into `resolve` in their place: potentials and signals (T4.7), terminal targets (T4.14), jumper
  generation (T4.15), shields (T4.20), nets and piping (Phase 7). Editing a connection in the navigator (T4.5) uses
  `definition_point::for_connection` to find or place the point it writes to.
* Remainders: the connection's own properties dialog and exchanging from the navigator (T4.5), definition points
  from numbering (T4.13, done: ADR-0051) and cable definition lines (T4.20), block editing of several definition points (T4.27),
  derived and potential-type layers (T4.7), the part number of the defaults (Phase 5), translating colour names
  (Phase 6), fluid trades and net definition points (Phase 7), routing (Phase 8).
