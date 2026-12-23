# PLC Data, PLC Schematic Generation and Address Formats

## Overview
This area covers everything Seized Schematic needs to plan and document programmable logic controllers (PLCs) and the bus systems around them: modelling PLC cards, racks, I/O connection points, channels and bus ports; assigning PLC addresses and symbolic addresses according to per-controller address formats; exchanging address lists (assignment lists) and complete hardware/network configurations with external PLC configuration programs; and automatically generating PLC schematic pages (single-line, multi-line, I/O overview, rack layout) from unplaced PLC functions and macros. PLC data lives in the same project database as all other devices and is editable from schematic pages, overview pages, a dedicated PLC navigator, a tabular editor and a project-wide assignment list. Address formats and assignment-list formats are user-definable "schemes" so that any controller family can be supported without code changes.

## Concepts and data model

### Core entities
| Entity | Description |
|---|---|
| PLC box | A device (function) representing a PLC card, rack, head station, CPU, power supply, bus coupler, etc. Drawn as a rectangle or polyline on schematic or overview pages. Has a device tag (DT). May be a main function (carries the card data) or an auxiliary function. |
| PLC connection point | A function belonging to a PLC box (matched by DT). Categories: I/O connection point (digital in/out, analog in/out), multifunction (configurable) connection point, channel power supply, card power supply, variable-pin connection point, internal/general, network / bus cable connection point (bus port). |
| Channel | Group of connection points of one card plug that share one address: one signal I/O connection point plus optional supply connection points. |
| Rack / head station | A PLC box that carries other cards. Cards on the same rack are implicitly connected by a backplane. |
| CPU | Identified by full name `[Configuration project].[Station ID].[CPU identifier]` (no component may contain a dot). Unique project-wide. |
| Configuration project | Name that groups PLC boxes, bus ports and I/O points into one exchangeable PLC configuration. Stations are subsets inside it. |
| Station | Subset of devices in a configuration project (racks, CPUs); has a station ID. |
| Assignment list | Per-CPU table of address, data type, symbolic address, symbolic-address group, function text, direction; includes free (unused) entries. |
| Scheme (PLC-specific settings) | Named per-project bundle of address formats, address identifiers/data types, assignment-list format and symbolic-address format. Assigned to a CPU; the project-level scheme is the fallback ("from settings"). |
| Drive | Label (1 to 64 per function) grouping motors, converters, encoders, etc.; a drive device type can be stored per function and on the part. |
| PLC subdevice | One of up to 12 integrated modules inside a single PLC device, each with its own address range. |

### Key rules shared by several requirements
- **Identification of an I/O connection point:** DT of its PLC box + plug designation + connection point designation. For bus ports: DT + bus interface name + plug designation + connection point designation. The address is never identifying; it must be unique inside a CPU. Connection point designations are unique per card (or per plug when plugs are given); connection point descriptions are unique per channel.
- **Several placements of one logical PLC connection point** (single-line, multi-line, overview) are cross-referenced when their identifying data match; data of all placements is merged for global editing, reports and export and redistributed on import.
- **Automatic properties:** several properties exist as a manual value plus an "automatic/determined" value (symbolic address, function text, plug designation, channel designation, configuration project at bus ports). The automatic value shows the manual value when present, otherwise the derived one.
- **Scheme resolution:** operations that format addresses use the scheme assigned to the CPU of the affected box; if none, the project scheme. Imports/exports of lists of different controllers require the right scheme.
- **Address range of a card:** start address + data length (bits); a second start address / length exists for outputs of mixed cards.
- **Representation types:** single-line, multi-line, overview (and report). Property synchronisation never overwrites automatically derived values.
- **Locking:** the schematic-generation dialog locks the whole project while open.

### Property inventory (names kept short)
PLC box: Configuration project, Station ID, Rack ID, PLC card is placed on rack ID, Position (slot/module), CPU (flag), CPU name [1..128], PLC-specific settings scheme, Bus coupler/head station, Power supply, Bus distribution device, PLC card is placed on head station, Manage bus ports at the superior device, Start address of PLC card, Start address 2 of PLC card, data length inputs/outputs, address range properties for one legacy exchange format, PLC type designation, Device description file name, Device description index in file, Object description, PLC card name, template identifiers (device, station), per-subdevice properties, AutomationML GUIDs.
PLC connection point: Address, Data type, Symbolic address (manual / automatic / determined), Symbolic address group, UDT name, UDT data type, Function text (manual / automatic / common), Plug designation (+automatic, suppress search), Channel designation (+automatic, suppress search), Type of signal, Signal range, Deactivated I/O connection point, Do not include in addressing, Without sensor/actuator search for symbolic address, Subdevice index, Marked for deletion, Direction.
Bus port: Bus system, Other bus system name, Bus interface name (+ main bus port flag), Physical network name / bus ID / bus ID 2, Subnet mask, Logical network name, Logical network bus port is master, Ignore missing bus ID, Configuration project override.

## Requirements

### PLC-001 Controller, configuration project, station and CPU structure `[core]`
**Shall:** Seized Schematic shall let one project hold several PLC controllers and bus systems, distinguished by configuration project, station ID and CPU.
**Details:**
- Several bus systems may attach to one PLC, and one bus system may contain several PLCs; addresses are always attached to a CPU so controllers can be told apart.
- All PLC boxes, bus ports and I/O points carrying the same configuration project form one PLC configuration; I/O points inherit the configuration project through their PLC box. Bus ports may override it only when it differs from their box.
- A configuration project may contain several stations and bus connection points; a station may contain several racks and one or more CPUs. Racks and CPUs are PLC boxes.
- A successful configuration exchange requires at least one CPU on the main rack of the configuration project.
- CPU full name format is `[Configuration project].[Station ID].[CPU identifier]`; each part must be free of dots; the name must be unique in the project; example "Siemens SIMATIC S7.Station 300.1".
- Using the configuration project property one can export/import a whole controller, several networks, or part of a network.
**Acceptance:** Create two CPUs in different configuration projects; each has an independent address space and a name containing a dot is rejected.

### PLC-002 Network structure and bus-capable devices `[core]`
**Shall:** Seized Schematic shall represent bus systems graphically through bus ports so that network structures can be derived and exchanged.
**Details:**
- Network structure is derived from bus ports that are drawn and connected on single-line pages; for the AutomationML exchange format, connected multi-line bus ports are used as well; all other formats consider only single-line representation.
- An additional overview display may exist but is never used to derive networks.
- Recommendation: use single-line drawing; if a bus port exists in both single- and multi-line form, enter bus data on the single-line port. On import bus ports are matched by bus interface name + plug designation; the connection point designation is not identifying and may be empty.
- Bus-capable devices (converters, motors, valve terminals, etc.) have bus ports but no I/O points. They are modelled either as several functions sharing one DT (main function e.g. the motor) or as a device box with device connection points (main function is the box). They take part in export/import.
- Devices with I/O points, or needing further PLC structure data (CPU, power supply, I/O card, communication module, switch), must be PLC boxes.
- Block properties of a PLC box/device must be able to show data of its first five single-line bus ports (format element "network/bus cable connection point (single-line)", index 1 to 5).
**Acceptance:** A motor with a bus port sharing a DT is exported as a bus-capable device; bus data entered at a single-line port shows up in the box via the block property.

### PLC-003 PLC cards, card power supplies, racks and head stations `[core]`
**Shall:** Seized Schematic shall model PLC cards as PLC boxes with optional distributed representation, card power supply, rack and head-station semantics.
**Details:**
- A card may be drawn as several boxes; card data is entered on the box flagged main function; data on other boxes is ignored by reports.
- Card power supply and channel power supply connection points are typically drawn separately; several card supply points may share one connection point description.
- A rack is a PLC box; devices on the same rack are assumed linked by a backplane without separate configuration.
- A head station (field-bus station) is the first card of a station, always also a rack, and holds the bus ports. Further cards may sit on it, integrated in it, or be adjoined next to it.
- Rack numbering for the AutomationML format: values from 0, 0 is the main rack, unique and gap-free per station; extension racks use values above 0 and are connected to the main rack via bus ports.
**Acceptance:** A head station with one integrated and one adjoined card appears in the rack view in the right order.

### PLC-004 Drives `[ext]`
**Shall:** Seized Schematic shall allow functions to be assigned to drives.
**Details:**
- A function may belong to up to 64 drives (indexed property "Drive").
- For drive members a "Drive: Device type" (e.g. synchronous motor, converter, encoder) may be set; it is shown from part reference data, may be stored as a part property and is copied to the function at part selection. Values are normally specified by the manufacturer.
- The drive property is identifying in tree displays and is single-language.
- Drives feed the drive-oriented navigator view and (optionally) the AutomationML export.
**Acceptance:** Assigning a motor and converter to drive "3" lists both under drive 3 in the drive view.

### PLC-005 PLC I/O connection points `[core]`
**Shall:** Seized Schematic shall provide I/O connection points that belong to a card or channel with the listed properties and uniqueness rules.
**Details:**
- Each point has a connection point designation (mandatory) and often a description.
- Properties: symbolic address (manual or automatic), function text (manual, or derived from the schematic path text if none is set at any function; for channel symbols the text is taken from the symbol insertion point, not from the point), plug designation (taken from the left/above like terminals; the plug is not a navigator object, only identification information also printed in report targets such as "-A1-X1:1"), channel designation (manual or automatic; for supply points normally graphical, manual entry only when no graphical assignment is possible; equal channel designation within a plug suffices), data type (BYTE, WORD, ... determines the addressing range used by automatic addressing), type of signal (determines kind for adjustable points; also used in the cross-reference display on overview pages; an option allows cross-references at supply points too), signal range (free text such as 0...10 V, 4...20 mA; can live in part function templates and is transferred on part selection; identifying at device selection; usable as filter in tables, shown in the navigator list, selectable in blockwise dialogs).
- The address is optional at planning time and can be added later by automatic addressing or from an assignment list.
**Acceptance:** Two points with the same designation on the same card but different plug designations are accepted; same plug and designation is flagged.

