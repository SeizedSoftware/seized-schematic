# ADR-0039: Terminals and terminal strips

**Status:** accepted (2026-11-10) · **Spec:** TRM-001…009, TRM-022…027, CON-028, CON-039, GED-048, GED-059, NUM-010,
NUM-023 · **Builds on:** ADR-0018 (functions, devices and symbols), ADR-0020 (DT adoption), ADR-0038 (numbering
formats), ADR-0043 (connection properties), ADR-0051 (connection numbering)

## Context

Terminals are the most numerous functions of a schematic. A terminal strip is a device: its terminals, and an
optional strip definition that holds the strip's settings and, later, its parts.

The order of a strip's terminals is set by three things: their device positions, their sort codes, and their
designations (TRM-004). The strip is split into independent areas, one starting at each main terminal (TRM-005).
Consecutive terminals with levels form multi-level terminals (TRM-007).

Terminals also bring rules:

* limits on targets (TRM-001);
* duplicate designations (TRM-003);
* the "X1:5" entry, a DT and a designation in one field (TRM-026);
* joining the strip in the DT search direction on insertion (TRM-022);
* their own online numbering (NUM-023).

## Decision

* **A strip is derived, not stored.** `terminal::strips` groups the logical terminals and strip definitions by
  their device key (the full DT), placed or not. Nothing about a strip lives outside its functions:
  * The **order** sorts by device position, then sort code, then designation, with numbers compared by value.
    Unset positions and sort codes come last.
  * The **areas** run from each main terminal to the next. With *do not use main terminals* on the strip
    definition, the whole strip is one area. A terminal is a main terminal unless it is unticked.
  * **Multi-level terminals** are runs of consecutive terminals within one area that have levels above 0, share
    their device position, and whose levels strictly rise or fall. The second member sets the direction.
* **Positions and sort codes are assigned only when needed** (TRM-004). `assign_positions` gives new terminals the
  next device position and sort code, but only when the strip already has some. New terminals then go to the end
  and the existing order stays. Members of one multi-level terminal share their position. The catalog stores both
  as text; the module reads and writes numbers.
* **Multi-level terminals** (TRM-007):
  * *Generate multi-level terminal(s)* groups the selected terminals in strip order, all of them or N at a time.
    Leftovers stay as they are.
  * Each group shares its first terminal's position.
  * Levels count down from the group's size where they are not set already, and the highest level is the main
    terminal.
  * *Disconnect* makes the selected terminals simple main terminals again, each with a position of its own.
  * These commands work on the terminals selected in the editor or the device navigator.
  * The rule for numbering multi-level terminals (TRM-008: same designations per level, letters kept) is
    `multi_level_designations`, ready for terminal numbering (T4.18).
* **Checks** (`terminal::messages`):
  * too many targets at a point (the point logic's limit) or at a terminal (32);
  * a designation used twice in a strip, unless the terminals allow it or the strip allows it within
    multi-level terminals;
  * a multi-level terminal without exactly one main terminal;
  * a potential terminal (more than two points) without point designations.

  A terminal placed twice in one representation type shows as a designation used twice. The check run (Phase 5)
  reports these.
* **Insertion** (TRM-022).
  * A terminal placed with a terminal in its DT search direction takes that terminal's DT, so it adopts the DT and
    shows none. Otherwise it starts a strip numbered by the terminal strips' format.
  * While a terminal is being placed, the status bar shows *Joins -X1*, or *-X?* for a new strip.
  * *Insert > Terminal* places the starter library's terminal.
  * The colon rule (TRM-026): `X1:5` typed as a terminal's displayed DT is DT X1 and designation 5.
* **Online designations** (NUM-023). The numbering formats dialog gets a *Designations* tab:
  * Per point group (terminals, pins, device connection points, busbar connection points) whether new points are
    numbered, and their format. A designation format is a counter with optional page, column, row and separators,
    and needs no identifier.
  * *Terminal sort codes*: a new terminal of a strip with sort codes takes the next sort code.
  * *Do not modify PE, N and SH* terminals and pins: these keep their designation.

  A new terminal or pin takes the next free designation among its device's. Terminals and pins are numbered by
  default; device and busbar connection points keep their designation sets (NUM-030) unless their group is
  ticked.
* **Component dialog tabs.**
  * *Terminal data* (TRM-026): designation, level, main terminal, category, allow same designations, device
    position, sort code.
  * *Terminal strip definition* (TRM-025): do not use main terminals, same designations within multi-level
    terminals, the four output flags.
  * *Connections* (TRM-027), for terminals and pins: per conductor point its number of targets, potential type and
    cable connection point, with *Reset connection properties*.

  The first two edit the dialog's property table, so they are written like every other property. The Connections
  tab edits the point logic.
* **The terminal targets layer** (CON-028). A terminal's or pin's point marked as a cable connection point makes its
  connections cable connections (`cable_connection`).
* **Elsewhere.**
  * The connections navigator names a terminal end `-X1:5`, with ` (2)` for level 2 of a multi-level terminal
    (CON-039).
  * Connection numbering can overwrite the designations of terminals joined to a format group's connections
    (NUM-010).
  * The starter terminal symbols show the terminal designation below the DT, with a rotated placement (GED-048).
  * Path function texts are evaluated per level by construction, since each level is a function of its own
    (GED-059).
  * The device navigator generates a strip's definition and further terminals; a pattern's values become terminal
    designations (TRM-023).

## Alternatives considered

* *A stored strip object:* it would duplicate the DT, and could disagree with its terminals after a rename or a
  paste. Deriving the strip from its functions keeps one source.
* *Assigning positions to every terminal:* existing projects would change on the first edit, and most strips never
  need positions. TRM-004 asks for them only where the strip has them.
* *Designation formats as a second engine:* the counter, padding and next-free rule are ADR-0038's. A designation
  format is a format without an identifier.

## Consequences

* Remainders:
  * T4.15: hiding jumper destinations.
  * T4.17: placing strip definitions on pages; dragging placed terminals as copies; Shift inverting the strip
    choice on insertion; positions and sort codes for pasted and sorted terminals.
  * T4.18: the multi-level numbering rule applied by terminal numbering.
  * Phase 5: parts on main terminals, function templates and forms.
