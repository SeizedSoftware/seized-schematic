# ADR-0057: Cables and shields

**Status:** accepted (2026-11-10) · **Spec:** CAB-001…010, CAB-014, CAB-015, CAB-030, TRM-029, TRM-030, TRM-034,
TRM-044 · **Builds on:** ADR-0043 (connection properties and definition points), ADR-0018 (functions), ADR-0054
(strip editing), ADR-0056 (plugs)

## Context

A cable is a device whose members are connections (CAB-001, CAB-002).
* A connection belongs to a cable when it carries the cable's DT.
* That DT reaches it from a connection definition point: one placed automatically where a cable definition line
  crosses it, or one placed by hand with association *cable*.
* Shields are drawn the same way and name the connections they cover (CAB-005).
* One cable may be drawn several times, with one main function (CAB-004).
* Its source and target follow rules (CAB-007…009), and its connections are sorted (CAB-010).

## Decision

* **Definition lines and shields are functions with a line geometry**, like device boxes have an outline.
  * Their definition reports a cable or a shield.
  * The scene draws the line, with its DT (a shield's name after it) above its start.
  * A new cable takes the next DT of online numbering; a new shield none.
  * A shield's name is its connection point designation.
* **Definition points are kept in step by `cable::sync`** for a set of pages:
  * Where a line crosses an autoconnect line it places a hidden definition point, marked as placed by the line,
    with the line's DT, length and cross-section; values the point has already win.
  * A point already there takes the data where it has none.
  * A diagonal line also passes its DT to points inside its rectangle.
  * Points a line placed and no longer crosses, or whose line is gone, are removed.
  * Sync runs:
    * in the session's post-edit stage, after the edit and before the automatic connection update;
    * before the manual update and the update on switching pages, on a scratch copy so both are one step.

  Cable lines enter a page's connection fingerprint, so moving one makes the page out of date.
* **Shields.** Shields of one cable with one name are one logical shield; each unnamed shield is its own
  (`Cable::logical_shields`). Their points carry the name as *shielded by*, which connections inherit like the
  rest of a definition point's data.
* **Association.** A definition point's DT blocks reach its connections unless its association is *individual
  connection*. Points a line placed always pass theirs.
* **Cables are derived** (`cable::cables`): the cable and shield functions grouped by full DT, and the connections
  whose DT is that one, or whose non-empty blocks the cable's DT contains. This is because a hand-placed point
  often names the device only. The main function is the flagged one, else the first placed one. The check reports
  diagonal lines and cables with several main functions.
* **Source and target** (`a_is_source`, `source_target`): from the graphically first connection, applying CAB-007's
  rules:
  * a terminal or pin end is the source;
  * two of them: same identifier by number, an X always the target, else alphabetical;
  * neither: alphabetical.

  *Use connected devices* looks through pins; the project setting takes the connection's own ends; *exchange source
  and target* swaps. The results are the derived cable properties *Source* and *Target*.
* **Sorting cable connections** (`sorted_connections`, CAB-010): by source end, in strip or plug order, else
  graphically. With *always sort by plug sequence*, by the target plug's pins.
* **The Cable data and Shield data tabs** edit type, number of connections, length, cross-section (with alternative
  and units), voltage, the shield's name and the cable flags, and show the cable's source and target.
* **Strips and plugs.**
  * The strip editor gains the cable (external, internal), connection designation, colour/number, cross-section and
    saddle jumper slot columns.
  * Sorting gains *by external cables*: devices of one cable grouped where the first one is.
  * Terminal numbering gains the *cable-based* sequence.
  * Edit plug gains the cable columns of both ends and *by external cables*.

* **Later additions (T4.29).**
  * *DT inheritance* (`dt_source`, `release_dt`, CAB-002): a hand-placed definition point set to association
    Cable without a DT takes the nearest such point's DT in the plot frame's search direction
    (`adoption::nearest_along`), at the update, without writing it into the point. A giving point set to
    Individual writes its DT into the nearest point inheriting it.
  * *External shield* (`external_shield`, CAB-005): an External shield whose same-named shields take two
    connections makes the connections it shields External at the update; the connections navigator leaves them
    out.
  * *Display of the DT* (`label_place`, CAB-006, DEV-056): predefined arrangements at the line's start, end or
    centre, or a user-defined offset from its start, at four angles, worked out from the line as drawn.
  * *Formatted properties* (`formatted`, CAB-030, CAB-019): derived, so they never go stale; the blanks before
    units follow the cable settings.
  * *Point symbols* (`PointSymbols`, CAB-019): `connection::Options` carries the symbols chosen per
    representation type into the cable sync and generation, as it carries the other connection settings into
    the session's update.

## Alternatives considered

* *Assigning the cable directly on connections:* the DT must survive regeneration of connections. Definition points
  already carry DTs into the property resolution, so the line only places points.
* *A separate cable line class:* everything a cable needs as a device (DT, main function, numbering, navigators)
  comes with functions.

## Consequences

* Remainders:
  * T4.21: the cable navigator with unplaced predefinition, placing predefined cables, the navigator-sequence
    setting for source and target, and the Edit cable dialog's source and target of cable connections and the
    report setting (CAB-009).
  * T4.27:
    * the DT selection dialog for reusing cables, connections and shields (CAB-015);
    * predefined arrangements recomputed on resizing (CAB-006);
    * the Full DT editor and the menu of the displayed DT on the Cable tab;
    * global mode;
    * formatted cable properties;
    * shields' "external" representation dropping the connection from the navigator.
  * T4.28: the PLC address column.
  * Phase 5:
    * parts and part selection of the type;
    * function templates with shields;
    * shields generated from parts;
    * single-line representation types of points;
    * hybrid cables' non-conductor connections checked against definition points.
  * Phase 7: topology.