### PLC-006 Configurable (multifunction) connection points `[core]`
**Shall:** Seized Schematic shall support PLC connection points whose kind (input/output) is selected by their type of signal.
**Details:**
- Function definition "PLC connection point, multifunction"; default type of signal is digital input.
- If the type of signal is digital input, digital output, analog input or analog output the point behaves like the matching ordinary I/O point; any other signal type makes it a supply point.
- Workflow: insert any I/O points, switch the function definition to multifunction, then set the signal type in the connection point logic.
- In exchange formats such points are written as normal I/O points; on import they are reconverted when the matched part has a function template with the multifunction definition.
**Acceptance:** Changing the signal type of a multifunction point from digital input to digital output changes its addressing identifier and direction.

### PLC-007 Network / bus cable connection points `[core]`
**Shall:** Seized Schematic shall provide bus-port function definitions that are net-connecting and signal-transmitting, with compatibility and automatic internal connections.
**Details:**
- Identity: DT of PLC box + bus interface name + plug designation + connection point designation.
- Ethernet-family bus systems are mutually compatible: BACnet, CC-Link IE (Control, Field, Field Basic), EtherCAT (also G, P), Ethernet, EtherNet/IP, Modbus-TCP, Powerlink, Profinet, SERCOS III, SSCNET III, VARAN. This permits alternatively usable interfaces.
- Part function templates carry the bus system. On part assignment a bus point overrides a template if bus systems are identical or compatible; a template with "Other bus systems" matches any.
- On import, import-file points are matched to project points if bus systems are identical or compatible; otherwise new points are created.
- Automatic internal connection between points with same DT and same bus system: (a) general bus points (for Ethernet-family also the same non-empty bus interface name; data should be entered at the main bus port; a check detects contradictions); (b) switch connections of passive devices (terminals, pins, passive switches, repeaters) treated like busbar points, all mutually connected and requiring the same physical network name; the network continues through them in network tracking.
- Bus ports with empty DT are ignored in the search (speed).
- For the AutomationML format, ports in the same bus system and physical network count as connected even with different DTs; a check reports them as unconnected, which may be ignored when intended.
**Acceptance:** Two general ports with same DT, bus system and interface name are connected without a drawn wire; a Profinet port imports onto an Ethernet port.

### PLC-008 Channels and deactivated I/O points `[core]`
**Shall:** Seized Schematic shall model PLC channels, including channels with several candidate I/O points and safety channels.
**Details:**
- A card may hold many channels (8, 16, 32 typical); each channel has one unique address. Address-relevant data (symbolic address, function text) is stored at the DI/AI/DO/AO function of the channel.
- A channel may consist of a signal point plus supply points (e.g. three-wire sensor). Assignment of supply points is graphical or via channel designation.
- A channel may contain several I/O points but only one may be active; the others carry "Deactivated I/O connection point" and are treated as supply points (e.g. an address from the channel overwrites them when addressing a filled address). This lets one macro/part serve different wirings (current vs voltage measurement); the user activates the matching point after placing.
- Safety controllers: channels checked for equality/difference may share a symbolic address in external tools; because symbolic addresses are unique per CPU, only one point per channel is active and the others deactivated so they are not exported with inaccurate data. To post-address them, the combined points share one channel designation.
**Acceptance:** A channel with two I/O points, one deactivated, exports exactly one symbol-table entry.

### PLC-009 Channel membership of supply points `[core]`
**Shall:** Seized Schematic shall determine automatically which supply connection point belongs to which I/O point from the graphical arrangement.
**Details:**
- Schematic pages: the search starts at the supply point going upward, then continues counter-clockwise at the same distance (in steps comparable to clock positions), enlarging the distance upward each ring; it stops at the first I/O point found, which defines the channel.
- If a supply point is met, it is assumed to belong to the same channel; the search continues straight in the same direction until the original distance from this new supply point is reached, then circles around both points. Meeting a third supply point proceeds likewise (straight, then circle). Examples: supply V belongs to point 1; V1 and V2 belong to 2 and 14; V3 also to 14.
- Overview pages: same principle, but the search proceeds and widens downward.
- No error is reported if no channel is found for a supply point (may be intentional).
**Acceptance:** A supply point drawn above an input is assigned to that input's channel on a schematic page.

### PLC-010 Editing PLC data in schematic, overview and reports `[core]`
**Shall:** Seized Schematic shall allow identical PLC data to be created and edited on schematic pages, overview pages and in navigators, kept in sync through cross-references.
**Details:**
- Hardware data (e.g. connection point designation) changed in the schematic is not changed in the overview; the other synchronised properties follow the rules below.
- Scaling a schematic page scales PLC box property texts like other components; panel-layout pages do not scale them.
- PLC boxes/points can be created in the graphical editor or predefined (unplaced) in the PLC or device navigator and placed later. Points may be inserted without a box; DT assigns them to a box.
- Cross-reference: inserting a point whose identifying data (DT, function definition, plug designation or bus interface name + plug, connection point designation, then address) equals an existing one creates a cross-reference displayed on schematic and overview. "A1:1" on plug X1 differs from on plug X2.
- Bus ports present in several representation types need the bus interface name in all of them for global editing and reports; the project clean-up has a "synchronize bus interface names" option.
- A PLC card plug may be placed on its own page; clean-up can transfer connection point designations to the connected pins.
- PLC configuration, power supply and I/O assignments may be drawn on separate pages with automatic cross-references, or mixed; in mixed drawings the box flagged main function shows the cross-references.
- DT adoption: a point without its own DT adopts one by search direction; for PLC points the same search also adopts the plug designation. On overview pages the search direction is always upward regardless of plot frame orientation; it can be toggled to left on the point.
- Overview pages (page type overview) show physical cards, which inputs/outputs are used or free, their function and page; they can be drawn even if no PLC function is placed (creating reusable cards/points); placing already existing points shows cross-references.
- Reports: forms can use data of a connected PLC point via a placeholder element; PLC diagrams and PLC card overviews are available as report types.
- Property synchronisation (multi-line/single-line/overview): automatic values (function text, symbolic address) are not overwritten.
  - Function text schematic to overview: if the schematic point has none, the path function text is passed, else nothing. Overview to schematic: transferred only where a function text already exists: existing text is overwritten; otherwise an existing path text is overwritten; otherwise the text is set on the point.
  - Symbolic address schematic to overview: if schematic has none, the value found by sensor/actuator search is passed. Overview to schematic: always overwrites.
**Acceptance:** Draw a card overview first, later place a schematic point with the same designation and see both cross-referenced.

### PLC-011 Inserting PLC boxes and connection points `[core]`
**Shall:** Seized Schematic shall offer insert commands for PLC boxes and PLC connection points on schematic and overview pages.
**Details:**
- PLC box command: draw a rectangle (a polyline variant is available via a dedicated symbol and a "complete polyline" menu action), then enter card data in the properties dialog.
- PLC connection point command (drop-down with all point kinds, bus port included): place inside a box (adopts the box DT; additional properties shown read-only) or outside a box.
- When the parts are known, a card can be inserted as device from the insert center and its I/O points, card supplies and bus ports placed one after the other, with function definition (and plug designation for bus ports) shown as a placement hint; a key cycles through the functions.
- Before inserting or copying points the PLC-specific settings must be correct, or wrongly formatted addresses may be suggested; with multi-user operation automatic addressing should be disabled.
**Acceptance:** Placing a point in a box gives it the box DT and an automatically formatted address.

### PLC-012 Creating, placing and rack-editing PLC objects via navigator `[core]`
**Shall:** Seized Schematic shall create unplaced PLC boxes/points in the navigators and place them later, including bulk rack data entry in a table.
**Details:**
- New: choose a function definition; edit properties (e.g. new DT); the unplaced object appears in tree/list.
- Place: the place dialog offers representation type (single-line, multi-line, overview) and part macro (default if part has a macro); keys browse macro representation types and variants, page through functions, and restart main-function placement after auxiliary placement. A box is then drawn as rectangle, a point as a symbol.
- Property tabs: PLC box and PLC structure data for cards; PLC connection point (and Bus port for bus points) for points.
- A single-line PLC configuration is needed for exchange; multi-line is optional (see PLC-002).
- Table editing of rack data: place items single-line or on overview, select the rack's items, open table editing with a scheme showing Main function, Placement, Rack, PLC card is placed on rack ID, Position (slot/module); sort by placement then main function; enter the rack value at the rack, copy to the cards, then enter positions.
**Acceptance:** Rack, card rack-ID and slot values entered in the table appear in the rack-oriented view.

### PLC-013 Multi-line display of bus ports `[core]`
**Shall:** Seized Schematic shall show bus ports in single-line and optionally with all contacts in multi-line.
**Details:**
- Part function templates represent each bus port (one plug) as one template; part macros combining a single-line and a multi-line variant let bus ports be single-line while other points are multi-line.
- A plug designation (and bus interface name if needed) or connection point designation must be on the single-line port so templates overlap correctly.
- A single-line port may also be placed with representation type multi-line.
- Full-contact multi-line: place a bus port (single-line type), set its number of connection points, then place from navigator choosing a symbol with the matching pin count, representation multi-line. Navigator then shows linked single-line and multi-line ports synchronised and overlapping the template. The multi-line port may only be placed once with all contacts in one symbol.
- Detailed standard bus cabling can be shown via a cable assignment diagram instead.
**Acceptance:** A 4-contact bus port placed multi-line synchronises its data with the single-line port.

