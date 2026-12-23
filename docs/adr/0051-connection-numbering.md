# ADR-0051: Connection numbering

**Status:** accepted (2026-11-10) · **Spec:** NUM-001…019, CON-012, CON-013, CON-026, CON-027 · **Builds on:**
ADR-0037 (the connection model), ADR-0043 (connection properties and definition points), ADR-0046 (potentials and
signals), ADR-0038 (numbering formats)

## Context

Connections are data objects the update produces (ADR-0037). Their designation comes from connection definition
points, the graphically first one winning, with "????" counting as undefined (ADR-0043). Connection numbering works
in two steps: first it places definition points, then it writes designations onto them. Both steps follow a named
scheme with four tabs (NUM-005…009):

* Filter
* Placement
* Designation: up to 20 format groups, each a connection group, an extent and a format.
* Display

Designations are written with start values, increments, overwrite modes, uniqueness ranges and visibility, and a
preview (NUM-016, NUM-017). Align and format, and delete complete the commands (NUM-018, NUM-019).

## Decision

* **Numbering writes definition points only.** Every command:
  1. regenerates the connections (NUM-001);
  2. reads the placed connections with their courses, by page (`connection::page_courses`), and their stored
     definition points;
  3. commits changes to definition points.

  The connection update in the same step carries the designations onto the connections. Nothing else writes
  connection designations, so the rule of ADR-0043 (definition points own a placed connection's data) holds.
* **Sections and order.**
  * A section is a line of a connection's course on a page.
  * A line that several connections' courses share is shared, and gets no point (NUM-004).
  * The graphical order is page order, then rows (higher first, then left) or columns. *Per plot frame* takes
    columns where the page's frame runs its paths vertically (IEC), else rows. It is the default.
* **Placing** (NUM-004, NUM-007).
  * Where points go depends on the mode:
    * every section of the connection's own: the middle;
    * once per connection or once per page: the graphically first section;
    * at start and end: 4 mm from the source end of the first section and from the target end of the last.
  * A point taking a designation already on the section, connection or page satisfies the rule.
  * A point taking no designation exactly at the spot is converted to take all data, and a message says so.
  * New points take only the designation. They show the connection's designation, else "????".
  * *Align placements* lines up spots on parallel sections that are evenly spaced and whose spans overlap. They take
    the first spot inside the common span, else its middle.
  * *Use default* keeps the variant's arrangement. Otherwise the Display tab writes an own arrangement that moves
    the designation off the line by the distance, with its alignment and height.
* **Designating** (NUM-002, NUM-003, NUM-008, NUM-010…014, NUM-016).
  * **Groups.** Format groups run top to bottom. Each takes the selected connections not yet numbered that belong
    to it, by what their ends are attached to:
    * general;
    * PLC;
    * a PLC input or output point;
    * terminal;
    * busbar;
    * a device's full DT;
    * a grouping value;
    * a function definition pattern.
  * **Extents:**
    * *Connection:* the connection alone.
    * *Net:* connections meeting at a connection point, joined across functions the net extension lists.
    * *Signal* and *Potential:* by the connection's signal or potential (ADR-0046); without one, the net.
    * *Up to each sensor/actuator:* starts at PLC input and output points. It runs through connections and on through
      the points a reached function passes its potential to, and stops at points with a signal type of their own.
  * **Counter.** It advances once per extent, in graphical order. On a new page it jumps to the next reserved block.
    When its reset range changes (structure blocks, page, schematic path, read at the source or target) it goes back
    to its start.
  * **Subcounter.** It counts the connections (or nets) within the extent.
  * **Elements.** An element that is not *individual* takes the extent's first connection's value. Suppressed first
    values leave out their counter, and on request the separator before it.
  * **Uniqueness.** A taken name advances the subcounter, unless the subcounter is at its minimum; then the counter
    advances. The taken names are those in the selection, in the project, or within the counter's reset range.
  * **Overwrite modes.** *Except manually set* and *none* keep designations. An extent with a kept designation passes
    it to its other members.
  * **Visibility and marking.** Visibility and *mark as manually set* are written per definition point: visibility
    through its arrangement, marking through `manually_set`.
* **The preview is the proposal list** (NUM-017). Each proposal has the current and the new designation; the new one
  is editable. *Keep old connection designation* restores a row. Applying writes the proposals: every definition
  point of a connection that takes a designation gets the new one, and a connection without one gets one placed as
  the scheme says.
* **Align and format** puts points back where placing puts them (the middle of their section, or near the end for
  start and end), in the variant matching the line, formatted as the Display tab says (NUM-018). **Delete** removes
  designations, empty designation-only points, or both. Both commands can skip connections flagged manually set
  (NUM-019).
* **Schemes are project settings.** `project.numbering.connections.schemes` holds `numbering::Schemes<Scheme>`, with
  the built-in *Default* scheme: one counter per connection, placed once per connection. `…current` names the scheme
  the commands start with.
  * The settings window uses the same scheme toolbar as the device numbering formats: new, copy, delete, import and
    export.
  * The commands' scope is the connections under the selected definition points, else the selected pages, else the
    project.

## Alternatives considered

* *Writing designations onto connections directly:* the next update would remove them, since definition points own
  a placed connection's data (ADR-0043).
* *Numbering per format group in isolation:* uniqueness and "earlier groups win" need one pass over all groups with
  one set of taken names.
* *A full plot-frame "reporting direction" model:* the frame already says whether paths run vertically. That is the
  only distinction the counter's direction needs.

## Consequences

* The Tools tab has a *Connection numbering* group with Place, Designate, Align and format, Delete, and Settings.
* Remainders:
  * T4.14: overwriting terminal designations with the connection designation.
  * T4.27: overwriting interruption point designations; picking devices and grouping values, and properties with
    the category filter and search, from lists; the sub-identifiers and subpage of reset ranges; numbering from
    the connections navigator's selection.
  * Phase 5: connection designations in lists and forms.
  * Phase 6: the legacy alignments of imported projects.
  * Phase 7: trades, and bundle connection points.
