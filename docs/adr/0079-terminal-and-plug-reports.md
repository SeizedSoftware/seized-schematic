# ADR-0079: Terminal and plug reports

**Status:** accepted (2026-11-14) · **Spec:** RPT-016, FDEF-050, FDEF-051, TRM-016, TRM-017, TRM-025, TRM-041 ·
**Builds on:** ADR-0056 (plugs), ADR-0067 (report pages), ADR-0077 (overview reports)

## Context

Terminal strips and plugs are derived from functions (TRM-002, TRM-037). Their reports need, per terminal or pin,
what lies on each side: the connections, the functions they lead to and the cables they belong to.

A side is internal or external. The strip editor, the external-targets view toggle and jumper generation read it
from the connection point logic alone. In the terminal definitions shipped, no point is marked internal, so every
point counted as external. TRM-016 sets the default: targets below a terminal are external, above it internal.

## Decision

* **One rule for a point's side**, `terminal::internal_sides`. The point logic decides when it marks any point
  internal. Otherwise, a placed terminal's points above its middle are internal. All three readers use it:
  `strip_edit::connections_at` (the strip editor and reports), `connection::marked_points` (the view toggle) and
  jumper generation.
* **The records** come from `report_terminals.rs`, one resolver per type, called from `report::records`:
  * *Terminal diagram*, *terminal-connection diagram*, *terminal line-up diagram*: one record per terminal,
    strip by strip in strip order. Associated distributed terminals are one terminal: the first of a group
    carries the connections of all of them (TRM-017).
  * *Terminal-strip overview*: one record per strip, with its terminals' targets outside the strip.
  * *Plug diagram* and *pin-connection diagram*: one record per pin. Male pins come first and combined pins
    count as male. Each end is a group and a page break of its own, so male and female pins are on separate
    pages (FDEF-051).
  * *Plug overview*: one record per plug, with its counterpiece (the other end's plug definition).
* **Each side gives indexed elements**: `connection_<side>`, `target_<side>`, `cable_<side>` and, in diagrams,
  `connection_cable_<side>`. The last is the connection itself, which carries its cable's DT (CAB-002). The
  connection diagrams take the `_level_1_3` keys. Their *last target* follows the first target through up to
  three terminals, each from the side it is reached on to its other side.
* **Output suppression** (TRM-025, TRM-041): a strip or plug definition's flags keep it out of the diagram,
  connection diagram, line-up diagram or overview.
* **Connection point-specific output (TRM-016)** is a form property of terminal diagrams and terminal-connection
  diagrams. With it, a terminal's points pair up row by row, internal with external, in point order:
  * saddle jumper points are left out; their jumpers go with the other points;
  * a side with more points takes more rows;
  * a row's sides hold only its points' connections and targets.

  The points are elements, `terminal_connection_point_<side>`, whose object is the terminal. The row gives the
  element its point as a slot (`Record::slots`). A property element without a slot of its own reads that slot,
  so a placeholder for the connection point designation shows the row's point.
* **A definition's own form (RPT-028, TRM-025, TRM-041).** A strip or plug definition's diagram or connection
  diagram form overrides the report settings':
  * its records name the form (`Record::form`);
  * generation makes one block per scope and form, so blocks never share records;
  * the block keeps the form and "update using this form", and records which records' form it holds
    (`report.record_form`), so an update remakes exactly those records;
  * the app loads the named forms from the pool and stores them in the project with the report.
* **Restricting strips and plugs (RPT-021)**: project settings leave out strips with fewer terminals and plugs
  with fewer male pins (combined pins count as male); 0 restricts nothing. `report::RecordSettings` (formerly
  `PartOutput`) carries them with the other project settings for records.
* **Cable lengths (CAB-019, CAB-031).** A cable's unit of length is a choice. The length summation read it as
  text, so every cable counted in metres; it now reads the choice. A length entered "as in project" is in the
  project's *measuring unit for cable length* (metres by default). Report contexts write that unit after such a
  length; the schematic's entries stay as they are. The summation dialog shows its lengths in the project's unit.
* **Devices of a report (RPT-024, RPT-026).** Each record names its device (`Record::device`: the strip, plug
  or device tag), and its `header` is the device's object. A function-related report's settings add a device
  level, applied before the record filter and sorting:
  * a manual selection of devices by name, offered from the report's own records (`report::devices`);
  * failing that, a device filter tested on each device's object;
  * a device sorting that orders whole devices, records keeping their order within one.

  A selection is cleared when the report type changes, since another type's devices would match nothing.
* **Combining and minimum rows (RPT-020)** are output settings. Combined (the default, as before), several
  devices share a page. Not combined, each device's group adds to the records' page breaks. In a dynamic form,
  a combined device starts on the next column or page unless its minimum rows (or all of its rows, when fewer)
  fit. A fresh column takes a row whatever it needs, since moving on would not make room.
* **Hide structure identifier if identical (RPT-020)** is an output setting:
  * *against the page*: identifiers equal to the report page's are left out, except in header placeholders;
  * *against all*: the same, header placeholders included;
  * *against the header object*: identifiers equal to the row's device's are left out.

  It acts on full DTs: while a placeholder is filled, the derived context's `dt_against` holds the context they
  are written against, and is cleared afterwards.
* **Replacement characters (RPT-021)**: project settings name what a terminal or plug diagram shows for an
  individual connection and for a cable connection instead of the connection's properties. A connection belongs
  to a cable when it carries a cable DT. Other report types never replace.
* **Generated jumper graphics (MD-045)** take two passes:
  * **Placeholders:** two display modes, *jumper graphic (internal)* and *(external)*, mark where a jumper's leg
    sits on each row.
  * **First pass:** the resolvers give each row's terminal the jumper it joins on each side
    (`Record::jumpers`). That comes from drawn connections between two terminals of one strip on the same side
    and from the generated jumpers. Internal-to-external jumpers are none (TRM-016), and associated distributed
    terminals count as their first.
  * **Second pass:** report pages draw each jumper whose markers stand in one column as a line between its
    outermost legs, with a short leg at each row. The markers print nothing.
* **Cable charts (MD-032).** A strip's (or a plug end's) chart has one column per cable on each side, by cable
  DT, each headed by the cable:
  * individual connections follow, merged into one column per cross-section, unit and remark (colour too when
    a replacement character stands for individual connections);
  * an individual connection identical to the project's connection defaults is left out;
  * individual columns fill the chart from its far end (the highest data-area index the form places); the
    cables start at 1;
  * a row's cells are its connections in each column, at the column's index (`Record::positions`);
  * an individual connection shows in a data cell only where the placeholder displays all connections.

  The header of an individual column is its first connection, so a header placeholder reads connection
  properties. The automatic swap from cable type to cross-section is the form's choice of property.
* **Other elements (FDEF-050, FDEF-051)**:
  * the connected PLC connection point: a target that is a PLC point, either side;
  * the "via connection point" elements of point-specific rows: both of the row's points;
  * the line-up diagram's parts by product subgroup;
  * TRM-029's "graphical display in reports 1–10", edited in the strip editor and mapped to graphics by a
    form's property assignments (MD-041).
* **A report type's own page breaks come first.** The report's page-break scheme adds to them instead of
  replacing them, so a scheme cannot merge male and female pins onto one page.

## Consequences

* Moved: the cable chart form positions A–D and the "via form position" elements go to T5.23, since no form
  position on terminal and pin connections exists to read. The PCT loop and pre-planning elements go to
  Phase 8, with pre-planning.
* Not covered by a test: cable columns (individual columns, the defaults rule and the far-end fill are), and
  the connected PLC connection point.
* Terminals placed before this change now report their upper points as internal, unless their logic says
  otherwise.