### PLC-014 PLC navigator views `[core]`
**Shall:** Seized Schematic shall provide a PLC navigator tree with five selectable views and list view.
**Details:**
- All PLC data (boxes, points, function templates, empty boxes, boxes with only templates) appears in every view.
- DT-oriented: by device tag within project structure.
- Address-oriented: by address; I/O points below the address, supply points below their address if given; marker for unplaced points; grouped below the CPU when a CPU is set.
- Channel-oriented: by channel designation; I/O and supply below; icons show safety-relevant content and unplaced content; points without channel designation (manual or automatic) are ordered by DT.
- Rack-oriented: racks with their cards (and bus IDs) in slot/position order, functions below cards; head station: cards placed on/integrated first, then adjoined cards; sub-slots shown as "slot.subslot" (e.g. 2.1). The rack box function text can be shown via the configure-representation object "PLC box (rack-oriented)" using a block format with separator.
- Drive-oriented: levels configuration project, drive and station ID; functions without drive are listed too; requires assignment to a configuration project and/or station.
- Icons per view distinguish configuration project, station, CPU, drive, channel, rack, card on rack, card on rack that is a rack, card on/in head station (also rack), invalid rack ID.
- Configure representation selects displayed properties; filters limit data (examples: PLC address not empty; function group "PLC connection point, I/O, 1 connection point").
**Acceptance:** Switching to rack-oriented view lists cards ordered by position with head-station cards first.

### PLC-015 PLC navigator dialog and context actions `[core]`
**Shall:** Seized Schematic shall provide a PLC navigator dialog with tree/list, filtering and context actions.
**Details:**
- Opened from the devices ribbon or the navigator menu of any editor; edits whole PLC or single cards; each card lists card data, supply points, addresses (channels) and the points under them; parts assigned to a card are shown and their macro can be dragged to a page.
- List view default columns: automatic function text, address, symbolic address; all PLC properties selectable.
- Filter drop-down: all saved filters; selecting activates it for tree and list; "not activated" entry; filter dialog to create/edit/delete/copy/export/import; context menu Deactivate / Activate last; quick-input rows to alter filter values.
- Context menu: New (function definition selection), New functions (generate several functions with a numbering pattern for a new or existing DT), New device (part selection), Delete (with prompt; deletes placed and unplaced; deleting a placed function removes its placement and may change connections), Place (modifiers: individual functions mode; open place dialog), Assign (attach function to cursor and click a component; requires equal or more connection points than the component; multiple selected are assigned consecutively by click or frame), Edit (on rack: edit rack dialog), Addressing (on points), edit/delete revision marker, Go to (cross-referenced / all representation types / graphic), insert into search results, list with preselection (tree), select in tree (list), View (tree), Edit in table, Properties, Properties (global).
**Acceptance:** Delete of a placed point removes its placement from the page after confirmation.

### PLC-016 Channel-oriented placement workflow `[core]`
**Shall:** Seized Schematic shall support device-oriented and function-oriented insertion of channels.
**Details:**
- Device-oriented: create a card via New device. If the part has only function templates, a box with templates only results; if it has multi-line macros, templates are overlaid by macro functions, using macro variants in turn until none contains matching points; leftover macro functions stay as unplaced functions. Then mark a channel, Place, choose representation type; the part macro is used if present else macro selection opens; a modifier starts "individual functions" mode.
- Function-oriented: place multi-line or page macros containing PLC channels, then assign unplaced functions or templates of the channel. Parts without macros are advisable for individual assignment. Because of DT adoption, unassigned points may temporarily appear twice under a channel (unplaced with inherited DT and placed overlay) until all are assigned.
- Macros should contain only PLC points (no boxes); boxes in them must not have a part. A "number with ?" mode while placing marks target functions; remaining wiring can be numbered later.
- Assign: mark channel, choose Assign; functions are assigned individually to targets placed in the schematic. Source and target function groups must match else a message appears. Multiple targets at once via a frame or by grouping per channel; sources are taken in navigator order and targets by graphic order. Drag and drop with a modifier does the same. Alternative: blockwise use-existing action.
- Representation types: one source representation is assigned to the matching target regardless of type; several selected representations: the one with the same type as target is used, else the global-editing sequence picks the source; the cursor shows the type; a key toggles.
- Once a channel has a placed multi-line I/O point, the "unplaced" icon disappears.
**Acceptance:** Assigning three templates of a channel by framing three placed targets maps them in navigator order.

### PLC-017 Addressing modes, fixed addresses and address ranges `[core]`
**Shall:** Seized Schematic shall support manual, subsequent and automatic addressing of PLC connection points.
**Details:**
- Manual: typed in the point's Address field. Subsequent: reassign addresses of many already addressed points at once (devices ribbon, PLC group, Address). Automatic: address assigned when a point is inserted, copied or placed from macro.
- Each CPU should have a scheme; subsequent and automatic addressing use the CPU's scheme, else the project scheme. Insertion via symbol/macro selection or copying uses the project scheme. If a CPU has no scheme, wrongly formatted addresses may be suggested.
- If entered start address and address format disagree during subsequent addressing, a message is shown and the user must fix start address or format.
- Points with "Do not include in addressing" keep their address and are omitted from addressing and result previews; the flag must be set on every representation type used.
- Cards with both inputs and outputs can have two start addresses (Start address of PLC card; Start address 2 of PLC card), usable as configuration value.
- Checks: address outside the card range and overlapping ranges of different cards require start address and data length (inputs and/or outputs); range = start + length, length being bits up to next free address.
- Devices with several modules use up to twelve PLC subdevices (see PLC-023).
**Acceptance:** A point flagged "do not include in addressing" retains its address after a subsequent addressing run.

### PLC-018 Automatic addressing on insertion `[core]`
**Shall:** Seized Schematic shall provide a project setting that turns automatic addressing on insertion on or off.
**Details:**
- Controlled by a "PLC addresses" option in the designations section of the online numbering formats (project settings, devices, numbering online). Enabled by default in a fresh installation.
- Increment and format come from the CPU's scheme, otherwise the project scheme; applies to insertion, macro insertion and copying.
- When disabled the address field stays empty and addresses must be entered manually.
**Acceptance:** With the option off, a newly inserted point has an empty address; with it on, it has the next formatted address.

### PLC-019 Address PLC connection points dialog `[core]`
**Shall:** Seized Schematic shall provide a dialog that addresses a selection of PLC points of one CPU.
**Details:**
- Selection from graphical editor, navigators or page navigator; if points belong to several CPUs a CPU choice dialog comes first. Only selected points are addressed; selecting both schematic and overview placements gives both the same address, otherwise they differ.
- Scheme drop-down defaulting to the CPU's (or project's) scheme; the choice is not written back to the CPU; display of configuration project, station ID, CPU.
- Check boxes for digital and analog; each enables start value fields Inputs and Outputs with an example address (including identifier; identifier entry optional). Fields are disabled when all counters of the format use a configuration value.
- Sorting (always first by card DT): by graphical placement (only meaningful if all are placed); by channel designation (only meaningful if channel designations exist); by connection point designation with plug designation sorted ahead (A1-X1:2 before A1-X2:1).
- "Apply to entire CPU" extends addressing to the whole CPU; then function templates selected in navigators are not addressed; without it, selected templates are included.
- A "preview of result" check box leads to the preview dialog (PLC-021).
**Acceptance:** Addressing digital inputs from I0.0 sorted by channel gives ascending addresses in channel order per card.

### PLC-020 Reassign PLC addresses (assignment list) `[core]`
**Shall:** Seized Schematic shall re-address selected entries of the assignment list and write the result back to the project functions.
**Details:**
- Applies to free and used addresses; selection spanning CPUs prompts for one CPU.
- Shows scheme (read-only), configuration project, station ID, CPU.
- Addressing drop-down lists the addressing types defined in the scheme's Addresses tab; input bit and output bit re-address digital points, all others analog points.
- Start address field with format hint.
- Configuration values of the address format are not used here because the assignment list only has point data, not box data.
- Optional preview of result (PLC-021).
**Acceptance:** Selecting five used input bit addresses and starting at I10.0 renumbers them and updates the points.

### PLC-021 Preview of addressing result `[core]`
**Shall:** Seized Schematic shall preview and allow manual editing of new addresses before applying addressing.
**Details:**
- Table of newly addressed points with DT (identifying), connection point designation with plug, symbolic address, function text, old address and editable new address; others read-only.
- A cell is highlighted red when the new address is assigned more than once (e.g. already used elsewhere).
- Points with "Do not include in addressing" are not shown.
- Same dialog for point addressing and for assignment-list reassignment.
**Acceptance:** Editing a new address to a duplicate turns the cell red but can still be accepted.

### PLC-022 Generating start addresses of PLC cards `[core]`
**Shall:** Seized Schematic shall compute card start addresses from data lengths.
**Details:**
- Preconditions: data length for inputs/outputs (or subdevice equivalents) entered on cards; the scheme's address format uses the configuration value "Start address of PLC card".
- Selection: cards in navigators/editor, pages, or the project; devices ribbon, PLC group, Start addresses. A CPU choice appears if cards belong to several CPUs.
- Dialog: Start value for inputs, Start value for outputs (for the first card), "Apply to entire CPU", "Preview of result" (editable; conflicts red; can still be written back, conflicts also found against unselected cards of the same CPU).
- Existing start addresses are overwritten. The order of generation follows the rack-oriented view order of the cards.
**Acceptance:** Three cards with 16-bit inputs starting at 0 receive 0, 2, 4 as byte start addresses.

### PLC-023 PLC subdevices `[ext]`
**Shall:** Seized Schematic shall support up to 12 integrated modules (subdevices) in a PLC device.
**Details:**
- Required per subdevice x (1 to 12): Name, Position (slot/module), Start address inputs, Start address outputs. Name and position identify the subdevice and are set at the PLC box (filled from the parts database on part selection); start addresses are entered at the box in the project (not in the parts database).
- Optional: Data length inputs/outputs (bits; used only for checks and address-space output; enter the maximum required length even if fewer I/O are used), safety address source/target (entered on safety network participants), safety address upper/lower values (display only, set on import).
- Special (independent device identification): PLC type designation, device description index in file.
- Each I/O point or bus port carries a "PLC subdevice: Index" (e.g. 3); needed for automatic addressing and exchange; can be stored in part function templates.
- A subdevice is exported if it has at least one start address, bus port, I/O point or device identification.
- Identification: if the library treats subdevices as integrated, only the main device's type designation/description file is used and the subdevice identification fields stay empty. If subdevices are independent devices, identify them by type designation or by file index and use the same method as the main device. Type designation must match the manufacturer catalogue notation. File indexes in the AML format carry a context prefix: D/ (device), R/ (rack), DAP/ (device access point), M/ (module).
**Acceptance:** A card with two subdevices addresses each point from its own start address using the subdevice index.

