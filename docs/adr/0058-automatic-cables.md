# ADR-0058: Automatic cables and the cable navigator

**Status:** accepted (2026-11-10) · **Spec:** CAB-017…023, CAB-028, CAB-029, CAB-001, CAB-007, CAB-009 · **Builds
on:** ADR-0057 (cables and shields), ADR-0050 (offline numbering schemes)

## Context

Cables can be generated for cable connections (CAB-017), deleted again (CAB-018) or kept as manual, and numbered by
schemes built from structure or from source and target (CAB-020…022). The Generate cables dialog combines both
(CAB-023). Edit cable lists a cable's connections and collects more (CAB-028); the cable navigator lists cables and
predefines unplaced ones (CAB-029, CAB-001).

## Decision

* **Generation places what a user would draw** (`cable_auto::generate`):
  * a short definition line across a new cable's first connection;
  * definition points with the DT on its other connections.

  Both are marked *automatically generated*. Each run first removes the marked objects on the scope's pages, so a
  rerun with another scheme replaces them.
* **Eligibility.** A connection is eligible when:
  * it is a cable connection (a cable connection point at an end);
  * no manual definition point or manual line gives it a DT;
  * neither end is graphical or external.
* **Grouping.** Eligible connections are grouped by the two devices they join (the superior device with *ignore
  subordinate DTs*).
  * A group joins an existing manual cable between the same devices.
  * Otherwise, unless *only complete existing cables*, it becomes a new cable. New cables take the next free W
    counter of the page's structure.
  * With *combine main functions between identical targets*, several manual cables between the same devices become
    the first one's DT, their main flags cleared.
* **Delete and manual.**
  * Deleting generated cables removes the marked lines and points and clears DTs generation gave drawn lines.
  * *Automatic to manual* removes the marks, so later runs leave the cables alone.
* **Numbering proposes first** (`propose`): a list of old DT, new device block and new DT that the preview shows,
  editable, before `rename` applies it to every line, shield and definition point of the DT.
  * The order of cables:
    * manual first (optional);
    * terminal- / plug-oriented by source (optional);
    * then graphical: a line counts at its start point;
    * cables between the same targets kept together (optional).
  * *Keep existing* renumbers only cables with no DT or a "?" in it, past the numbers kept ones hold.
  * *Keep identifier* keeps the letters, dropping a leading "?".
  * Formats by source and/or target write `W(src/tgt).n`, with brackets, separator, appended point designations
    and a subcable counter per pair of ends.
* **Schemes are project settings.** The generation and numbering schemes use the shared scheme toolbar inside the
  dialogs, and the scheme used last is remembered.
* **Source and target** take the first connection in the navigator's (sorted) order with *source / target by cable
  navigator sequence* (CAB-007). Cable settings are carried together as `cable::Ends`.
* **Edit cable** shows the cable's data, its source and target, and its connections with colour/number, pair index,
  shield and each connection's source and target in the cable's sense (CAB-009: through pins with *use connected
  devices*). Connections ordered named before unnamed.
  * *Collect cable connections* lists connections between the same devices that belong to no cable.
  * The ones chosen join through a definition point with the cable's DT.
* **The cable navigator** (`Tab::Cables`):
  * a tree of cables with their lines, shields and connections, or a list with source, target and counts;
  * Edit cable, Number cable DT, Collect cable connections, Place (unplaced lines, CAB-001: the line tool gives an
    existing cable its geometry and page), Go to, Properties, Edit in table, Delete;
  * New predefines an unplaced cable.

## Consequences

* Generation and numbering are separate undo steps, each followed by the connection update.
* Remainders:
  * Phase 5: automatic cable selection, parts, templates and the standard cable.
  * T4.27:
    * the navigator's filters, quick input, list columns and Assign;
    * placing properties on generated lines and points;
    * the definition point symbols chosen per representation type;
    * the cable-oriented line colouring;
    * the plug-first numbering sequence;
    * suppressing identical identifiers in DTs.
  * Phase 5: the report setting for cable connection source/target.
