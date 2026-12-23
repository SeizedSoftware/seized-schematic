# ADR-0040: The PLC model

**Status:** accepted (2026-11-13) · **Spec:** PLC-001…003, PLC-005…011, PLC-013, PLC-035…038, EDT-009, FUN-032,
DEV-033, GED-048, GED-059 ·
**Builds on:** ADR-0018 (functions and devices), ADR-0020 (DT adoption), ADR-0021 (boxes), ADR-0037 (the connection
model)

## Context

A PLC is drawn from three kinds of function (PLC-003, PLC-005, PLC-007):
* **PLC boxes:** cards, racks, CPUs, head stations, power supplies.
* **PLC connection points:** inputs and outputs, supply points.
* **Bus ports:** network / bus cable connection points.

The PLC structure comes from their properties:
* configuration project, station, CPU names (PLC-001);
* rack, the rack a card is placed on, position (PLC-003, PLC-036).

Channels group an I/O point with its supply points, found graphically or by designation (PLC-008, PLC-009). Bus ports
of one device are connected without a drawn wire (PLC-007).

The function definitions (ADR-0018) already have the PLC box and PLC connection point groups, and the property
catalog has every PLC property. What is missing is the model on top of them.

## Decision

* **Nothing PLC-specific is stored beyond the catalog properties.** `plc.rs` derives everything else.
  * **Kind** (`plc::kind`): a PLC box is `Box`. A point of the network / bus cable group is a `BusPort`, or a
    `SwitchPort` for the switch connection definition. Any other point takes the type of signal of its first point
    that is an input or output (DI, DO, AI, AO), else it is a `Supply`.
    * A relay output (DO and a supply point) is therefore an output.
    * A multifunction point follows its signal (PLC-006); its definition now defaults to digital input.
  * **Card** (`plc::card`): the PLC box of the point's device (by device key) flagged main function, else its first
    box. Card data is read only there (PLC-003). A point joins a card by DT, so points may be drawn without a box
    (PLC-010).
* **CPUs** (PLC-001, PLC-036):
  * A box with the CPU flag is a CPU. Its first CPU name is the CPU's own name.
  * Its full name is `configuration project.station ID.name`; no part may contain a dot.
  * The component dialog refuses OK for a CPU without a name, with a dot in a part, or with the full name of another
    CPU.
  * Other cards list the full names of the CPUs processing them in CPU name slots 1…128, stored without gaps.
  * A point's address space is its card's first CPU.
* **Structure** (`plc::structure`): cards grouped by configuration project and station, then rack.
  * A card is on the rack its "placed on rack ID" names, else on its own rack ID.
  * Racks sort naturally by ID, those without ID last.
  * On a rack:
    1. the rack itself (a head station before a plain rack);
    2. the cards placed on the head station;
    3. the adjoined cards.

    Each group is ordered by position. The rack view (T4.23) shows this order.
* **Plug designations are adopted with the DT** (PLC-010, DEV-033).
  * A point without its own plug designation takes that of the PLC point it adopts its DT from (ADR-0020), unless its
    search is suppressed. This is derived, never stored.
  * On overview pages PLC functions search upward whatever the plot frame (left with the alternative direction).
  * A Shift move stores the adopted plug and channel designations on the moved points, as a Shift move keeps full DTs.
* **Channels** (`plc::channel`, PLC-008, PLC-009):
  * An active I/O point is its own channel. A deactivated I/O point counts as a supply point.
  * A supply point with a channel designation joins the active I/O point of its card and plug with that designation.
  * Otherwise, unless its search is suppressed, it takes the graphical search: the first point of its card on its page
    met going round it.
    * Nearest first.
    * At equal distance (0.01 mm), the first turning counter-clockwise from straight up; on overview pages from
      straight down.
    * A supply point met passes on its own channel, searched the same way from there, never revisiting a point.
    * This is how we read the spec's "straight on, then circle around both": a supply chain ends at the I/O point the
      last supply point is nearest to.
  * No channel is no error (PLC-009).
* **Bus ports** (PLC-007, `plc::bus_links`):
  * The connection update adds an internal connection (definition *Internal*, point type internal) between each bus
    port and the next of its group, on the first port's page.
  * A group is the placed, logical ports of one device and one bus system. The Ethernet family counts as one system
    and needs the same non-empty bus interface name.
  * Switch connection points group by device and physical network name.
  * Ports without a DT or bus system are left out.
  * Bus system, interface name and physical network enter the page's connection fingerprint, so changing them makes
    the page out of date.
  * Compatibility (`BusSystem::compatible`): the same system, two of the Ethernet family, or "Other bus systems" on
    either side. Matching on import uses it.
  * The bus systems are a stored code list (`BusSystem`); new ones go at the end.
