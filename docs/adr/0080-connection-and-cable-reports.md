# ADR-0080: Connection and cable reports

**Status:** accepted (2026-11-14) · **Spec:** FDEF-048, FDEF-049, FDEF-050, FDEF-051, MD-032, MD-033, MD-049, CAB-009, CAB-019, CON-033,
GED-059, MD-045, NUM-001, RPT-018, RPT-021, RPT-028, TRM-027 ·
**Builds on:** ADR-0067 (report pages), ADR-0079 (terminal and plug reports)

## Context

T5.23 adds the six connection and cable report types: the connection list, device-connection diagram, cable diagram,
cable overview, cable-connection diagram and potential overview. Their forms' elements are in `form_elements.toml`
(FDEF-048, FDEF-049). The terminal reports already know a connection's sides, cables and last target (ADR-0079).

## Decision

* **One resolver module**, `report_connections.rs`, called by `report::records` after the terminal resolvers. It
  reuses `report_terminals`' side, cable index and last-target helpers rather than a second copy.
* **Records:**
  * *Connection list*: one record per connection, placed or not (CON-033), sorted by source DT, then point. It
    holds the devices and parts at both ends, the cable (a connection carrying a cable DT, CAB-002) and the
    connection's own stored part.
  * *Device-connection diagram* (MD-033): one record per function with connection points of each device. Terminals,
    pins, cables and shields are excluded because they have reports of their own. The device is the header, and
    each side's targets are traced through terminals to the last target, as in the terminal-connection diagram.
  * *Cable diagram*: one record per cable connection, in the cable's order (CAB-010). The cable and its parts are
    the header.
  * *Cable-connection diagram*: the same rows, with each end's target and last target as the internal (source)
    and external (target) side.
  * *Cable overview*: one record per cable, with the devices at the cable's source and target (CAB-007).
  * *Potential overview*: one record per potential name the project's potential definition points define
    (CON-049). The potential is its defining point, the graphically first. A potential with no connections is
    still listed.
* **Cable connection ends (CAB-009, RPT-021)** come from one function, `cable::connection_ends`, which the Edit
  cable dialog and the cable reports share. With the cable's *use connected devices*, pin ends are skipped for the
  functions behind them. Then an end that is the cable's source becomes the connection's source; any other
  connection stays as drawn. A project setting turns that last step off for reports, so each connection shows its
  own source and target. This is separate from CAB-007's *take the cable's ends from the first connection*, which
  decides the cable's own source and target.
* **Restricting cables (RPT-021)**: a project setting leaves out cables with fewer connections than its value,
  as with strips and plugs. 0 restricts nothing.
* **Suppression and own forms (CAB-009, RPT-028)**:
  * a cable's *no output to …* flags keep it out of the cable diagram, overview or connection diagram;
  * its *cable diagram form* and *cable connection diagram form* override the report's form, through the same
    `Record::form` path as strips and plugs.
  * `report::own_forms` gathers strip, plug and cable forms for the app.
* **Use source/target (RPT-018)** is a page-sorting option of the cable diagram, cable overview, cable-connection
  diagram and connection list. Items carry the identifiers of their ends (`Item::ends`): the cable's source and
  target, or the connection's own ends. With the option set, an item sorts once under each distinct end scope,
  so a cable whose ends lie in different structures appears in both blocks. Other items sort as before.
* **Lengths and blanks (CAB-019)** need nothing new. The report context already writes the project's cable length
  unit after a length entered "as in project", and the *cross-sections / lengths with blank character* settings
  already format the combined properties.
* **Function texts in reports (GED-059).** Each level of a multi-level terminal is a terminal function of its
  own, and a connection list's target is that function, so its automatic function text is already the level's.
  Device tag lists and parts lists use only the main function's text: a derived function property,
  *function text of main function*, gives it for any function of the device. When the device has no main
  function, it is the function's own text.
* **Connection designations (NUM-001)** are connection properties. The connection list, cable diagram and
  connection-diagram elements are connections, so a placeholder reads them like any other connection property.