### PLC-024 Symbolic addresses `[core]`
**Shall:** Seized Schematic shall manage manual, determined and imported symbolic addresses for PLC points and channels.
**Details:**
- Three properties: manual Symbolic address, Symbolic address (automatic) (manual if present else determined), Symbolic address (determined) (from target tracking). Manual entries override imported ones.
- Several channels may share a symbolic address; export is correct when they have the same symbolic address, PLC address and data type, or the same symbolic address with consecutive PLC addresses.
- UDT support (exchange format 1.3 and later): Symbolic address: UDT (name) and UDT (data type), single-language, no decimal point. Full symbolic address is UDT name + symbolic address and must be unique in the CPU; the UDT structure lives only in the external tool.
- Automatic generation: enabled in the scheme's symbolic-address tab. Target tracking follows connections from a PLC point to the connected sensor (from inputs) or actuator (from outputs) and takes its identifying DT. Sensor/actuator nature comes from "Signal type" in the function's connection point logic, which also decides where tracking continues. If none is found, the DT of the last function reached is used. Identifier blocks can have prefixes replaced or be hidden, and connection point designation may be included.
- Search may end badly because: input search ends at an actuator, output search ends at a sensor, search ends at an undefined point, or at a source point. Because sensors with change-over contacts or three-wire initiators need two directions, the logic has "Target tracking (PLC) to" naming the continuation point. If no continuation is defined, that component is the target.
- Overview-type I/O points have no connections; they take the determined symbolic address of the related multi-line/single-line point.
- Determined values need current connections (regenerate if needed). Where the controller forbids special characters, the DT prefix characters can be replaced in the scheme.
- Project settings: "use address if search unsuccessful" and per-point "without sensor/actuator search" (see PLC-025, PLC-038).
- Import fills symbolic addresses of the selected CPU; export can output symbolic address and connected target separately (the determined target column cannot be re-imported).
- Card states (LEDs, operating state) can be predefined as free symbolic addresses in the assignment list without channel or point; they are exchanged and become usable after import. To show them with texts in the schematic, place a symbol with function definition "PLC connection point, internal, general" (default symbol without graphics, no connections needed).
**Acceptance:** An input wired to a sensor with DT -B1 shows -B1 as determined symbolic address.

### PLC-025 Project PLC settings `[core]`
**Shall:** Seized Schematic shall provide project-wide general PLC settings.
**Details:**
- Reached from project settings (devices, PLC) or from the assignment list "Extras, Settings".
- Use address if search for symbolic address is unsuccessful: copy the address into the determined symbolic address when tracking finds nothing or the point is unconnected; otherwise determined stays empty. No effect on overview-type points.
- Treat sensors and actuators equally: tracking ends at the first sensor or actuator; otherwise inputs look only for sensors and outputs only for actuators.
- Extended adoption of path function text (default off): for points without path text and whose connected sensor/actuator has no automatic function text, search existing paths for a text, adopting from left or above by point direction.
- Assign identifier during import (AutomationML import only): DTs present in the import file are always imported and overwrite project DTs; devices matched by GUID; empty DT keeps project DT. For new devices without DT: if enabled, a DT is generated from the online-numbering identifier set, prefixed by a question mark (e.g. -?A1 with the IEC identifier set); if disabled, plain numbering with question mark (-?1).
- Interruption macro for rack layout: macro file whose variant E has the interruption graphic and variant F the continuation graphic.
- PLC-specific settings: default scheme for CPUs without scheme; choose from list or open scheme editor.
**Acceptance:** With "treat equally" off, an input whose tracking reaches an actuator does not stop there.

### PLC-026 Re-using unplaced PLC connection points `[core]`
**Shall:** Seized Schematic shall let placed PLC points take over the properties of unplaced points or boxes.
**Details:**
- Single: on the point's properties, the Displayed DT chooser lists unplaced PLC points (next-button picks another).
- Blockwise: select boxes/points (editor or navigators, or pages), devices ribbon PLC group Connection points. Two dialogs open; the selection dialog is in front.
- Note: placed points inside a box receive the DT of the used point; the box DT is unchanged so the point/box link breaks; re-use the box as well to keep it.
- Blockwise dialog: left table "To" lists selected placed boxes/points in graphical order (editor or navigator source irrelevant); multiple placements of one point in different representation types give one row, with "<<...>>" if their addresses differ; duplicates (same DT and designation) in one representation type are listed repeatedly. Right table "From" lists chosen unplaced objects (empty initially). Status column: category and group match (usable); category matches, group differs (warning, may give wrong results); category differs (error, not allowed; no apply while errors remain). Toolbar: arrows move entries in the From table only and only into free positions (unselected occupied positions unchanged); unequal counts are padded with empty rows; Delete clears selected rows without moving; button reopens the selection dialog; selected objects appear in selection order.
- If the schematic and overview functions are both selected, they share the re-used point and stay linked (one common row); selecting only one breaks the relationship. If a point occurs several times in the schematic and once in the overview, only the graphically first schematic point links to the overview one.
- Result: properties of the chosen points are adopted by the placed ones.
- Selection dialog: tree/list of all PLC boxes and points of the project, multi-select, filter (as in the navigator), quick input, configure representation, tree views DT/address/channel/rack.
**Acceptance:** Mapping three unplaced points onto three placed ones with matching categories transfers designations and addresses.

### PLC-027 Using and returning existing PLC addresses `[core]`
**Shall:** Seized Schematic shall let points take free or used addresses from the assignment list and return addresses to it.
**Details:**
- Single use: Address chooser in the point's properties opens a "Select" dialog listing all addresses; filter to one or more CPUs.
- Return (single): allowed only if the address is not set on any other representation of the point. Address is removed and appended as a free entry to the assignment list; automatic function text and symbolic address stay; manual ones are deleted. Afterwards a new address can be chosen or left empty. In global edit mode all representations are returned at once; blanks in addresses are ignored ("E0.0" equals "E 0.0"). Returning only deletes the graphical representation of a function.
- Blockwise: select points; ribbon PLC group Addresses; Select dialog first, then the blockwise dialog with To (placed points and function templates; those given addresses become unplaced functions; rows per representation type merged with "<<...>>" on conflict; duplicates listed) and From (chosen addresses sorted by CPU and connection point designation) tables with arrow/delete/select buttons as in PLC-026.
- Besides the address, symbolic address, function text, data type and signal range are transferred. At supply points address, symbolic address and function text only transfer if those already have values. If supply points and overview placements are also selected, the address is used for all.
- Select dialog: free addresses ordered by CPU, symbolic address, function text; used addresses show DT and plug/designation; filter for CPU; multi-select.
**Acceptance:** Returning an address makes it appear as a free row in the assignment list with its automatic texts.

### PLC-028 Move PLC inputs and outputs `[core]`
**Shall:** Seized Schematic shall move function data between physical connection points of PLC devices.
**Details:**
- Moving assigns function data (symbolic address, function text, etc.) of a configured point to another physical point, within a card or between cards.
- Upper table: available points (functions or free function templates) of selected PLC devices in navigator/template order, read-only; columns include Status (placed / overlays template / free templates left) and full DT. Lower table: function data; read-only; moving rows reassigns data.
- Data can move only to free positions (templates or the end buffer) with matching function definition (a Function definition column is in both tables). Channel moves/exchanges need equal point count, equal function definitions and equal order, and all rows of a channel either functions or templates.
- Context option "Edit channel-oriented" extends selection to the whole channel including supply (requires channel designations); turn it off to move single points yourself.
- Only the sequence in the functions table changes; on OK data is applied to project functions. Placements do not change: a placed function keeps its texts but now corresponds to a different physical point. In overviews PLC addresses stay in place and show the data of the newly assigned points.
**Acceptance:** Moving a channel to free templates of the same layout keeps its symbolic address and changes its physical point.

### PLC-029 Assignment list dialog `[core]`
**Shall:** Seized Schematic shall provide a dialog managing all PLC addresses of a project grouped by CPU.
**Details:**
- Opened from devices ribbon (PLC group, Assignment list). Lists every I/O address with the DT of the card where used, distinguishing unused (free) ones; addresses can be edited independent of cards. Copy and paste to and from spreadsheets works.
- New addresses by inserting an empty row; a new symbolic address additionally needs a data type.
- Filter as in navigators; "Create filter for CPU" from a row builds a filter on indirect configuration project, station ID and CPU.
- Upper area "PLC data from schematic": selectable columns including indirect configuration project/station ID/CPU, PLC address, data type, symbolic address (manual/automatic/determined), symbolic address group, function text (manual/automatic), DT (identifying), connection point designation with plug, direction (input/output/undefined), marked for deletion, name (identifying), pre-planning object, channel designation, slot and rack of the card, automatic plug designation, all connection point designations and descriptions (semicolon separated). Non-editable properties are grayed.
- Lower area "New PLC data / From assignment list": editable address (manual or via reassign), data type (list or free), symbolic address (edits go into the manual symbolic address), symbolic address group (free text, used in AutomationML exchange), function text (edits go into manual text; if the text came from path text or a sensor/actuator, the edit is written back there), marked for deletion (can be cleared). Differences are colored: new values yellow, old gray.
- Context menu: Add row (before selected), Delete row (addresses built into the project cannot be deleted), Address (reassign), Generate with device (create unplaced functions for selected addresses via device selection), Use original value, Keep line breaks in the project (reuse old text with line breaks if it differs only by breaks/blanks, preserving translations), Create filter for CPU.
- Extras: Import assignment list (displayed CPU / new CPU), Export assignment list (entire CPU), Export address space assignment, Settings.
- Only one list per CPU can be imported or exported at a time, so filter to one CPU.
- Sorting by column header: free symbolic addresses always at the very top/bottom according to sort direction; entries always grouped by full CPU name first (add indirect columns to see it); then by selected column.
**Acceptance:** Filtering to one CPU and sorting descending places free symbolic addresses at the bottom.

