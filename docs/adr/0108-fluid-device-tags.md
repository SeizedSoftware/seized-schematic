# ADR-0108: Fluid device tags

**Status:** accepted (2026-11-18) · **Spec:** FLU-017…023, PRJ-028~, DEV-059~, DEV-068~, PRJ-033~, NUM-028~
(T7.9); FLU-024…027, FLU-036 (T7.10); FLU-028…031, FLU-035, CON-041~, CON-042~, NUM-006~ (T7.11); FLU-032, FLU-033 (T7.12); FLU-038…040, RPT-016~ (T7.13) · **Builds on:** ADR-0021 (displayed and full DTs), ADR-0038 (online numbering), ADR-0107 (trades)

## Context

ISO 1219-2 identifies a fluid device as `1-P0.1`:

* an optional *higher-level function number* (`1`), which stands for the plant;
* a *media code* (`P`): the trade's letter;
* a *circuit number* (`0`);
* an *item number* (`1`).

The spec asks for these features:

* **Media code (FLU-017).** A project setting puts the trade's media code into the identifier. A second setting hides
  the media code in the drawing while the dialogs keep it.
* **Syntax check (FLU-018).** With media codes on, a prefix before the media code is a structure error.
* **Online numbering (FLU-019).** A new valve takes the next item number of its circuit. The insertion mode of paste
  and macros can number the circuit instead.
* **Offline numbering (FLU-020)** renumbers item numbers from a start value by an increment.
* **Next free number (FLU-021).** The DT selection dialog offers the next free circuit or item number.
* **Tabular editing (FLU-022)** splits the DT into columns, so one circuit number can be set on many valves.
* **Text box (FLU-023).** The DT can be framed.

The device identifier already parses into prefix digits, letters, counter, separator and subcounter (DEV-032,
`device_tag::DeviceIdentifier`): `P0.1` is letters `P`, counter `0`, separator `.`, subcounter `1`.

## Decision

* **A fluid device is a function whose trade is fluid** (ADR-0107). Its DT is stored like any other in the identifier
  blocks.
  * **The device block holds media code, circuit and item:** letters, counter, `.` and subcounter. Electrical tags
    use the same split, so no new storage is needed.
  * **The higher-level function number** is the function designation block (`=`), standing for the plant
    designation, as ISO 1219-2 has it.
* **Media codes** are fixed per trade: hydraulics `H`, pneumatics `P`, cooling `C`, cooling lubricant `K`, lubrication
  `L`, gas engineering `G`. Fluid power and fluid power (undefined) have none.
  * Project setting `project.fluid.media_code` ("Use trade identifier as identifier (media code)") switches the ISO
    1219-2 scheme on.
  * `project.fluid.show_media_code` ("Show identifier (media code) in the graphic") shows the media code in the
    drawing. Off, the displayed DT drops the letters of fluid devices; full DTs and dialogs keep them.
* **Syntax check.** With media codes on, a fluid DT whose device identifier has prefix digits is a structure error,
  whatever the electrical DT syntax says. The fluid syntax check is otherwise the electrical one.
* **Online numbering.** A new fluid device with media codes on proposes
  `media code(trade) + circuit + "." + next free item`.
  * The circuit is that of the last fluid device placed, else `0`.
  * The next free item is one more than the highest item of that media code and circuit, else `1`.
  * The trade comes from ADR-0107: the page's fluid trade.
* **Paste and macro insertion.** The insertion mode gains "Number circuit number if existing".
  * Off, pasted devices keep their circuit and take the next free items.
  * On, they keep their item and take the next free circuits, one per pasted device.
* **Offline numbering** of fluid devices sets each selected device's item number, `start + k × increment` in graphic
  order. The media code and circuit stay.
* **Next free numbers** are pure functions over the project's fluid devices: next circuit (max + 1, same media code)
  and next item (max + 1, same media code and circuit).
* **Tabular editing** offers columns for media code, circuit and item. They are derived from the device block and
  written back into it.
* **The text box (FLU-023)** is the text box a property arrangement's placeholder already has (DEV-054: rectangle,
  ellipse or oval, else the layer's). The DT placeholder framed as a rectangle is the ISO 1219-2 frame. No property of
  its own is added.
* **Fluid connections** (pipes, tubes, line IDs, conduits and hose lines) are T7.10 onwards, on this model.

### Fluid devices (T7.10; FLU-024…027, FLU-036)

* **Solenoid cross-references (FLU-024).** A function on a fluid power schematic of representation type pair
  cross-reference, trade electrical engineering and not main refers to the functions of its device on electrical pages
  with its definition and connection point designations. They refer back to it. A fluid solenoid made main refers to
  nothing.
* **Fluid counterparts (FLU-025, FLU-026).** A function created on a fluid page whose definition is an electrical device
  box, device connection point, PLC box or PLC connection point takes the fluid definition of the same report role and
  point count (the general one first). Fluid PLC functions are PLC functions by their report role, so the PLC
  navigator, reports and checks take them as they are. Device groups work for fluid functions as for any.
* **Port compatibility (FLU-027).** Connection point logic already carries the pressure / control port.
  * Check message 005009 reports a connection whose ends have defined ports that cannot meet: a control or drain port
    with a different port.
  * Undefined meets anything; pressure, working, reservoir and the media ports meet each other.
