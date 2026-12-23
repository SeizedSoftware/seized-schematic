# ADR-0062: Global editing

**Status:** accepted (2026-11-13) · **Spec:** EDT-059, EDT-060, EDT-062, EDT-063, DEV-050, FUN-013, FUN-014, TRM-017 ·
**Builds on:** ADR-0018 (functions and devices), ADR-0040 (PLC identity), ADR-0053 (distributed terminals)

## Context

One function can be drawn several times: multi-line, single-line, on an overview, as a pair cross-reference.
*Properties (global)* (EDT-059) edits all these representations at once.

Rules from the spec:
* Values are read in a fixed order of representation types (EDT-060); for a flag, true wins.
* Writing changes only representations that already have a value (EDT-060).
* *Synchronize* passes one type's values to the others (EDT-063).
* *Assign main function* and a correction run keep one main function per device (EDT-062).

Until now global mode (DEV-047) only passed a new DT to the whole device.

## Decision

* **Representations** (`global::representations`) of function `f`:
  * a PLC point's counterparts by identity (ADR-0040);
  * a distributed terminal's associated terminals (ADR-0053);
  * otherwise the logical functions of its device with its function definition and its connection point
    designations, in other representation types.

  They are ordered multi-line, overview, pair cross-reference, single-line, P&I, topology, functional, fluid
  power. A function without a DT has only itself.
* **Local properties** (`is_local`) are never edited or synchronised globally:
  * placement and symbol;
  * representation type, definition, main flag;
  * cross-reference display and block format;
  * layer, colour, visibility, line type and fill;
  * connection point designations and DT blocks (the DT has its own global rename);
  * the automatically generated flag, the macro id, change protection.
* **The dialog in global mode** (the setting, or *Properties (global)*):
  * The properties table and the function text show the global values (`global::value`): the first non-empty one
    in the order; for a flag, true when any representation has it.
  * On OK, every property change of the function goes through `global::write`, in the same undo step. It is
    written into the representations that have a value; when none has, into the function the dialog was opened on.
    So an empty multi-line text stays empty while the overview's changes (EDT-060's acceptance).
  * Every tab that edits the properties table is global this way: the terminal, pin, plug, cable and PLC tabs
    included.
* **Properties (global)** is in the pop-up menus of the device, terminal strip, plug, cable and PLC navigators and
  in table editing.
* **Assign main function** (EDT-062, `assign_main`): the selected functions become main. The other main functions
  of their devices in the same representation type become auxiliary.
* **Correct main functions** (`correct_mains`): per device with more than one main function, the one in the chosen
  priority type (multi-line, single-line or overview, else the first in order) stays main. Terminals of one strip
  and designation keep one main terminal the same way.
* **Synchronize representations** (EDT-063, `synchronise`):
  * For the selected functions, or the whole project, every function of the chosen source type passes its
    non-local properties to its other representations.
  * The project setting *synchronize empty properties* also clears what the source lacks.
* **Commands:** *Synchronize representations…*, *Correct main functions…* and *Assign main function* sit in the
  *Synchronize device* split button of *Project data*.

## Alternatives considered

* *Representations by device and definition only:* two contacts of one relay with different designations are
  different functions, not representations of one. The designations tell them apart.
* *Storing a link between representations:* the identity is already in their data, as for PLC points and
  distributed terminals; a link would have to follow every edit of it.

## Consequences

* Remainders:
  * T4.27 (done there): Properties (global) of connections (`global::connection_representations`: the
    connections with the same connection definition point data in other representation types) and of
    interruption points (the description passes to same-name points on pages of other types); the separate
    *(device)* tab of auxiliary functions, whose DT change moves only the function's representations unless the
    tab is used.
  * Phase 5: global editing from report pages, parts moving to the new main function.
* FUN-013's highlighting needs nothing new: in this model a device is its DT, so "every function of the device" and
  "every function with the DT" are the same functions. The device navigator already marks them.