* **Derived properties** (`plc::derived`), read wherever properties show:
  * the plug and channel designations as they apply (*automatic*);
  * a CPU's full name and a card's CPU names, semicolon separated;
  * the configuration project and station taken from the card;
  * a bus port's configuration project: its own, else its box's.
* **Checks** (`plc::messages`; the project check comes with Phase 5) report:
  * CPUs without a name, with a dot, or sharing a full name;
  * I/O points of one card, plug and representation sharing a designation. The same point on an overview page is a
    cross-reference, not a duplicate;
  * two active I/O points of one card and plug in one channel;
  * an address used twice in one CPU;
  * a logical network with more than one master.
* **Insertion** (PLC-011):
  * *Insert > PLC box* and *PLC box (polygon)* draw a box like a device box (ADR-0021) with the PLC box definition;
    its properties follow.
  * *Insert > PLC connection point* is a drop-down of DI, DO, AI, AO, power supply, card power supply and bus port,
    placing starter symbols 35 and 47–52.
  * A PLC point placed in a PLC box takes the box's DT even with "number nested components" on: it is a point of the
    card.
* **Tabs** (PLC-035…038):
  * The *PLC box*, *PLC connection point* and *Bus port* tabs are the dialog's main tab, the one named after the
    definition's category; a bus port's is named *Bus port*. Their PLC fields follow the DT, designations and
    function text there.
  * Boxes have a *PLC structure data* tab as well.
  * The fields edit the catalog properties through the properties table and show the derived values beside them.
  * CPU names have their own field.
* **Representations** (EDT-009, PLC-010, PLC-013):
  * A placed function now takes the representation type of its page: single-line on single-line pages, overview on
    overview pages, graphical on graphics pages. This applies to every function, not only PLC ones.
  * A PLC point's **identity** (`plc::identity`) is its card's DT plus:
    * for a bus port: its bus interface name and plug designation;
    * otherwise: its function definition, plug designation and connection point designation.

    The address does not count.
  * The points with its identity in other representations are its **counterparts**.
  * **Cross-references:** a PLC point refers to its counterparts, and only to them, as the representation matrix
    allows (EDT-018): schematic to overview, overview to schematic.
  * **Shared data:** OK in the component dialog passes the properties the edit changed on to the counterparts, in the
    same undo step:
    * Copied as they are: address, data type, signal range and deactivation; for bus ports, all the bus data.
    * Never copied: designations and the plug, which identify the point.
    * Function text:
      * from a schematic point to an overview point: its own text, else its path's;
      * from an overview point to a schematic point: set on the point.
    * Symbolic address: from a schematic point when it has one; from an overview point always.
  * The spec's "overwrite the path text the schematic point shows" is not done: one path text feeds a whole path,
    and writing it from one point's dialog would change every other component in that path. The text is set on the
    point instead, which overrides the path text for that point only.
  * **Path function texts** (GED-059): on an overview page a PLC point without its own text shows the automatic
    text of its multi-line counterpart.
  * **Extended adoption** (GED-048): a project setting. With it on, PLC points search their whole path:
    1. against the connection direction first, nearest first;
    2. then along it;
    3. then the paths before it (to the left, or above).
* **Transfer** (FUN-032), when a function is assigned to a component:
  * The target keeps its plug and channel designations when the source has none.
  * The source's are passed when the target has its own, or when the target would adopt another value.
  * When the target would adopt the same value, nothing is stored.

  Delete placement stores what a PLC point adopted on the unplaced function.
* **Bus ports in block properties** (PLC-002): block formats of functions reach the first five single-line bus ports
  of their device (`bus_port:1` … `bus_port:5`), ordered by plug designation, then connection point designation.

## Alternatives considered

* *A PLC object class beside functions:* PLC boxes and points are placed, numbered, adopted, cross-referenced and
  reported like other functions. A class of their own would duplicate all of that.
* *Storing channel membership:* it changes with every move of a point, and the spec makes it graphical.
* *Connecting every pair of a bus port group:* a chain gives the same net with n − 1 connections instead of
  n(n − 1)/2.

## Consequences

* Remainders handed on:
  * T4.23: the navigator, the rack view and the views by DT, address and channel.
  * T4.24: addresses (the PLC addresses of online numbering included), symbolic addresses and data types by PLC type.
  * Phase 5: the project check showing `plc::messages`, parts and function templates.
  * Phase 6: macros, and the macro and device-selection triggers of FUN-032.
  * Channel symbols on PLC overview pages come with the PLC navigator's channel view (T4.23).
  * T4.26: global editing, which writes each property back to the representation where it was entered.
  * AutomationML and the other exchange formats are `[later]`.