### PLC-030 Assignment list import and synchronisation `[core]`
**Shall:** Seized Schematic shall import assignment lists into an existing or new CPU, overwriting and adding entries.
**Details:**
- Formats: *.SDF, *.SEQ, *.ASC (OEM 852 character set), *.XLSX; any extension if the structure matches the scheme. Offered file types depend on the CPU's scheme.
- Import is always CPU-related. Existing CPU: synchronisation (overwrite matches, add rest). For a pure import without overwrite, use a new CPU.
- Existing CPU path: filter to one CPU, Extras, Import assignment list, Displayed CPU (also reachable from the file menu import). New CPU path: dialog for configuration project, station ID and CPU (drop-downs with prior values) and scheme (with scheme editor); then the same dialog.
- Dialog fields: scheme (read-only, plus configuration project/station/CPU), file name (with path variable insertion), language (all project translation languages, or "all displayed languages"; the dictionary entries go to the chosen language, a wrong choice mixes languages), reference value (Address: match CPU+address; Symbolic address: match CPU+symbolic address; matches overwritten, others added), "import/synchronize all identifiers" (on: all addresses regardless of identifier, including timers/flags; off: only identifiers in the scheme's Addresses tab), "keep line breaks in the project" (on: unchanged function texts differing only by breaks/blanks are kept with translations; off: overwritten, breaks lost, only the list language imported, translations deleted).
- Only addresses matching the scheme's digital/analog formats are imported; if neither format is set, all are imported.
- Changed fields are shaded yellow in the preview table; added rows are not.
- Synchronising with an external list not created by Seized Schematic: export Seized Schematic list, import the external list, then re-import the Seized Schematic list into the same CPU.
- Unused addresses can be re-used; a manually entered free address that is initially a duplicate is not reused automatically.
**Acceptance:** Import with reference "symbolic address" overwrites the address of an entry having the same symbolic address.

### PLC-031 Assignment list export `[core]`
**Shall:** Seized Schematic shall export the complete assignment list of one CPU.
**Details:**
- CPU-related: all PLC cards with the same CPU name are included, and all I/O points of that CPU are exported regardless of a display filter.
- Scheme is determined from the CPU (or project) and shown read-only with configuration project and station.
- Dialog: language (single or "all displayed languages"), file name (selects/overwrites existing; path variables). Unicode languages (e.g. Chinese, Russian) need the UNICODE character set in the scheme.
- Line breaks in function texts are removed for most formats on export (they have no line break); the import dialog can restore them (PLC-030).
**Acceptance:** Exporting a CPU with a filter set to a different CPU still writes all of the chosen CPU's points.

### PLC-032 Multi-part and multilingual function texts in lists `[ext]`
**Shall:** Seized Schematic shall export and import multi-part (multi-row) and multi-language function texts in assignment lists.
**Details:**
- Multi-part: a function text split by line breaks maps to several list fields (e.g. a five-part text of one legacy controller). The row format repeats the "Function text" element once per part. Fewer parts than fields: remaining fields empty (variable length) or space-padded (fixed). More parts than fields: surplus parts are merged in the last field with breaks turned into spaces. A part too long for its field is split on export and the remainder moves to the next field (adds a line break on import). On import parts are joined with line breaks.
- Multi-language: row format needs one function text element per exported language; languages are exported in the order of the displayed languages in translation settings; the number of selected displayed languages must equal the number of elements. No language code is written, so languages and order must match between export and import. Empty translations are replaced by the source text on export. Use the same scheme for export and import.
- Both combined: exported row-wise, each part in language order; elements = parts x languages (5 parts x 3 languages = 15). Example behavior: a part missing in a language leaves an empty column; extra parts are merged with spaces in the last column of that language.
**Acceptance:** Exporting a 3-part text in 3 languages yields 9 function-text columns in part-major, language-minor order.

### PLC-033 Address space assignment export `[ext]`
**Shall:** Seized Schematic shall export which card occupies which byte of a CPU's address space.
**Details:**
- Only cards with start address and data length are included. Language-independent.
- Line structure: byte number, DT of input card, DT of output card (a card with both repeats its DT in both columns). Lines repeat for each occupied byte; unoccupied bytes have empty DTs; output ends at the last occupied byte.
- Dialog: scheme (read-only, plus configuration project/station), file name; CSV or TXT; path variables.
**Acceptance:** A 2-byte input card at start 4 produces lines for bytes 4 and 5 naming it.

### PLC-034 Edit rack dialog `[core]`
**Shall:** Seized Schematic shall allow ordering and numbering the cards of a rack.
**Details:**
- Opened from the PLC navigator for a rack in the rack-oriented view. Cards are sorted by Position (slot/module).
- Columns: row number, Position (editable), DT (identifying), PLC type designation, PLC card name (editable). Arrow buttons reorder.
- Context action "Number Position": renumbers selected cards or the whole rack by start value and increment.
**Acceptance:** Reordering cards then numbering with start 1 increment 1 updates positions to 1, 2, 3.

### PLC-035 Properties tab: PLC box `[core]`
**Shall:** Seized Schematic shall provide a PLC box tab in the function properties dialog.
**Details:**
- Edits the card at the main function; global mode edits all representations at once.
- Fields: Displayed DT (auto-suggested if automatic numbering; chooser), Full DT (opens structure identifier dialog), Technical characteristics, Function text (+ automatic: manual else path text, line breaks stripped on pages; + common: function's automatic text else that of the main function), Engraving text, Mounting site (describing) (history drop-downs), Main function (turned off automatically if the DT already has a main function or when placing an already placed main function; synchronised with the same flag on the symbol/function tab), Object description (e.g. node type number), CPU: Name (read-only display of CPU name [1..128] semicolon separated without gaps), Start address of PLC card (start of address range and of addressing; also configuration value for readdressing; for mixed cards it is the input start), PLC device: Data length inputs / outputs.
- Examples: with an input card starting at 4 in the Siemens style, first address I4.0; output start 8 in Mitsubishi style gives Y8 (identifier depends on scheme).
- Start address 2 of PLC card gives outputs of mixed cards their own range; only evaluated when "Separate address range for inputs and outputs" is off in the scheme. If it is filled, both start addresses are exported even without points in that range.
- For one legacy exchange format, "Address range" and "Address range 2" give the occupied size (bits or bytes depending on card), used like the start addresses.
**Acceptance:** Start address 4 on an input card makes automatic addressing begin at I4.0.

### PLC-036 Properties tab: PLC structure data `[core]`
**Shall:** Seized Schematic shall provide a PLC structure data tab for cards.
**Details:**
- Fields: Configuration project and Station ID (history drop-downs; station ID groups components, usually by enclosure/location), Rack ID (rack or head station designation; non-negative integers for AutomationML as in PLC-003), PLC card is placed on rack ID (if the card is itself a rack, Rack must also be filled), Position (slot/module) (cards sorted by it).
- Flags: CPU (box represents a CPU), PLC-specific settings (scheme; editable only when CPU is checked; "From settings" = project scheme), CPU: Name [1..128] (a CPU has exactly one name, so further names are grayed when CPU is checked; non-CPU cards list the CPUs that process their signals, needed for full export; complete name required; unique project-wide; no dots in components), Bus coupler/head station (head station = rack with this flag or CPU flag; Rack must be filled), Power supply, Bus distribution device, PLC card is placed on head station (directly placed or integrated; unchecked for adjoined cards), Manage bus ports at the superior device (see PLC-050).
**Acceptance:** A card on a head station with the flag set and slot 2 is listed second in the rack view.

### PLC-037 Properties tab: PLC connection point `[core]`
**Shall:** Seized Schematic shall provide a PLC connection point tab.
**Details:**
- Global editing mode edits all representations and shows additional box, structure data and parts tabs of the main function.
- Fields: Displayed DT, Full DT, Connection point designation (also designations of functions that adopt this DT; multiple separated by paragraph marks; editing rules: change an individual one at its position, overwriting with a single value sets the first only, deleting all clears all; a read-only "all designations" property shows all of the current function's), Connection point description, Plug designation (adopted from left/above; automatic value property; suppress-search flag; plug not an object; missing leading "-" still appears in cable DT as "-"), Function text (+ automatic: manual else path text else connected sensor/actuator's automatic text per path-text reporting rules; + common), Address (manual or automatic; unique within CPU; Return button as in PLC-027), Symbolic address (+ automatic + determined; IEC 61131-3 forbids blanks, tabs, line breaks, with a check available), Channel designation (unique within a card; suppress-search flag; supply points rarely need it and their extra data fields are neither evaluated nor filled), Function definition (selection dialog; groups: power supply by potential type, I/O analog/digital, card power supply by potential type, variable connection point count; example: relay output with two points, first DO, second PLC supply of undefined potential).
- Properties: Data type (list depends on PLC type; changing project PLC type leaves existing values), indirect configuration project/station ID/CPU.
- In global mode edits of plug designation, function text, symbolic address, channel designation are written back to the representation where they were originally entered.
**Acceptance:** Entering X1 as plug designation yields "-A1-X1:1" style targets in reports.

### PLC-038 Properties tab: Bus port `[core]`
**Shall:** Seized Schematic shall provide a bus port tab.
**Details:**
- Fields: Displayed DT, Full DT, Physical network: Name (all ports physically connected form it; unique in configuration project; one bus system per physical network), Physical network: Bus ID/item number (number, IP address, or alphanumeric by bus system; second bus ID for dual ASI devices), Plug designation (as in PLC-037, with automatic and suppress flags; with bus interface name forms identification; leading "-" behavior for cable DT), Function text (as PLC-037), Bus system (list such as PROFIBUS, Ethernet, ASI; info area shows applicable traits: port-specific interconnection, physical network, logical network export), Bus interface: Name (groups general bus ports of Ethernet-family systems into a logical unit; with plug designation identifies ports).
- Properties: Configuration project at box and port (empty = taken from the box; automatic variant shows effective value), Bus interface main bus port (marks the port that represents the interface and holds exchange data such as bus ID and master system ID; exactly one general bus port per interface), Ignore missing bus ID, Logical network name (all ports communicating inside a physical network; unique within it; for IO systems name of the IO controller, all boxes with same logical name form an IO system; analog: PROFIBUS DP master system / master / slave), Logical network: bus port is master (must mark the master within an IO or DP master system).
- Bus-system specifics: EtherCAT does not use the bus ID (suppress the missing-ID check with "ignore missing bus ID"); port order is derived from connections, so connections and port-specific interconnection export must be configured. Local-bus extension, DRIVE-CLiQ, IO-Link, PortToPort, ET connection form no network: only port-to-port connections are exported, interface name must be identical on all ports of one device (may be empty), no bus address needed. "Other bus systems": user-given name stored and written to the AutomationML file; set from file on import if the system is unknown.
**Acceptance:** Two ports of one logical network, one marked master, export as an IO system with that controller.

### PLC-039 PLC configuration data exchange: scope and device identification `[core]`
**Shall:** Seized Schematic shall exchange PLC configuration data through a neutral file written by one program and read by another.
**Details:**
- Views differ: Seized Schematic holds electrotechnical hardware (including supply points) while PLC tools hold a logical view (and extra data such as router information). Data unknown to the importing program is supplemented on import. Ethernet-family systems are treated equivalently. Bus-capable devices are exchanged too. A configuration project is required.
- Exchanged: hardware data (rack structure with part information), symbol table (symbolic to hardware address), network structures (logical view always replaced; exact cabling depends on bus system and format). Passive bus elements and some bus systems may not be fully covered.
- Device identification: either PLC type designation (often the catalogue order number; case and blanks significant; with an Object description to separate parts sharing a type designation in some formats) or a device description file (e.g. GSD) name given without path plus object description or (AutomationML) index in file. A card has exactly one identification; combining several parts via several designations/files/indexes is unsupported. File name field may hold other device IDs using a prefix and colon (e.g. "CSP+:AJ65VBTCE2-8T" is exported unchanged and must be in parts data); no prefix or prefix "GSD:" means description file (exported with index if present). If a file name is set, type designation is not exported (AML: file name only exported if there is no type designation).
- Recommendations: start with single-line rack layout using single-line boxes as main functions (copying copies parts; I/O points etc. can be dragged from the navigator); connect single-line bus ports by auto-connect; place I/O points with sensors/actuators on multi-line pages, bit-wise (macro per channel), one point with sensor/actuator and main circuit per page, reusing macros; check assignment in the navigator or overview.
- Device sets (bundles) are unsupported by some tools; they must be split into individually identified devices.
**Acceptance:** A card with both description file and type designation exports only the file identification.

### PLC-040 Preparing and validating an export `[core]`
**Shall:** Seized Schematic shall check the preconditions for exporting hardware, network and I/O data and provide checks for them.
**Details:**
- Hardware: configuration project at all related boxes (optional at bus ports); type designation or description file at main-function boxes; for CPU boxes the CPU flag and name; configure all I/O and bus ports of a device even if unconnected; points of categories power supply, card power supply, general and two-point are not exchanged.
- Network: bus ports drawn single-line (AML also multi-line) and connected; port fields from physical network name to bus system (and master flag) filled; for Ethernet-family the interface name and plug filled.
- A logical network is a subset of a physical network, so its ports share one physical network; clean-up has an option to copy the physical network name from the master to the slaves in the logical network. All ports of a physical network must be shown and interconnected; checks verify equal names and connectivity.
- I/O: the CPU exists in the configuration project (unique name); the point has a symbolic address unique in the CPU; the data type is set (project correction can fill empty data types from identifiers without overwriting existing values).
- Racks: Rack filled; modules have rack ID and position; rack/head station leave position empty.
- Tools: table editing with predefined schemes; PLC/bus message class of check runs (predefined schemes for selected manufacturers); a check for conflicting bus data across representation types; project compression can drop bus data from non-single-line ports.
**Acceptance:** Running the PLC checks on a point without symbolic address reports it before export.

### PLC-041 Export PLC data dialog `[core]`
**Shall:** Seized Schematic shall export the PLC data of a configuration project to a file for an external configuration program.
**Details:**
- Output is XML. Data of all valid boxes and points of the selected configuration project is exported; cards are included if the box or one of their bus ports carries that configuration project. Several placements of one function are combined; for boxes only main-function data is exported. Free function templates and assignment-list I/O entries are not exported.
- Fields: Configuration projects (drop-down), Language (single-language data; AutomationML exports all languages with this one as the main language), PLC configuration program (manufacturer/tool combinations), Format of export file (formats of that tool), File name/path (path variables; for the Siemens STEP 7 5.6 classic tool a directory is given and one file per station is written, named with the station ID, with overwrite prompt), Options button (active only for AutomationML formats; see PLC-046).
**Acceptance:** Exporting for the STEP 7 5.6 entry with two stations writes two files named by station ID.

### PLC-042 Import of configuration files: part and designation assignment `[core]`
**Shall:** Seized Schematic shall import configuration files and assign parts, connection point designations and properties.
**Details:**
- Import file contains rack structure and, if present, network structure; the format is auto-detected for common tools and mapped by format. Item data (e.g. unused I/O) is completed from the parts database; after import project parts are synchronised with the database (missing ones inserted).
- Part allocation: a suitable part is entered at created main functions; if none, a plain PLC box is created and a message is output. Match on type designation, or description file name if given. With a description file: AutomationML compares index in file, other formats compare object description. With a type designation: object description is also compared; the first part with matching object description wins; none matches means no part; empty type designation matches parts with empty designation by object description alone. One format assigns part variants via the Version property. The standard exchange format also exports/imports the parts list; several parts at one main function are reassigned. For Ethernet-family, bus port count disambiguates variants. Wildcards "*" and "?" in import type designations are supported (first matching part is taken; a module-specific check lists such functions). AutomationML also accepts type designations differing only in blank count if no exact match exists.
- Connection point designations: when the file has none (address-identified), points get "?1" to "?n" per card; if the type designation matches a part, designations from function templates are assigned to signal points (digital/analog I/O) in the templates' order (so templates must be sorted by channel); supply points are not assigned; unassigned points keep the question mark for manual work.
- Property merge across representation types: for Symbolic address (and likewise Plug designation, Channel designation): if the manual value is set in all representation types it is overwritten; if the manual is empty everywhere or the automatic one is empty everywhere, or the automatic value differs per type, every type gets the imported value in the manual field; if automatic values are equal across types, each type holding a value gets the imported one. For Function text: if manual and automatic are the same, overwrite; if automatic is empty, set manual; if manual is empty and automatic filled, overwrite the path function text.
**Acceptance:** Importing a file without designations on a card without a matching part yields points ?1..?n.

### PLC-043 Import PLC data dialog `[core]`
**Shall:** Seized Schematic shall provide an import dialog for configuration files.
**Details:**
- Opened from file import, project data, PLC. Reads configuration files or any XML file from an external tool or an earlier export.
- Fields: Format of import file (auto-preset from the chosen file; older formats may not exchange error-free; AutomationML always imported regardless of the file's version — unsupported newer content may be skipped), File name (path variables; only types matching the format), Language (single-language, except AutomationML where all languages are imported and this chooses the target of the main language), Synchronize functions (compare DTs and type designations, overwrite data of existing functions, create missing as unplaced; also copies PLC data between projects; Ethernet-family compatibility applies, e.g. Ethernet points take Profinet data), Regenerate all functions (create unplaced functions for everything, for building a new project), Start "Generate PLC schematic" (opens the generation dialog after import to place devices). For AutomationML the two options are unavailable since matching is by GUID.
- Options (AutomationML only): "Check parts before import" - verify parts exist by type designation or description file + index (and for subdevices additionally by position and subdevice identification); missing parts are listed once each in a table, copyable to a spreadsheet, to be added to the parts database before re-importing.
**Acceptance:** With part check on, a file referencing an unknown order number lists it once without importing.

### PLC-044 AutomationML (application recommendation for project configuration) exchange rules `[ext]`
**Shall:** Seized Schematic shall exchange PLC data in the manufacturer-neutral XML-based AutomationML format following the "AR APC" recommendation.
**Details:**
- Each object has a GUID (xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx, hex digits); assigned automatically on export if missing and normally not edited; export therefore requires an editable project. Connection points get GUIDs and are exported as external interfaces.
- Accessory parts (parts at positions 2 to 50 of a main function) can be exported with GUIDs (e.g. for a manufacturer selection tool); they need a PLC type designation; the GUID is deleted with the accessory part, kept when the part is changed or reordered, and stored in a property. Project compression can remove unused GUIDs (option in compression settings).
- Every device with at least one bus port is exported (device boxes, motors, ...).
- For Ethernet-family systems, port-specific interconnection may be exported; can be disabled for flexible cabling.
- Module names within a rack must be unique: the PLC card name is exported; if empty, the object description plus consecutive suffix (_1, _2) is used; if absent, a unique name is generated and stored in the PLC card name property.
- Function texts of points and boxes are exchanged in all languages (selected language is the value, others additional attributes).
- Multifunction points exported as normal I/O and reconverted on import if the part has the multifunction template.
- On import empty/missing DTs never overwrite filled ones; devices and points in the project but absent from the file are flagged "Marked for deletion" (including points whose file symbolic address is empty while the project has an automatic one; the existing symbolic address remains); a check lists them.
- Free symbolic addresses are exported/imported and usable from the assignment list.
- Format versions: 1.1 adds longer DTs, improved free symbolic addresses, card-to-CPU assignment, "PortToPort" system, correct port-specific interconnection for DRIVE-CLiQ/PortToPort/ET connection, rack-to-rack connections, safety addresses on bus systems, manufacturer name (from part reference data). 1.2 adds drives and drive components (option "Export drives") and device-specific configuration values (template identifiers or user part reference properties). 1.3 adds symbolic addresses in UDTs. 1.4 adds pluggable bus ports managed at the superior device.
**Acceptance:** Exporting twice keeps the same GUIDs; deleting an accessory part and re-adding creates a new GUID.

### PLC-045 Bus-system property matrix `[ext]`
**Shall:** Seized Schematic shall know which bus-port properties are mandatory or optional per bus system for AutomationML exchange.
**Details:**
- Columns by system group: Ethernet-family; PROFIBUS DP; ASI; DRIVE-CLiQ / IO-Link / PortToPort / ET connection / Local-bus extension; all other.
- Bus system: required for all groups. Plug designation and Bus interface name: required for Ethernet-family only. Main bus port: optional for Ethernet-family. Physical network name and bus ID: optional for Ethernet-family, PROFIBUS DP, ASI and "all other"; second bus ID: optional for ASI dual devices only. Subnet mask: optional for Ethernet-family. Logical network name and master flag: optional for Ethernet-family and PROFIBUS DP. Ignore missing bus ID: optional for the port-to-port group. Configuration project: optional everywhere, needed only when it differs from the box.
- Missing optional fields still import but require rework in the target tool.
**Acceptance:** An Ethernet port without bus interface name fails the export precondition check.

### PLC-046 AutomationML export options dialog `[ext]`
**Shall:** Seized Schematic shall provide an options dialog controlling the detail of AutomationML exports.
**Details:**
- Export port-specific interconnection (relevant to Ethernet-family, DRIVE-CLiQ, IO-Link, PortToPort, ET connection, Local-bus extension): on = full detail of which port connects to which; off = only which boxes are connected, and rack-to-extension-rack connections are not exported.
- Export accessories: on outputs parts at positions 2 to 50 (need type designation); off ignores them.
- Export device-specific configuration values: available from version 1.1; ignored if off or disabled.
- Export drives: available from version 1.2; ignored if off or disabled.
**Acceptance:** Selecting format 1.1 enables the configuration values option but not the drives option.

### PLC-047 Device-specific configuration values `[ext]`
**Shall:** Seized Schematic shall exchange per-device parameters (e.g. pressure-switch levels, safe start state) via templates or user-defined part reference properties.
**Details:**
- Available from AutomationML 1.2; also carries properties not natively present.
- Template route: the device template identifier (main function; also preassignable at the part, PLC data node) references a template in the external tool; only the reference is exchanged. A station template identifier (set on each CPU or head station box of the station) names a station-specific template.
- Property route: user-defined part reference properties created in parts management with category "PLC data", assignment "Part" and "also validate for part references" on; stored in the parts database and assignable to a part or part group; transferred to the device on selection; editable at the part tab of the device.
- Needed when working without a template, adding values beyond the template, or overriding template values.
- Export requires the "export device-specific configuration values" option; values are written under their identifying name with the first prefix removed; on import the first matching user-defined property of the imported part is assigned.
**Acceptance:** A part with two user properties yields two configuration value entries named without the first prefix.

### PLC-048 Pluggable bus ports at the superior device `[ext]`
**Shall:** Seized Schematic shall manage bus ports of plugged-in devices at their superior device (AutomationML 1.4).
**Details:**
- Example: a router with pluggable bus adapters. The superior device is the PLC box with Rack set; each plugged-in device has "PLC card is placed on rack ID" equal to the superior rack and "Manage bus ports at the superior device" enabled.
- Setup: create the devices (navigator and/or placed), set the superior's Rack, then for each plugged device set the rack reference and the flag.
**Acceptance:** Plugged-in adapter ports appear under the superior device in the export.

### PLC-049 Device-specific part/exchange data of drives and status `[later]`
**Shall:** Seized Schematic shall allow drive components to be included in AutomationML exports when enabled.
**Details:**
- Covered by PLC-004 and PLC-046; this item only records that drive export is optional and format-version gated, and that drive device types come from part reference data.
**Acceptance:** With export drives off no drive entries appear in the file.

### PLC-050 PLC schematic generation: overview and principle `[core]`
**Shall:** Seized Schematic shall generate schematic pages automatically from unplaced PLC functions using macros.
**Details:**
- Capabilities: pages of several representation types; automatic (from part) or manual macro assignment; value sets for macro variables or manual values; wiring macros for connection points; use of configurations from external tools followed by generation; regeneration for subsequently added objects (new pages for new objects, a page range, or the whole schematic); creating unplaced functions from imported assignment-list addresses through device selection and placing them; save/import/export of the dialog configuration to resume later; deleting and replacing automatically placed functions; global-mode device properties editing.
- Views generated: single-line, multi-line, I/O overview (macro variant A, representation "overview"), rack layout overview (macro variant E, representation "overview"). Page names derive from a start page but can be edited.
- Generation uses macros plus unplaced functions (or functions unplaced in the affected representation). Macro assignment: main part macro file (first non-accessory part) is entered into the dialog automatically for PLC boxes, or chosen via file selector or drag and drop.
- Status per row: green (all needed representation types present and matching), yellow (data missing, e.g. a representation), red (macro missing or mismatching, e.g. too few connection points); a "show messages" action gives details. With remaining warnings/errors the macros are still placed but only the DT is applied to the boxes and points.
- Wiring macros: assigned by the user to unplaced points (can cover several points, e.g. a whole channel). For already placed points with an existing wiring macro box, an automatic search along the point direction looks for a macro handle exactly on the point or on the next grid point; if found, the macro name is entered in the table (done whenever a device is added to the table).
- Automatic page assignment: choosing representation types enables/grays the page columns; only cells with macros are active; error status adapts (e.g. multi-line only means a missing variant A for overview is no error). Existing page names are shown. Calculation and generation covers the devices selected in the tree, enabling placing parts into specific identifier structures; only functions unplaced in the affected representations or auto-placed previously are considered.
- Order of generation: single-line, multi-line, I/O overviews, rack overviews.
**Acceptance:** Selecting two unplaced cards with valid macros and "multi-line" generates multi-line pages in one run.

### PLC-051 Macro requirements for schematic generation `[core]`
**Shall:** Seized Schematic shall define how macros must be built to be used for PLC schematic generation.
**Details:**
- Macro file column assignment; all variants appear in the preview, only used ones when page cells are selected.
- Multi-line macro variant: PLC box plus all PLC points of the channels but no I/O wiring. Single-line variant: the box and signal points only. The first single-line/multi-line variants in the file must be window macros of the card points; further variants may exist for other uses (e.g. single bit).
- Placement: for each device macro variants are inserted as page macros in turn until none with unplaced connection points remains; unused points in the macro get the card's DT. A macro should fill a page (e.g. 8 channels per page, defined when creating the macro).
- Page transition: several macros of one device each get a new page; macros of different devices share a page while space allows (two small cards on one page; a card split over two macros uses two pages). Macros follow one another box to box, direction by plot-frame reporting direction (vertical: left to right; horizontal: top to bottom). Page data including page type comes from each first window macro.
- Wiring macros: separate files, with multi-line and single-line wiring in variant A. Assign only the point where it is to be placed (extra assigned points cause multiple placement). The macro handle is inserted at the next grid point in the point direction; plot-frame logic does not apply; macro handle and point direction must match (handle above for a downward point). Association is via connection point and plug designation. Unassignable macros yield a system message and are skipped.
- I/O overview macro: variant A of the macro file; always present per card.
- Rack overview macro: variant E, representing the rack or a rack module; output in rack-oriented navigator order. The rack macro goes first at its original position, then cards left to right; macros fill the page for the rack until full, then continue on a new page; one page set per rack; macros of a rack share pages. Racks are output fully or not at all: if a card of the rack in the project is missing from the dialog, a message is shown, the rack is omitted and the rest generated. Adding such cards later means regenerating everything or first generating other views then the rack overview as a block.
- Interruption: with an interruption macro (variants E interruption and F continuation) a full page ends with the interruption graphic and the next starts with the continuation at its original position; page data of continuation pages come from the rack's first page; empty variant F places the next card at its original position.
- Variables: placeholder objects with variables create one column per variable name in the dialog (identical names share a column); the context menu sorts columns alphanumerically (removing unused ones) and opens value-set selection to fill all variables at once; values can be typed.
**Acceptance:** A rack of five cards whose macros overflow one page produces an interruption graphic at the page end and a continuation on the next page.

### PLC-052 Behavior when placing PLC macros `[core]`
**Shall:** Seized Schematic shall match macro functions to PLC functions and number additional functions as specified.
**Details:**
- Matching: for points, function category and connection point designation must match; a designation with a leading question mark requires matching channel and never overwrites a designation without question mark; for boxes, function definitions must match.
- Surplus or non-PLC functions in macros (e.g. wiring macros) take data from the macro or from the value sets of placeholder variables; variables are not meant to feed PLC functions, which get their values on use.
- Additional functions: DTs follow placeholder or macro definitions. A DT with a question mark (e.g. "?K1" or macro "-?K1") is renumbered on insertion; identical identifier+number with question mark share the new name. If the placeholder holds only a question mark, it is prefixed to the macro DT identifier and equal ones share names.
- Main functions: a non-main PLC box in the macro with no placed box yet stays auxiliary and becomes an additional function copying the unplaced main function's data. A main-function box with no placed main yet is placed as main with the existing data. A main-function box where a placed main exists becomes an auxiliary function copying data.
**Acceptance:** Two macro placements of the same card yield exactly one main function.

### PLC-053 Generating PLC schematics: procedure `[core]`
**Shall:** Seized Schematic shall provide a command that generates pages step by step with user-controlled options.
**Details:**
- Preconditions: unplaced functions exist (from navigator, configuration import, or assignment-list addresses turned into functions through "Generate with device"), or previously generated functions exist for regeneration; a project, pages or functions/components selected. The command must be added by the user to the ribbon.
- Steps: devices touched by the selection are listed; page columns show existing pages; assign/adjust macros (via selection dialog) for boxes and wiring macros for points; adjust variable values; tick Generate single-line / multi-line / overviews / rack overviews; select rows; Calculate pages; enter start page names; confirm. Pages are generated, macros placed at original positions, side by side or below depending on plot frame.
- Generated pages receive an "Automatically generated" property with value showing the representation type. Manual edits are lost on regeneration unless this property is set to "No".
- New button adds devices, e.g. to generate multi-line first and overviews later; Export/Import saves and reloads dialog configuration.
**Acceptance:** Regeneration overwrites an edited generated page unless its automatic flag is "No".

### PLC-054 Generate PLC schematic dialog `[core]`
**Shall:** Seized Schematic shall provide the generation dialog with table, toolbar and options.
**Details:**
- Locks the whole project while open. Table lists PLC devices in the selection; a device is always shown completely even if only part is selected; each function once even if placed on several pages; unplaced functions and templates shown.
- Columns: Objects (tree: DT, box, points), Macro file (from part; selection dialog; variable columns appear), Status (traffic light), Function text, Page single-line, Page multi-line, Page overview (variant A), Page rack layout (variant E; auto-generated pages only), one column per variable.
- Toolbar: New (select further devices, all placed and unplaced), Delete (removes the whole device from the list even if a single point is selected), Export, Import (configuration).
- Context menu: Calculate pages, Assign value set (for variables of additional macro functions), Clean up variables, Show messages, Properties (global).
- Check boxes: Generate single-line, multi-line, overviews, rack overviews (each places macros of the matching representation and variant, starting with variant A except the rack overview which uses variant E).
- The generated page type derives from the macro's page type (stored with the macro); an overview macro can land on a multi-line page if the first placed window macro has that page type.
**Acceptance:** Selecting one point lists its whole card in the table.

### PLC-055 Start pages and messages dialogs `[core]`
**Shall:** Seized Schematic shall provide a start page dialog and a macro assignment messages dialog.
**Details:**
- Start pages: one first-page name per active representation type; a button opens the full page name dialog to edit structure identifiers (choose from existing or create new) and name; page names for other devices are computed from these and written into the table.
- Messages: table of Object (DT of the failing function), Representation type, Message text; example: missing multi-line variant gives text that the representation type does not exist in the macro. Reached from status column via "Show messages" for selected rows.
**Acceptance:** A card lacking a multi-line variant lists one message naming the card and "multi-line".

### PLC-056 PLC address formats: concept and counters `[core]`
**Shall:** Seized Schematic shall let users define PLC address formats from counters and separators.
**Details:**
- Digital addresses usually: identifier letter, byte address, bit address (plus word/double-word levels for cards/modules). Analog: byte and higher-order element, no bit; byte/word/double-word addressing with increments 1, 2 or 4, possibly mixed in a PLC; the data type fixes the range and is honored during addressing.
- Each address element is a Counter format element; separators between counters mark element borders; fixed-width elements may be adjacent without separator.
- Counter notation: `[C<number system, start, end, digits, configuration value>]`. Number system: d decimal, o octal, h hexadecimal. Configuration value letter: O none, N PLC station ID, R rack ID, M position (slot/module), G start address of PLC card, C CPU name. Example `[C<d,1,127,0,G>].[C<o,0,7,0,O>]`.
- Incrementing: the last (rear) counter starts at start value and increments to end value, then carries into the previous counter and restarts; the end value of the first (leftmost) counter is ignored since there is no carry target (it keeps counting). Example `[C<d,0,100,0,O>]//[C<h,1,f,3,O>].[C<d,1,8,2,O>]` with identifier E yields E0//001.01 .. E0//001.08, E0//002.01 .., E100//00f.08, E101//001.01.
- Formats may embed box configuration data and the channel designation; with several cards the value comes from each card's data; with a single card counting continues from the start address.
- More than one element means card-oriented addressing (each box restarts at the first level start); a single element means plain sequential addressing.
- Configuration value consolidation: if every card has a valid numeric configuration value the counter continues across cards sequentially from that value (25.0 .. 25.7, then 26.0 ..). Example: three cards all with start 25 and four points each give 25.0-25.3, 25.4-25.7, 26.0-26.3. Without configuration value in the format the dialog's start address is used and the counter restarts per card (25.0, 25.1, 26.0, 26.1 ...). With blank, invalid or non-standard configuration values no consolidation occurs and the dialog start address or last used address is used.
**Acceptance:** The decimal/hex/decimal example format produces the sequence listed.

### PLC-057 Defining address formats, counter and separator dialogs `[core]`
**Shall:** Seized Schematic shall provide a guided editor for address formats.
**Details:**
- Path: project settings, devices, PLC, scheme editor, Address formats tab; each of the four formats (digital input/output, analog input/output) has an edit button.
- Format of PLC address dialog: list of available elements (Counter, Separator) moved into the list of selected elements; maximum one selection at a time; toolbar for editing, deleting and reordering selected elements; read-only preview using identifiers for elements.
- Counter dialog: Number system (octal/decimal/hexadecimal); Start value (positive, valid in the system); End value (greater than start, valid in the system; on reaching it the carry goes left and the counter restarts; the leftmost counter is not bounded); Number of digits (optional, positive, display only, zero-padded); Configuration value from property (list: none; PLC station ID; PLC card is placed on rack ID; Position (slot/module); Start address of PLC card; Channel designation (automatic); CPU name). The configuration value is the start of the counter for the first point, counting continues; if the value changes at a later point, the counter adopts it; after the end value counting restarts from the start value. Only numeric configuration values are used; alphabetic ones raise a message. "None" means the dialog start address is used.
- Separator dialog: character(s) shown as separator.
**Acceptance:** A counter with end value less than start value is rejected.

### PLC-058 Scheme (PLC-specific settings) editor `[core]`
**Shall:** Seized Schematic shall store PLC-specific settings as per-project schemes.
**Details:**
- Freely configurable processors: users may create their own scheme for any assignment-list format.
- Dialog: Scheme selector with toolbar (new, save, copy, delete, import, export), Description (entered at creation), tabs Addresses, Address formats, Format of assignment list, Format of symbolic address. Default scheme shown follows the chosen entry in the project PLC settings.
**Acceptance:** A copied scheme can be edited without altering the original.

### PLC-059 Scheme tab: Addresses `[core]`
**Shall:** Seized Schematic shall define identifiers, data types and increments per addressing type.
**Details:**
- Addressing types: bit, byte (8 bit), word (16), double word (32), long word (64); separate settings per type.
- Code: one or more letters/digits identifying the input/output in the schematic and filtering during list import (e.g. E 3.1 and A 4.5 by letters; or 1 and 2 by numbers).
- Data type: manual or list - BOOL, BYTE, WORD, DWORD, LWORD, REAL; INT, DINT, LINT also accepted (equivalent to WORD, DWORD, LWORD). All data types are handled in the AutomationML exchange.
- Type of signal: digital/analog, input/output.
- Increment: step per address; for multi-part formats one increment per part separated by the format's separators; must not exceed the corresponding counter end value.
**Acceptance:** A scheme with code "E" bit input gives "E" addresses and is used to filter imports.

### PLC-060 Scheme tab: Address formats `[core]`
**Shall:** Seized Schematic shall hold the address format for each of digital/analog inputs/outputs plus the range mode.
**Details:**
- Four format fields each opening the address format editor.
- "Separate address range for inputs and outputs": selectable only if input and output formats are equal (digital and analog may differ). On: addresses are unique regardless of prefix (if A001.0 exists, E001.0 is not assignable). Off: one range shared, differentiated by prefix (A001.0 and E001.0 may coexist). When off, mixed cards can use Address range 2 / Start address 2 to give outputs their own range.
**Acceptance:** With the option on, assigning E001.0 when A001.0 exists is refused.

### PLC-061 Scheme tab: Format of assignment list `[core]`
**Shall:** Seized Schematic shall define file format settings for assignment lists.
**Details:**
- Character set: ANSI, ASCII (OEM 852) or UNICODE. Allow umlauts (otherwise replaced on save). Output format elements as data header area (Excel only): names of elements in the first row; Excel exports have no header/footer text.
- File name (path and name; path variables), Header and Footer texts.
- Edit buttons for Format of assignment list row and Format of assignment list address.
**Acceptance:** With header option on, an XLSX export has a first row of element names.

### PLC-062 Scheme tab: Format of symbolic address `[core]`
**Shall:** Seized Schematic shall let users control how symbolic addresses are generated from identifier blocks.
**Details:**
- Check box "Generate symbolic addresses automatically using"; when off the table is inactive.
- Table of identifier blocks: Active (part of the symbolic address), Structure, Preceding sign (default from project structure; may be overwritten, even all with the same character, since it is not identifying in the list), Substructure (include sub-identifiers), Separator (default from project structure; overwritable). Arrow buttons reorder blocks; rows Device tag, Plug designation, Connection point designation stay fixed at the end.
- Device tag and its subcounter are always included (cannot be deactivated); their preceding sign and separator may be replaced for the list. Plug designation is optional (preceding sign replaceable). Connection point designations are optional; the preceding sign also applies before the terminal designation, which is always included when the point is connected to a terminal.
**Acceptance:** Replacing the DT prefix "-" with "_" produces symbolic addresses without "-".

### PLC-063 Format elements for assignment list rows and addresses `[core]`
**Shall:** Seized Schematic shall let users compose assignment list rows and addresses from typed format elements.
**Details:**
- Digital/analog address formats: Counter, Separator. Assignment list row: Address, Function text (repeatable for multi-part/multi-language), Symbolic address (manual else determined), Symbolic address (determined) (exportable together with the manual one but not re-importable), Symbolic address group, Data type, Separator, Ignored text (skips source columns that have no equivalent; ignored on import; empty on export; always infinitely variable length). Assignment list address: Identifier, Byte address, Bit address, Separator.
- Moving an element to the selected list opens its formatting dialog; multiple selection impossible; selected list shows designation, symbolic representation and value; toolbar edits/deletes/reorders; read-only preview in the order of elements.
- A separator must follow any variable-length element so the next one is recognizable; fixed-length elements need none.
- Address/text element dialog: Length mode - infinitely variable, limited variable (maximum number of characters), fixed (exact count, padded with spaces) - and "output right-aligned" (for fixed length).
**Acceptance:** A row with fixed 8-char address, separator, variable function text exports aligned columns and re-imports.