* **Macros by page type (FLU-036).** Macro variants already store their representation type. Inserting a macro whose
  variants include a fluid power one and a multi-line one takes the fluid variant on fluid pages and the multi-line
  one elsewhere, without asking.

### Fluid connections (T7.11; FLU-028…031, FLU-035, CON-041~, CON-042~, NUM-006~)

* **A connection's trade** is derived by the update from its ends (FLU-028) and stored as `trade` on the connection,
  where it cannot be typed. When either end is a fluid function, it is the specific fluid trade of the ends, else
  fluid power (undefined). Other connections store none and read as electrical engineering.
* **Pipe or tube (FLU-029).** A fluid connection whose definition points give no function definition takes its
  trade's default from `project.connections.defaults.<trade>.definition`. Hydraulics defaults to pipe, the other fluid
  trades to tube. Other default properties per trade are not added.
* **Numbering by trade (NUM-006~).** Connection numbering's options gain the trades to number, empty meaning all.
  "Fluid power" takes in every fluid trade (ADR-0107).
* **Line types (FLU-031).** Each pressure / control port has a standard layer under "Symbol graphic.Connections.Fluid",
  coloured after ISO 1219-1:
  * pressure orange;
  * control yellow;
  * drain and reservoir light blue;
  * working red;
  * process medium green;
  * heating / cooling medium violet.

  A fluid connection's lines take the layer of the port its two ends share. Ends that differ or are undefined give a
  pressure line. A layer a definition point names wins, as for potentials (CON-041).
* **Functional connection symbols (FLU-030)** are the fluid splicer and line connector definitions (FDEF-025):
  functions, so bills of materials list them. Graphical angles and junctions remain connection symbols, never
  reported.
* **ISO 1219-2 interruption points (FLU-035)** are created by Smart connect (ADR-0104) on fluid pages as on others.
  Their reference text is the cross-reference's.

### Conduits, piping and hose lines (T7.12; FLU-032, FLU-033)

* **A conduit, piping or hose line is a cable** (ADR-0057) whose definition is one of the fluid "Conduit / line"
  group: its definitions report as cables. Definition lines, the definition points they place, DT and data passed to
  the points, the `Cable` grouping by DT and the cable data properties all apply unchanged.
  * Cable-specific uses leave them out: the cable navigator, and the cable diagram, cable overview and cable connection
    diagram reports.
  * The device navigator, bills of materials, device tag lists and connection lists take them, as they take any
    function.
* **The cable command on a fluid page** draws a conduit definition line: its definition is the conduit definition, not
  the cable definition. It is drawn with the cable definition line's symbol.
* **Points a conduit line places** get these settings:
  * association "Conduit";
  * function definition "Tube" (the connection catalogue has no "Hose");
  * the symbol of project setting `project.devices.conduit.point_symbol`, standard the invisible definition point.

  The association choice gains "Conduit" and "Line"; a point of either passes its DT as a cable's does.
* **The properties tab** of such a function is the cable data tab titled "Conduit / line". A length without a unit is
  "as in project": it takes the project's cable length unit (CAB-019).
* **Piping and hose line symbol macros** dropped on a connection are not delivered: no macro of the six variants
  exists. A function of the piping or hose line definition is placed like any other.

### Fluid reports and checks (T7.13; FLU-038…040, RPT-016~)

* **Reports by trade (FLU-038).** A report's filter and sorting read a function's or connection's `trade` by name, such as
  "Hydraulics". The value is derived when none is stored, so functions that only inherit their trade from their
  definition filter as well. Report schemes are otherwise the existing ones (RPT-024, RPT-025).
* **Piping and tubing lists (FLU-039)** are connection lists filtered on the connection's function definition (pipe or
  tube) and sorted by trade. A fluid connection's definition is stored by the update (T7.11), so per-trade defaults
  report as well as definition points.
* **Connection dimensions.** These are text, since thread sizes such as "G3/4" are not numbers:
  * `connection_dimension_all` on functions: one line per connection point, or a single line for all points;
  * `connection_dimension_source` and `connection_dimension_target` on connections, definition points and
    conduits / lines.

  A definition point passes them to its connections, swapped with source and target. A conduit or line passes them to
  the points it places.
* **Comparison** is case-sensitive and ignores blanks, except a run of blanks between two digits ("1 1/4"), which
  counts as one blank. So "G 3/4" equals "G3/4", but "g3/4" does not.
* **Connection checks (FLU-040).**
  * 005010: a fluid connection's source or target dimension differs from the dimension of the function point at that
    end.
  * 005011: a "Direct connection" connects function points of different dimensions.

  A side without both values is not compared.
* **The "Fluid power" class** (019xxx) checks fluid functions:
  * 019001: a function of a fluid definition whose trade is not fluid;
  * 019002: functions of one device with different fluid trades or subtrades;
  * 019003: a fluid function point whose logic is not of the fluid kind.

## Alternatives considered

* *Fluid tags in blocks of their own:* the identifier blocks, device structures, numbering and the navigator tree
  would all need a second set. The device identifier split already carries the parts.
* *Media code stored separately from the DT:* full DTs, device identity and reports would then have to join it back
  in. In the DT, it is part of the identity, as ISO 1219-2 has it.

## Consequences

* Electrical numbering (ADR-0038) is unchanged. Fluid numbering is chosen by the device's trade.
* Hiding the media code is a display rule only: device identity and reports use the full DT.