* **Form positions (TRM-027, MD-032).**
  * Each connection point has a form position, A–D, as a point-logic row (`connection_point_logic_form_position`,
    absent from the spec's catalog, so it is a built-in property).
  * Unset, it is A for external points and B for internal ones. *Assumption:* the spec gives no default, but its
    combined positions, "A and C" and "B and D", pair the positions by side.
  * It can be edited in the logic dialog and in the Connections tab. "Terminal: Swap internal/external" swaps the
    first two points' form positions with their sides.
  * In terminal and plug diagrams, the *via form position* connection, cable and target elements index each
    connection by its point's form position: index 3 is the connection at C.
  * The *via form position* cable chart placeholders choose their positions, A–D or a combination, with none
    meaning all four. Each choice is a chart of its own, built like the side charts from the connections at those
    positions, and stored as `…_via_form_position/<mask>`. `PlaceholderText::record_element` names it.
* **Multi-step connection diagrams (MD-033).** In the terminal-connection, pin-connection, device-connection and
  cable-connection diagrams, the index of a `_level_1_3` element is the step, not the n-th direct target.
  * Step 1 takes a side's first connection to its target. A terminal or pin target is passed from the side it was
    reached on to its other side, by its first other connection. Tracking stops at any other device, and at a
    target met before, so an unjumpered PE terminal is not repeated.
  * Per step: the connection, its cable, the target, and the target's connection point. The connection point is
    the target with the reached point as the slot of that index (`Record::index_slots`).
  * The *counter-connection* of a step is the connection the next step leaves its target by. *Assumption:* the
    spec names the element but does not define it.
  * The last target is where the steps end. `report_terminals::steps` replaces the former three-terminal
    `last_target`, which listed the direct targets by index.
* **Connection diagram form properties (MD-033)** are `Form::connection_diagram`, set in the form editor's
  properties:
  * *Number of steps* per side, where 0 means the three the placeholders have. Steps beyond the third repeat the
    first step's placeholders, *interval* apart: across the form, or down it in *table form* (`Form::with_steps`,
    applied before filling). *Assumption:* the spec says only "targets in table form", which is read here as the
    steps' direction.
  * *Display all targets*: the first step also holds the targets of the side's other connections. Several objects
    at one index are written as one text, joined by the form's separator for multiple entries.
  * *Only connected connection points at targets*: the target's connection point shows the point reached, as the
    index's slot. When off, it shows all the target's points.
  * *Target tracking across all devices*: a device is passed when the point reached names others under "target
    tracking (PLC) to". This implies the connected-only option.
  * *Output only connected connection points* (device-connection diagrams): functions with no connection are left
    out.
  * A "target tracking (PLC) to" entry is read as FUN-008 reference syntax (`Function::points_named`, shared with
    PLC symbolic addresses). Before, the symbolic addresses compared the raw entry with designations, so a
    correctly quoted `"2"` never matched.
* **Connection forks and cable lines (MD-045)** are two more placeholder display modes, drawn in a second pass
  like jumpers. A marker carries its object's id. In one column, adjacent markers with the same object make one
  graphic across the marker's alignment box:
  * a fork: a prong per row, a spine and one stem;
  * a cable line: perpendicular across the rows at a box height of 0, else one slanted line of the box's size
    however many rows it covers.

  The form check rejects them in a form with several columns and several rows.
* **Display all connections (MD-049)**, which cable charts already read (ADR-0079), can now be set in the
  placeholder dialog. Until now it could not be set at all.
* The potential overview reports no devices, so it has no device level (RPT-024, RPT-026).

## Consequences

* Simplified against the spec, by choice:
  * several first-step targets are written as one joined text, not a row of targets of one device or an oblique
    line (MD-033);
  * forks are single-ended, so neighbouring items' forks are not summarized into a double-ended fork (MD-045).
* Not covered by a test: the form editor's new controls, and the second-pass drawing on a generated page (the
  line computation is tested).
* T5.24 builds the PLC reports on this; the potential overview's resolver is here already.
