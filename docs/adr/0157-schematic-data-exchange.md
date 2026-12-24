# ADR-0157: Schematic data exchange with harness projects

* Status: accepted
* Date: 2026-11-23
* Amended: 2026-12-24 (T14.23)
* Task: T10.10 (spec HWS-041, HWS-045, HWS-047); later HWS-042, HWS-043, HWS-046, HWS-048 … HWS-051
* Builds on: ADR-0001 (project storage), ADR-0111 (wire harnesses and the harness exchange file), ADR-0153
  (classification and item types), ADR-0155 (harness projects), ADR-0156 (3D documents, placements and paths)

## Context

A harness is designed from the schematic: the schematic says which devices belong to which harness and how their
connection points are wired. The harness project has to load that data, show what is still to be placed, place it
(the connectors by hand or from the library, the wires automatically once both ends are placed), notice when the
schematic changes, and later write lengths back.

T7.22 already defined the harness exchange file (ADR-0111): JSON with the functions and connections of wire
harnesses and cable units, keyed by full DT and connection ends, written by the schematic's harness export and read
back by its synchronization. Seized Schematic projects and harness projects share one storage (ADR-0001), so a
harness project can also open a schematic project directly.

## Decision

### One source format

* The **integration hub** reads one thing: a harness exchange `File` (ADR-0111). Its source is either an exchange
  file on disk, or a Seized Schematic project, which is opened **read-only** through `seized-store` and exported in
  memory with the existing `harness_exchange::export` (the whole project). Direct import therefore carries exactly
  what the file carries, plus what the export is extended with below; there is no second reader.
* The file's function entries gain the part data the hub needs, as optional fields so files written before stay
  readable: the main part's number and variant and its classification (generic product group, product group,
  subgroup), and the connection points the function has. The schematic export fills them.
* The source is stored on the harness project root: its path and kind (project or file), and the data filter. Update
  re-reads the same source; changes in the schematic become visible only then. Disconnect clears it.

### Items and states

* Hub items are the source's functions, keyed by **full DT**, and its connections, keyed by their **two ends**
  (`DT:point`), unordered. A placement or path made from the hub records its item's key (`source_key`), which is how
  the hub knows it is placed.
* Each item's **state** is computed, never stored, by comparing the source with the open 3D document:
  ready to place, placed, part mismatch (the placement's part differs from the source's), connection mismatch (a
  wire's ends no longer match the source's), deleted in source (a placement or path with a key the source no longer
  has), and added (an object of the document with no key, listed only with *Include existing objects*). A seal waits
  for its wire and a wire for its ends: prerequisite missing. A part of a layout space that is not where the layout
  has it is a position mismatch. Beside its state an item can be under another object, or in another harness or cable
  unit, than the source says: nesting, wire harness and cable unit mismatch.
* Accessories, terminal strips and the harnesses' own parts are items too, keyed by the item they are on, the pin or
  wire end, and their part number. What the document holds of the items is indexed once per pass
  (`harness_hub_placed`): looking every item up in the document took the square of the project's size.
* What the user decides about an item before it is placed (excluded, marked for deletion, its **place setting**) is
  kept on the document by the item's key, so it outlives Update.
* **Named filters** and property tag schemes belong to the project, and new projects start with a set of them. One
  used without saving stays with its document.
* The **data filter** selects harnesses and cable units (all or named ones), *Include objects not assigned to a wire
  harness or cable unit*, and *Include direct connections*. A connection is listed only when its harness is selected,
  or it has none and both the unassigned and the direct connections options are on.

### Product groups

* A source part's item type is the one its classification implies in the harness library (ADR-0153,
  `harness_library::implied`): the mapping of HWS-045 is that table, so a circuit breaker is a protection device and
  a cable clamp a leading part. An unsupported classification is not placed.

### Placing

* A function is placed from the hub with its library part when the active library has the source part number;
  otherwise, with *Use rapid prototype parts*, as a **rapid prototype**: a part made in the project's parts copy
  (number `RP-<full DT>`, the mapped item type, flagged as a prototype) with one pin per connection point the source
  names. The placement takes the full DT as its name.
* **Auto place connections:** when both end functions of a connection are placed, the hub places the wire between
  their pins (matched by pin designation), with a control point at the document's **end-point distance** from each
  pin: along the pin in a workspace, towards the other end on a workdesk. A **cable** is placed once all its devices
  are, a shielded one always by hand; its conductors connect to their pins with it, whatever the setting says. Placed
  before its devices, it stays empty and its conductors wait for them.
* What cannot be drawn comes along: accessories without graphics follow the part or wire they are on, a seal once its
  pin has a wire. The labels of wires and cables are asked for one after another.
* "New harness project from schematic" creates the harness project (ADR-0155) with one variant and its workspace and
  loads the hub with the schematic as source; `seized-schematic-cli harness new --from` does the same.

### Export back

* Export to the schematic (HWS-049) writes an ADR-0111 exchange file whose connections carry the lengths computed by
  ADR-0156, so T7.22's synchronization applies them unchanged. Functions, connections and groups also carry their
  accessories, cables and protections their lengths, and what was marked for deletion its mark.
* A harness or cable unit in the file carries its part number, description and accessories. The schematic's
  synchronization shows them as rows of their own to accept or leave.

### Schematic platform properties

* The document names the properties to show (`harness_platform`), and each object keeps the values the schematic had at
  the last *Reload* under its full device tag. They are copies, so formulas and drawings read them without the
  schematic. Disconnect in that section removes them everywhere.

## Alternatives considered

* **A second reader working on the schematic database directly**: it would duplicate the export's knowledge of
  harness membership and full DTs, and the two would drift; the in-memory export costs one pass over the project.
* **Storing hub states**: they go stale with every edit to the document or the source; computing them is a diff of
  two small lists.
* **Keying connections by object id**: ids differ between the schematic and any copy of it, and the exchange file
  has none; ends by full DT survive copies and are what the schematic's synchronization matches on.

## Consequences

* The hub works the same for a file and a project, and tests can drive it with a file.
* Rapid prototypes are ordinary parts of the project's parts copy, so placing, pins and wires need nothing new;
  replacing one by a library part is a change of the placement's part (HWS-052, later).
* Files written before this change load, without part data: their functions place only as rapid prototypes.
* A part the project and the open library both lack stops the run: the part navigator opens, and the part chosen there
  takes its place, which the hub then shows as a part mismatch.
