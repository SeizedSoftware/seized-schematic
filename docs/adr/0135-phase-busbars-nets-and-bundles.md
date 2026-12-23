# ADR-0135: Phase busbars, net optimisation and bundling

**Status:** accepted (2026-11-20) · **Spec:** RTE-008…010, RTE-029…032 (T8.19) · **Builds on:** ADR-0043 (definition
points), ADR-0057 (cable definition lines), ADR-0121 (3D routing), ADR-0122 (wire fabrication), ADR-0134 (inserted
routing connections)

## Context

Routing in 3D (ADR-0121) only routes connections whose function definition is routed (CAB-045's list). Wire fabrication
(ADR-0122) lists the routed connections. Placed connections come from the schematic: the connection update derives them
and keeps each one's id by its end pair (ADR-0037). Their function definition and DT reach them only through connection
definition points (ADR-0043). Unplaced connections hold their data themselves (ADR-0044).

T8.19 needs three things:

* **Phase busbars:** connections replaced by a mechanical conductor, which must leave routing and fabrication.
* **Daisy chains:** nets rebuilt as chains for wiring in 3D, while the schematic stays as drawn.
* **Bundles:** routed wires grouped into numbered bundles by ordered schemes.

The function definition library already has the connection definition *Phase busbar connection* and the
net-connecting definition *Phase busbar* (group "Phase busbar definition", no connection points).

## Decision

### Phase busbars

* **A phase busbar connection is a connection whose function definition is *Phase busbar connection*.**
  * The definition is not routed, so Route leaves the connection out.
  * Route now also removes the 3D routing connection of every connection it considers that is no longer routable. This
    is how a converted or drawn-over connection's wire vanishes on rerouting (RTE-010).
  * Wire fabrication lists routed connections only.
* **Generate (RTE-009):** offers the routable multi-line connections whose two ends are placed in the selected 3D
  items, and the phase busbar connections among them.
  * Converting sets the definition through `unplaced::set_data`. On a placed connection that writes to its definition
    point, as every navigator edit does.
  * The function definition is read-only to user edits, so these commands commit as program operations, like the cable
    sync.
  * It clears the connection's other data (the inherited data keys and the DT) and deletes its 3D routing connection.
* **Delete phase busbar connection** sets *Conductor / wire* back and clears the same data.
* **Assign phase busbar:**
  * Takes a DT and a part number.
  * Finds or creates a function of definition *Phase busbar* with that DT. It is created under the project root and
    is on no page, so it is a device without a page placement.
  * The part is added as its part reference.
  * The connections take the DT.
  * The busbar is then listed by the 3D mounting layout navigator like any device and placed from it (P3D-006).
* **Schematic insertion (RTE-010):**
  * A phase busbar is drawn as a definition line: a function of definition *Phase busbar* whose geometry is a line,
    with the next DT of online numbering.
  * The cable sync (CAB-002) handles it like a cable definition line, and the definition points it places carry its DT.
    They also carry the definition *Phase busbar connection*, so the crossed connections become phase busbar
    connections.

### Net optimisation (RTE-029, RTE-030)

* **A net is a connected set of 3D-relevant connections:** routable, not single-line, both ends placed in one layout
  space. They are joined at their end points.
  * Fixed connections (jumpers, direct, internal and every other non-routed definition) are not part of it and stay
    untouched.
  * Net-connecting functions do not join nets here. KNOWN-GAPS records it.
* **The chain is a Hamiltonian path over the net's points that minimises the straight-line distance between the end
  points' 3D positions.** Straight distance stands in for the routed length, which needs the chain first.
  * Nets of up to 10 points are solved exactly (Held–Karp).
  * Larger nets use the best nearest-neighbour start, improved by 2-opt.
  * *Close into a ring* adds the connection from the last point to the first.
* **Preview statuses:**
  * *New:* the net is not already a chain at most as long as the result.
  * *Cannot be optimized:* the net is incomplete (an end point not placed in the space), outside the size range, or
    already optimal.
  * Nets above the maximum are skipped and counted.
* **Applying:**
  * The schematic is not changed. The replaced connections are flagged *superseded by net optimisation*. The update
    keeps the flag, because it sets only the keys it derives.
  * Superseded connections are not routable, so their routes go on the next Route.
  * The chain is written as unplaced connections flagged *net chain*. They are routable and carry the data of the net's
    first connection (its inherited data keys and definition).
  * Optimising a net again first removes its earlier chain connections.
  * *Undo net optimisation* removes the chain connections and clears the flags.
* **Manual optimisation:** the clicked points in order, with *N* starting a new chain, give the same result.
  * It is refused unless the chains cover every point of the net exactly once, which also keeps the net one connected
    block.
  * *Route connections* routes the new ones at once.

### Bundling (RTE-031, RTE-032)

* **A bundling scheme** holds a name, a description, a filter (UI-023's filter on the connection), sorting criteria and
  new-bundle criteria. It is a scheme of the scheme store (ADR-0005), saved as one JSON text value.
* **A criterion** is a side (connection, source or target) and a key:
  * any property of the connection or of the end's function;
  * `dt`, the end's shown DT;
  * `point`, the connection point designation;
  * `net`, the net the connection lies in;
  * `x`, `y` and `z`, the end point's 3D position.
* **Running the schemes:**
  * Schemes run top to bottom over the selected routed connections, or the whole project.
  * A scheme takes the connections its filter passes that no earlier scheme numbered.
  * It orders them by daisy-chain priority, then by the sorting values, then by source and target.
  * A new bundle starts when any of these happens:
    * the sorting values change, because wires sharing all of them form one bundle;
    * a new-bundle value changes;
    * a prioritised net changes;
    * adding the wire would exceed the maximum number of wires or the maximum total cross-section.
* **Numbers:**
  * They start at the start value and step by the increment.
  * Numbers that connections outside the run already carry are skipped, so gaps fill.
  * Each bundle writes its number to *Bundle* and the scheme's name to *Bundle group*.
* **The preview rows** are source, target, the existing bundle and the new one. The new bundle can be edited before
  OK.

## Consequences

* The schematic stays the source of connectivity. The daisy chain exists only for wiring in 3D and fabrication, and
  undoing it is lossless.
* Straight-line chains can differ from the shortest routed chains where ducts force detours.
* The graphical-order criteria (grouping sign by enclosure and mounting panel, numbered in graphical order) and stacked
  point layers are not modelled beyond the `x`, `y` and `z` keys. KNOWN-GAPS records them.
