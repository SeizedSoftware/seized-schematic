# Cables, Topology Routing Paths and Wire Harnesses

## Overview
This area covers three related ways of describing physical cabling. Cables group individual connections of a schematic into multi-core cable objects (with shields, parts, lengths, sources/targets and automatic numbering/selection). Topology (routing path networks) is a two-dimensional planning layer in which tracks, routing points and topology functions describe where connections and cables physically run, so that route and length of every connection can be computed. Wire harnesses and cable units are managed groupings of functions, connections and parts that are exchanged with an external harness design tool. All three build on the connection, device tag, part and report concepts of other areas of Seized Schematic (connections, device tags and structure identifiers, parts management, reports and forms, navigators).

## Concepts and data model

### Cable-related entities
| Entity | Description |
|---|---|
| Cable definition | The function that represents a cable. Identified by the device tag (DT). May be drawn as a cable definition line, as a shield, or exist unplaced (navigator only). One cable DT may have several graphical representations (distributed display); exactly one is the main function (carries part, type, number of connections, etc.), the others are auxiliary functions that only carry the DT. |
| Cable definition line | Graphical object (orthogonal or diagonal line) that defines a cable; insertion point at its left end. Lives on its own layer. |
| Shield | Graphical object (horizontal/vertical rectangle-like symbol with one connection point). The connection point designation is the shield name. Four internal symbol variants chosen by drawing direction; insertion point at the end that has the connection point. |
| Connection definition point | Invisible-by-default marker placed on a connection; carries connection-level properties such as association (cable vs individual connection), displayed DT, length, cross-section/diameter, unit, color/number, pair index, representation type. Can be revealed through the "insertion points" view toggle. |
| Cable connection | A connection whose Association property is "Cable" and that carries the cable DT. Cable connections of one cable share the same DT. May be placed (graphical) or unplaced. Hybrid cables may include non-conductor connections (optical fiber, tube...). |
| Spare (reserve) cable connection | Cable connection kept in reserve; placed on free terminals of the same strip as the used connections. |
| Function template (of a cable part) | A row of the cable part describing one connection of the cable (function definition, color/number, pair index, potential type, cross-section/diameter, shield designation, ...). Position in the part fixes the order of connections. |
| Standard cable | Optional project-level cable part used as a template for conductor properties of newly drawn cable definition lines. |
| Scheme | Named, user-managed settings set (cable generation, cable numbering, automatic cable selection). |

Key cable properties: Cable type, Number of connections (accepts expressions), Length with unit, Cross-section/diameter with unit, Alternative cross-section/diameter with alternative unit, Voltage with unit, Name of shield, Main function flag, Automatically generated flag, Name automatically assigned flag, Manually set flag (cable DT), Allow manual cable selection only, Do not use cable when adding up cable lengths, Use connected devices as source and target, Exchange source and target, Cable assignment diagram form, Protected routing, Source / Target (derived), Cable unit/wire harness name.

Key connection properties: Association ("Cable" or "Individual connection"), Function definition (conductor/wire etc.), Color / number, Pair index, Potential type (e.g. PE, PEN, N, SH shield, undefined), Cross-section/diameter, Shielded by (shield designation), Alternative cross-section/diameter, Source / Target (manual), Length, Wire harness name, Cable unit name.

### Topology entities
| Entity | Description |
|---|---|
| Routing path network | Set of routing paths, routing points and topology functions on one or more pages (preferably of page type "Topology"), structured through the identifier structure. May be placed or unplaced. |
| Routing path (track) | Segment between two end points (routing point, topology function or topology interruption point) along which connections can run. Always representation type "Topology". Properties: DT, routing length (manual), routing length (automatic, geometric), segment length (manual override, e.g. unscaled drawings or Z), routing path type, routing path cross-section with unit, fill capacity (percent), connection filter, part/material, function text, main/auxiliary flag. Manual or automatically generated. |
| Routing point | Characteristic position in the network (bend, wall opening, offset, outlet, enclosure opening, junction). At most one topology connection point (default: insertion point). Routing paths always end at a routing point. |
| Structure routing point | Routing point whose function definition is "topology structure routing point"; stands for one identification structure and its connected topology functions; has a Connected structures filter. |
| Topology function | Normal function with representation type "Topology", drawn with topology symbols (libraries for scales 1:1, 1:20, 1:50, 1:100). One topology function per device (terminal strips and plug definitions excepted). Has topology connection points (graphical) and logical function connection points (visible in the connection point pattern). |
| Topology interruption point | Interruption point that continues a routing path on another page; at most one topology connection point. |
| Partial routing path | Routing path with function definition "topology partial routing path"; distributed pair (exactly two with same DT; one main, one auxiliary) linking two routing points, used for height differences or page continuation. Properties: height difference (signed), direction for height difference (none/upwards/downwards). |
| Routing connection | Connection with representation type "Topology", generated from multi-line (or single-line cable) connections or defined manually; carries routing track and lengths. A routing connection that found no track is "non-routed" and drawn as a direct thin orange line. |
| Connection point pattern | Per-function table of connection points (designation, plug, level, position X/Y/Z, additional length, direction...) either taken from the part or stored locally on the topology function. |

Routing connection properties: Connection length (mm, integer rounded), connection point length source/target, routing track (ordered list of routing path DTs separated by semicolons; empty means non-routed), routing track specification (manual override), wire termination processing source/target, connection dimension source/target, routing path types (semicolon list, in track order), generated-single-line flag, connection splicers passed through (sorted), distance between splicers and source. Cable-level: cable length, cable connection point length source/target, stripping length source/target, routing track (joint path).

Default graphic conventions (layer defaults): manual routing paths dark red with snap points at start/end/center; automatically generated routing paths orange; non-routed routing connections thin orange; routed routing connections pink.

### Wire harness entities
| Entity | Description |
|---|---|
| Wire harness definition | Function identifying a wire harness: DT + wire harness name, parts (first part line = harness assembly part; further lines up to 999 for extra parts), components. |
| Cable unit definition | Same idea for a cable unit; identified by DT + cable unit name. Cable units are managed parallel to harnesses and may be part of a harness or vice versa. |
| Components | Functions, connections, cables, pins, parts that carry the wire harness name or cable unit name property. |

### Shared rules
- Connections are only re-evaluated when connections are updated; cable data is therefore current only after a connection update.
- Properties of the cable DT, shield names and similar are edited through standard property dialogs (single representation or "global" mode editing all representations).
- Navigators share common features: tree and list view, filter drop-down with "not activated" entry and deactivate/reactivate toggle, quick-input row per filter criterion, configurable list columns, go-to (cross-reference / all representation types / graphic), insert into search results, list with preselection, select in tree, edit in table, properties and properties (global), revision marker editing/deletion where revisions apply.
- Lengths are stored with unit; if no unit is given the project default length unit is used. Option flags control whether a blank is inserted between value and unit in combined outputs.

## Requirements

### CAB-001 Cable definition and unplaced predefinition `[core]`
**Shall:** Seized Schematic shall represent a cable as a cable definition identified by a device tag, displayable graphically (cable definition line or shield) or defined without graphics.
**Details:**
- A cable definition is created by drawing a cable definition line/shield or by predefining it in the cable navigator or device navigator as an unplaced cable.
- An unplaced predefined cable can later be placed on a device connection point, a terminal or a terminal strip (including spare terminals/strips).
- Predefinition must make the cable type and its characteristics unambiguous (number of connections, cross-section/diameter, etc.). Length may be predefined to manage premade/spare cables for later use.
- The cable's functionality rests on connections: cable data is only current after connections were refreshed.
- A cable may contain non-conductor connections (hybrid cable: optical fiber, tubes). Connection points inserted via cable definition line/shield default to function definition "Conductor / wire"; other types must be set per connection definition point, and a connection update raises an error if connection point types contradict the definition points.
- Cable connections may be defined (a) by drawing a cable definition line across connections (sets function definition to conductor/wire and Association to Cable), (b) by placing connection definition points with Association = Cable, or (c) by flagging a connection point of a function as "cable connection point" in its connection point logic. A definition point setting overrides the connection point logic.
- Single-line representation: pulling a definition line over a single-line cable-type connection places a definition point that automatically gets representation type "single-line"; in mixed views (single-line symbols on multi-line pages) the representation type must be entered by hand.
**Acceptance:** Predefine an unplaced cable in the navigator with type and 4 connections, place it later on a terminal strip, and verify it keeps its DT and properties.

### CAB-002 Assignment of connections to a cable `[core]`
**Shall:** Seized Schematic shall assign connections to a cable through a shared device tag and keep graphical definition objects and connection properties consistent.
**Details:**
- Connections belong to a cable when they carry the same cable DT.
- Connections crossed by a cable definition line receive an automatically placed (hidden) connection definition point and take the line's DT. The line's values for displayed DT, length, cross-section/diameter and unit are passed on to those points, but never overwrite a value the point already has.
- Connections whose definition point lies inside a shield take the DT of that shield's cable.
- A connection can alternatively get a definition point with an explicit cable DT and Association = Cable.
- A definition point of a cable connection may inherit the DT from another cable connection definition point to its left (or above, depending on plot frame orientation) using normal DT transfer; this inheritance does not write into the point's Displayed DT field.
- Shrinking a line/shield removes definition points on no-longer-covered connections; enlarging adds points on newly covered connections.
- Setting Association to "Individual connection" removes the cable DT from the connection; if the point had been passing the DT on to further points, the next point receives it. Cable connections defined by a line or shield cannot be removed this way (property read-only).
**Acceptance:** Draw a line over three wires, then stretch it to cover a fourth; the fourth wire gets a definition point with the cable DT and shrinking removes it again.

### CAB-003 Cable definition line geometry and area of influence `[core]`
**Shall:** Seized Schematic shall support cable definition lines as orthogonal or diagonal lines that set definition points at crossings.
**Details:**
- Insertion point is the left end. Line style, thickness and color come from a dedicated layer but can be overridden in component properties; the object may be invisible, and the symbol setting wins over the layer setting.
- Diagonal lines are allowed but produce a warning message.
- Area of influence: for orthogonal lines the line itself; for diagonal lines the enclosing rectangle (DT transfer to existing points happens there, but new points are only created at real crossings).
- Cable definition lines and shields can carry cross-references and show them, but do not show cross-references to the connection definition points they influence.
- Positioning/formatting of displayed properties: see CAB-006.
**Acceptance:** A diagonal line across wires gives a warning but creates points at true crossings; points inside its bounding box that are not crossings get the DT only if already existing.

### CAB-004 Distributed display of cables `[core]`
**Shall:** Seized Schematic shall allow one cable to be displayed through several cable definition lines or shields, possibly on different pages.
**Details:**
- Several lines/shields with the same DT form a distributed display; the complete definition is stored on one of them, which is the main function; all others are auxiliary functions that only need the DT.
- Reports and part/device selection use only the main function's data. A part may be entered on the main function only.
- If data conflict or the main function cannot be identified, the check run reports an error; the first graphical function then becomes the main function.
- When a DT already has a main function, adopting that DT on another function (or placing an already placed main function) automatically clears the Main function flag on the target function.
**Acceptance:** Place two lines with DT W1 on different pages; only one holds the part; the check run flags a second line that also has the main flag.

### CAB-005 Shields: definition, naming and graphical behavior `[core]`
**Shall:** Seized Schematic shall support graphically defined shields with names, areas of influence and distributed display.
**Details:**
- Shields can only be defined graphically; a shield cannot be specified from the connection side. Unshielded connections can be overlaid by a function template that has a shield.
- Shields run horizontally or vertically; a definition point is created wherever a connection crosses the shield's center axis; every definition point lying within the drawn extent is affected and hands the shield information on to its connection.
- Shield name = the connection point designation of the shield symbol. Naming is optional, but required for distributed shields or non-connected shields. Without names, a cable definition line must cross the connection attached to the shield so the connection receives the cable DT.
- Several unnamed shields cannot be told apart initially: after a first assignment of cable connections in the Edit cable dialog (which supplies shield names from the part), the dialog is reopened and assignment repeated; with names present, shield organization is recognized correctly.
- Distribution: shields are distinguished by name; two shields with same name and same cable DT are the same shield (e.g. placed at both ends). Different names mean different shields. A shield may be unconnected, connected on one side or on two sides (via T-node). If several same-named shields attach to one connection, only one cable connection is drawn.
- A shield connected on both sides with representation type "External" turns the shielded cable connection into an external connection regardless of the functions' representation types; it is not shown in the connection navigator.
- Subsequently drawn shields (those defined on the cable part may but need not be drawn) get the DT of the cable containing the shielded connection; the name must still be entered. A "shielded by" value on a connection need not drive assignment, but if filled it must match the shield.
- Automatically generated cables: shields are not generated; existing cables are not split; if a shield DT differs from its shield connection's DT, the shield takes the connection's DT (e.g. W8 on shield becomes W7).
- In parts management, shields are not separate function templates: a template with function definition conductor/wire and potential type SH implies a shield, created automatically before that connection when the cable is inserted; the shield name comes from the template's Color / number. At device selection a template for the shield is created and mapped to the named shield in the schematic.
**Acceptance:** Two same-named shields with one DT at two page locations resolve to one logical shield; renaming one makes them two.

### CAB-006 Display and formatting of cable properties `[core]`
**Shall:** Seized Schematic shall let cable and shield properties be displayed next to the symbol with selectable arrangements and an alternative cross-section/diameter.
**Details:**
- Properties (e.g. DT) can be shown on the symbol at four rotation angles.
- Property arrangement field (Display tab) offers predefined configurations (e.g. "Shield designation, right top, 0 deg", "Upper left", "No display"). A predefined arrangement is recomputed when the line/shield is resized; text alignment follows the position (e.g. upper left extends text up and left).
- User-defined arrangement: position always relative to insertion point, moves with it.
- Alternative cross-section/diameter with alternative unit (free entry, independent of parts management, for parallel display e.g. AWG and mm2). Available on cables (alternative cross-section/diameter, unit for it, and combined with unit) and on connections (same three), usable in reports.
**Acceptance:** Choose an arrangement, resize the shield, and verify the text is repositioned; enter 14 AWG as alternative and see it in a report column.

### CAB-007 Source and target of a cable `[core]`
**Shall:** Seized Schematic shall compute the source and target of each cable from its connections according to defined rules and project settings.
**Details:**
- Basic rule order: first the identifying hierarchy given by the structure identifier; if both ends are terminals/plugs with the same identifier, the smaller number is source (X1 before X4, X4 before X33); both ends terminals/plugs with different identifiers, neither "X": alphabetically first identifier is source (A44 before B34); one of them "X": the "X" identifier is always the target (Y4 -> X33, A4 -> X33); neither end a terminal/plug: alphabetically first is source (M34 before M4, L4 before M34); only one end terminal/plug: that end is the source regardless of the hierarchy rule; multiple targets: apply rules at the first (graphical) cable connection; DT changes on one end only: keep source/target; DT changes on both ends: recompute.
- Contradictions between connections (different devices): the first cable connection wins. "First" is decided by setting the setting "source/target by cable navigator sequence": on = first in navigator order; off = graphically first connection according to the plot frame's reporting direction. Each individual connection also has its own source/target (smallest DT is source by default), which can differ from the cable's.
- Decision flow: take source/target of the chosen first connection; if cable flag "Use connected devices as source and target" is on, skip pins of that connection; if project setting the setting "cable source/target from cable connections" is on, the cable adopts them directly; otherwise apply the rules above to the determined pair; finally, if the cable flag "Exchange source and target" is on, swap them.
- Source/target of the cable are visible in Edit cable, cable reports, connection diagrams and as cable properties Source and Target (usable in the schematic, block properties, external editing, reports). The cable navigator list view shows the individual connection's source/target instead.
**Acceptance:** A cable between terminal strip X3 and device -M1 has source X3; with "Exchange source and target" it flips.

### CAB-008 Page-oriented determination of source and target `[core]`
**Shall:** Seized Schematic shall optionally determine cable source/target from per-connection source/target, down to placement on pages.
**Details:**
- Enable the project setting "cable source/target from cable connections"; this makes sense if the schematic is drawn so that all connections of one cable share source and target.
- For page-oriented behavior also enable the project setting "connection source/target from placement". Per-connection source/target can be forced with the manual Source / Target property on connected functions.
**Acceptance:** With both options on, two cables drawn on separate pages with swapped terminal order keep source = page-first end.

### CAB-009 Source and target of cable connections `[core]`
**Shall:** Seized Schematic shall determine and output source/target of individual cable connections in the context of their cable.
**Details:**
- Only determined in the Edit cable dialog, cable reports and connection diagrams.
- If the cable flag "Use connected devices as source and target" is on and an end of the connection is a pin, the pin is skipped and the connected function is used; otherwise the connection's source/target is used.
- For report output, if the project report setting "Apply source / target of cable connections from connections" is on, the connection's source/target is output as is; if off, a connection end that equals a cable source is output as the cable connection's source, else as target.
**Acceptance:** Toggle the report setting and observe swapped source/target columns for a connection whose own source is the cable target.

### CAB-010 Sorting of cable connections `[core]`
**Shall:** Seized Schematic shall sort cable connections in a defined order before assigning part connections.
**Details:**
- One source: order of appearance in the schematic; for a terminal strip source, the strip's terminal order applies.
- Several sources: grouped by source (using the source/target rules), then ordered within groups.
- Exception: with setting "Always sort cable connections according to plug sequence" on and target a plug while source is not, sort by target order (pin designations). With the setting off, terminals and plugs are treated alike and sorted by plug/terminal sequence at the source.
**Acceptance:** Cable from strip X1 (terminals 3,1,2) yields connections ordered 1,2,3.

### CAB-011 Spare cable connections and connecting missing connections `[core]`
**Shall:** Seized Schematic shall place spare cable connections on terminals and offer a command that creates and connects missing cable connections between terminal strips.
**Details:**
- Spare connections are placed on the terminals of the strip where the other connections lie; if no free terminals exist, a message is shown.
- Command "Connect cable connections" works on selected cable definitions/shields (main functions), a hierarchy level in the cable navigator, or pages. Preconditions: the cable already connects two terminals (at least one connection fully connected) and a part is assigned.
- For each cable connection of the part not placed yet, a spare (unplaced) terminal is created in the strips; unplaced connections between those terminals are created from the part's function templates, with the terminal DTs entered as source and target.
- Terminal type: default "terminal with saddle jumper, 2 connection points"; PE terminals for potential type PE, SH terminals for SH, etc. New terminals are sorted and numbered at the end of the strip like individually generated ones.
- Whether the generated terminals of a strip are wired externally or internally is copied from the first terminal of that strip that was placed graphically (the external/internal setting of its connected connection point in the connection point logic).
- A result message reports counts of generated connections and terminals.
**Acceptance:** A 5-core cable with 3 connected cores yields 2 new unplaced connections and 4 spare terminals (2 per strip).

### CAB-012 Inserting a cable as a device `[core]`
**Shall:** Seized Schematic shall place a cable part from the insert center as a sequence of graphical objects derived from the part's function templates.
**Details:**
- Objects are offered one after another in the order defined in the part: cable definition, each cable connection, shields. The symbol of the line or shield is attached to the cursor; for connections the Color / number is displayed.
- A shield is generated automatically before a shielded connection (template with potential type SH), taking its name from that template's Color / number.
- Placing a cable connection generates a connection definition point. If a non-empty definition point already exists, ask whether to keep or replace it; replacing deletes the old one and creates a new one with data from the part.
- Example sequence for templates (cable definition; conductor "1" undefined potential; conductor "SH" potential SH): cable definition, connection 1, shield "SH", connection SH.
**Acceptance:** Insert a part with a shielded core: prompts appear in order and the shield named SH is created before the SH connection.

### CAB-013 Standard cable `[core]`
**Shall:** Seized Schematic shall support a project-level standard cable that pre-assigns conductor properties when a cable definition line is drawn.
**Details:**
- Configured in project cable settings by part selection; the part is stored in the project. Without a standard cable, no connection assignment occurs on drawing.
- On drawing a cable definition line, connections crossed are searched for an existing cable DT:
  - none found: a new cable DT is created and the standard cable's connections are assigned to the crossed connections using the same identifying properties as automatic assignment (see CAB-027). Only properties from function templates are transferred; the new cable does not take over the part, cable type or unassigned templates.
  - at least one crossed connection already belongs to a cable: the line takes the first cable DT found and free connections of that cable are assigned to the new connections where possible.
- Existing connection properties are not changed.
**Acceptance:** With a standard 4-core cable, drawing a line over 3 plain wires creates a cable with those wires carrying the first three core definitions.

### CAB-014 Defining cables and cable connections manually `[core]`
**Shall:** Seized Schematic shall support manual definition of cables via lines, definition points and connection point logic.
**Details:**
- One cable definition line per DT is required; more allowed (distributed). Further connections join via definition points.
- Procedure on definition point: place a connection definition point, enter the cable DT in Displayed DT, set Association to Cable.
- Procedure on connection point: open the function's properties, symbol/function data tab, connection point logic; tick "cable connection point"; connection point type, potential type and other properties can be edited; data saved with the function; attached connections inherit the properties and become cable connections.
- Definition-point settings have priority over connection point settings.
**Acceptance:** Tick the cable flag on a terminal connection point; the wire attached is a cable connection after connection update.

### CAB-015 Reusing existing cables, connections and shields `[core]`
**Shall:** Seized Schematic shall let users adopt existing cable DTs, cable connections and shield DTs via a DT selection dialog.
**Details:**
- Existing cables/connections are used by DT selection; functions must match: cable definition lines only on cable definition lines, connections only on connections.
- If Association = Cable on a definition point or connection, the DT selection dialog opens; otherwise the "use existing connections" dialog.
- Cable/shield: select an existing project cable DT, generate a new DT, or add a new cable definition for an existing DT. An unplaced cable definition line that is used is removed from the list and its data move onto the placed line. Choosing a shield connection adopts the shield DT and designation (the shield connection, placed or unplaced, is not consumed).
- "Next" semantics: with a DT selected, a new DT with next free counter is created; with a cable definition or a cable connection selected, another cable definition for the same DT is created.
- Cable connections: pick a connection in the selection dialog; its DT is adopted and the connection assigned to the cable.
- Entry points: properties dialog Cable/Shield tab, or Connection definition point tab, using the "..." button beside Displayed DT.
**Acceptance:** On a new line, choose existing DT W4 via the dialog; it becomes an auxiliary representation of W4.

### CAB-016 Prefabricated cables `[ext]`
**Shall:** Seized Schematic shall support prefabricated (fixed-length, plugged) cables modeled as modules and displayed with their connected devices as source/target.
**Details:**
- Schematic settings: cable flag "Use connected devices as source and target" (pins skipped when determining and outputting source/target; affects only edit dialogs for cables, terminals, plugs and reports; the connection navigator still shows pins); a project setting that forces direct connections at the direct connection points of pins, so that a link between a device connection point and a pin's direct point is always a direct connection (colored per layer setting for internal/direct connections, not numbered, not routed).
- Joint management of male and female pins as one combined function is not supported for prefabricated cables.
- Parts management: module with product grouping Electrical engineering > Cables > Prefabricated; function templates for cable definition and each conductor (with color/number, cross-section, ...); add one plug part (single-layer) or two (double-layer); each part has a DT or DT ID; function templates are summarized automatically after each change unless the user setting is off (then via a manual "summarize function templates" command), plug templates are listed as subparts below the cable templates; a cable-definition template is auto-added as first grouping element when missing.
- Assignment of conductors to pins: columns "conductor start" / "conductor end" (only for the prefabricated subgroup); single-layer needs start only, double-layer both. Pin reference forms: position of the pin's function template; subordinate DT + pin designation (e.g. X1:2); DT ID + pin designation. Dedicated check runs validate pin assignments in part data and find cable connections not attached to correct pins.
- Plugs may be screwed or welded; welded plug parts should use "suppress in bill of materials" (not shown in bill of materials navigator, assemblies or manufacturing data interfaces; only the module is listed).
- Tips: create by copying a cable part and saving it as a module through the record type property; give plug parts a subordinate DT of the cable so pins appear below the cable DT in the device navigator; from a configured prefabricated cable in the schematic, "generate part" can create the module.
- Part length for prefabricated parts is held in a prefabricated length property and transferred to the cable on part selection (see topology protected routing). Prefabricated cables are always excluded from cable length summation (CAB-031).
**Acceptance:** A prefabricated cable with plug X1 and X2 shows the devices behind the plugs as source and target in the cable report while the connection navigator still lists the pins.

### CAB-017 Automatic cable generation `[core]`
**Shall:** Seized Schematic shall generate or complete cables automatically from connections flagged as cable connections, then number them and select parts.
**Details:**
- Process: connections are updated first; then (1) cable generation, (2) cable numbering, (3) automatic cable selection, according to chosen schemes. Numbering and selection can be run separately.
- Generation assigns free cable connections to suitable existing cables; if none fits, a new cable DT is created and a definition point with that DT placed on the connection. Only one cable definition line and one definition point are placed on the cable's first graphical connection; definition points with the same DT go on all others. Lines go on a separate layer, definition points do not.
- Eligibility: connection Association = Cable and no full DT yet (may also be connections of an existing cable, in which case points with correct DT are set); alternatively the source connection point has the cable connection point flag. Look at the connection point that comes first graphically (in the plot frame's orientation): if it is a cable connection point a cable is generated, whatever the second point is; if it is not, no cable results. No cable is generated when any target of the connection is a graphical function or an external function. Shields are never generated.
- Preconditions: selection of connections or objects containing them (graphics or navigator), connections generated and up to date.
- Objects created automatically carry an "automatically generated" mark so each run first deletes them and regenerates (allowing re-runs with other settings). An unnamed definition line named during the run is marked "name automatically assigned": such names are cleared and reassigned next run, manual names persist.
- Convert automatic to manual: command on selected cables, pages or project clears the automatic mark so later runs leave the cables unchanged; for a single cable uncheck "automatically generated" in the cable tab of its properties.
**Acceptance:** Generate cables, change scheme, run again: all auto-generated lines are replaced; after "Automatic to manual" they survive a re-run.

### CAB-018 Deleting automatically generated cables `[core]`
**Shall:** Seized Schematic shall delete automatically generated cable objects for a selection or the entire project.
**Details:**
- Selection: cables in the editor or navigator, or pages/project in the page navigator; option "Apply to entire project".
- Deletes all cable definition lines and definition points marked as automatic; also removes automatically assigned DTs on manually drawn lines/points. Manual lines and points are untouched.
**Acceptance:** After deletion only manually drawn lines remain and their manual DTs are intact.

### CAB-019 Project settings for cables `[core]`
**Shall:** Seized Schematic shall provide a cable project-settings page.
**Details:**
- Always sort cable connections according to plug sequence (see CAB-010).
- Ignore subordinate DTs for nested targets: affects numbering, automatic generation and report output; when on, the superior device (e.g. device box) is the cable target instead of the subordinate strip; target display for cable connections is unchanged (subordinate DTs always shown). Example: two connections between strips in boxes -U1 and -U2 give two cables when off (-U1-X1 to -U2-X3 and -U1-X2 to -U2-X4) but one cable between -U1 and -U2 when on.
- Cable source/target from cable connections (CAB-008).
- Source/target by cable navigator sequence (CAB-007).
- Measuring unit for cable length: used in cable diagram output when a schematic cable has no unit; schematic entries unchanged.
- Cross-sections with blank character / Lengths with blank character: insert a space between value and unit in combined properties.
- Standard cable (CAB-013).
- Tab "General": autoconnecting line representation, either cable-oriented (colored by cable) or potential-oriented (colored by potential).
- Tabs "Multi-line" and "Single-line": per representation type, choose the symbol (by number/name via symbol selection) used for definition points created on cable definition lines / during automatic generation, and the symbol used for definition points created in shields.
**Acceptance:** Switch nested-target option and observe the number of generated cables change from two to one in the example.

### CAB-020 Schemes for automatic cable processing `[core]`
**Shall:** Seized Schematic shall let projects choose and manage schemes for cable generation, cable numbering and automatic cable selection.
**Details:**
- Project setting page "automatic cables" selects one scheme for each of the three; each has a manage button opening its scheme editor with a scheme drop-down and toolbar (new, copy, rename, delete etc.).
- Cable generation scheme: group "place properties": at cable definition line (off = lines only, no property text) and at connection definition point (off = no property text there). "Only complete existing cables" (on: only complete existing placed/unplaced cables by grouping connections between same targets within the selection, no new cables; off: complete existing and create new ones). "Combine main functions between identical targets" (default on: multiple main functions between identical targets merge, first graphical line main and later ones auxiliary, one cable with the first line's data; off: one cable per main function).
- The same editors are reachable from the generation dialog and from the numbering and selection dialogs.
**Acceptance:** With combine on, two lines between the same targets produce one cable; off produces two.

### CAB-021 Cable numbering scheme: format and sequence `[core]`
**Shall:** Seized Schematic shall number cable DTs by formats built from project structure, source and target.
**Details:**
- Format options: from project structure (device structure for cables; also enables the Sequence tab); by source (e.g. -W=A1+O1-X1); by target; by source and target; by target and source.
- When a cable on a PLC connection point is numbered with a format using source and/or target, the plug designation of that point is shown in the resulting DT; for bus ports the bus interface name is added as well.
- With long identifier structures the identical identifier of source/target may be suppressed in the cable DT counter (full structure remains in Full DT).
- Separator between source and target (any character, default "/" for DIN projects).
- Create subcable: default on for any format with source/target; multiple cables between identical targets are differentiated only by a subcable; off continues the normal counter (only possible for "from project structure").
- Source and target in brackets: square brackets or parentheses; project-wide option to hide brackets in DTs. Examples: -W(-X1/-M1).1, -W[-X1/-M1].1, hidden form -W-X1/-M1.1.1. Bracketed DT components are not subdivided further and are interpreted as prefix, counter or subcounter depending on position (e.g. -W(=A+O-X1).1 counter; =A+O-(=A-X1/=B-X2)W1 prefix).
- Option group for appending a connection point designation: separately for source and target, the designation of the graphically first connection point is appended to that end's DT using a separator (any character except "?", ":" and "."; default comma). Disabled for "from project structure".
- Sequence tab (only for "from project structure"):
  - Number manual cables first (cables without automatically placed line first, in graphical order; terminal/plug orientation then irrelevant for them; has priority over the plug option).
  - Number terminal-/plug-oriented (cables at terminals or plugs first, in strip order by source DT, terminals and plugs equal; off: graphical sequence, schematic logic of the plot frame and position of main function).
  - Number cables at same targets consecutively (example W1,W3 to X7 and W2,W4 to X8, increment 1: W1 stays, W2 becomes W3, W3 becomes W2, W4 stays).
  - Number cables at plugs first: No / All / Only those automatically generated; combined with manual first the orders are: All -> manual at plugs, manual not at plugs, automatic at plugs, automatic not at plugs; Only automatic -> manual (any), automatic at plugs, automatic not at plugs.
**Acceptance:** Format "by source and target" with separator "/" gives -W(-X1/-M1).1 style DTs; two cables between the same targets get .1 and .2.

### CAB-022 Number cables command and preview `[core]`
**Shall:** Seized Schematic shall provide a command that renumbers cable DTs with a scheme, start value, increment and optional preview.
**Details:**
- Works for selection of components, cables/connections in navigators, pages or project; numbering applies to all devices sharing the DT so connected devices (e.g. prefabricated cable plugs) stay together.
- Fields: scheme (with manage button), start value, increment, Keep existing cable DTs (on: only new/copied cables and those with "?" in the identifier are numbered; off: everything renumbered. Example start/inc 1, before W2 ?W W3 W5: on gives W2 W1 W3 W5, off gives W1 W2 W3 W4), Keep identifier (on: only counters reassigned, identifier prefixes retained, leading "?" dropped; off: identifier replaced by the scheme's identifier. Example before WB2 WB3 WD3 ?WD3 WD5: on gives WB1 WB2 WD1 WD2 WD3, off gives W1..W5), and Preview of result.
- Manually set cable DTs (property on the definition point) are optionally renamed per user decision during numbering.
- Preview dialog: table with old DT left and new DT right for lines, shields and definition points; new values differing from current are highlighted; user can accept, edit or revert row-wise ("use original DT"); finally identical previous DTs are renamed identically so assignments remain.
**Acceptance:** Run the example above with both states of Keep existing cable DTs and obtain the stated results.

### CAB-023 Generate cables dialog `[core]`
**Shall:** Seized Schematic shall offer a single dialog combining generation, numbering and selection settings.
**Details:**
- Opened with selected components, cables/connections in navigators, or pages/project.
- Group cable generation: scheme. Group cable numbering: scheme, start value, increment, Keep existing cable DTs. Group automatic cable selection: scheme and "Only automatically generated cables" (on: selection only for automatically generated cables; off: manual ones included). Preview option leads to CAB-022.
**Acceptance:** Running with "only automatically generated" on leaves a manually drawn cable's part unchanged.

### CAB-024 Cable part selection: manual and automatic `[core]`
**Shall:** Seized Schematic shall assign cable parts to cable definitions manually or automatically.
**Details:**
- Manual: part selection from the properties dialog (cable type field "..." overwrites data without conflict dialog), from navigators or device list; also Edit cable part number cell.
- Property "Allow manual cable selection only": excludes cable from automatic selection.
- Automatic: only the main part (first part of product group Cable) is replaced. Works on selected cable definitions with a chosen scheme. Compares voltage entered on the cable, voltage of connections (via potentials), number of connections and number of spare connections; scheme properties and entry order are respected; first manufacturer match if none specified.
- PE/PEN count from the scheme (0, 1, 2): added to the needed connections; if no part without PE/PEN exists in the voltage range, a part with PE/PEN is used.
- Values predefined on the cable are honored: a cable type not in the scheme's list but typed on the cable leads to selection of a cable of that type with fitting connection count; missing cross-section comes from voltage-dependent defaults (same as manual selection).
- Dialog "Automatic cable selection": scheme and "Only automatically generated cables" (also named cables); for whole project or selected cables.
- Number of connections input on a cable accepts expressions: number + PE/PEN/N counts as that many connections including the protective conductor (4PE = 4 total, one PE); number + other letters uses just the number (4G, 4X = 4); number letter number multiplies (3x3, 3a3 = 9); number + number adds (3+3 = 6).
- Cable parts used in the project are stored with the project and can be edited when handed on; selected properties (e.g. prices) may be removed before handover.
**Acceptance:** Cable with 5 cores and 300 V picks the 300 V part (not 500 V) when both exist with enough cores.

### CAB-025 Automatic cable selection scheme `[core]`
**Shall:** Seized Schematic shall store automatic cable selection criteria as schemes with a preselection list of cable types.
**Details:**
- Table "cable preselection": toolbar new (part selection, add), edit (replace selected), delete, move up/down. Values default from parts management and can be overridden per row.
- Columns: Manufacturer; PE conductors (0/1/2); Number of connections (several values separated by commas allowed); Voltage in volts (maximum usable voltage; blank = unlimited; the smallest adequate voltage is chosen, e.g. 300 V cable for 300 V need, 500 V for 400 V need).
- Group "number of connections": Minimum number of spare cable connections (threshold above which the spare count applies), Spare cable connections (count), Adjust default number of connections (calculate connections in cable, add spares, compare with the entered value; the larger is accepted and the matching or next bigger cable chosen; PE/PEN counted, shields not).
- Transfer all values to components: on = also fill empty fields on components; off = only fields that already hold a value.
**Acceptance:** Need of 10 connections with spare rule +2 selects a 12-core cable.

### CAB-026 Manual assignment of cable connections to part connections `[core]`
**Shall:** Seized Schematic shall let users move and swap cable connections against the function templates of the assigned cable part.
**Details:**
- Needs a part on the cable. A placed or unplaced cable connection overlays a function template if identifying properties match; shield name is compared first; if a template with shield has no connection with that shield, an unshielded connection can take it. Shields therefore need not be drawn.
- Order of templates follows the tree view of the cable navigator and is constant.
- Move: only to free template positions; others are unchanged; PE/PEN and SH connections cannot move to templates of another potential type or to another shield; unshielded connections may move to a shielded template. Data in the definition points update: existing data overwritten; new data written to the line/shield only where empty there.
- Exchange: only same potential type; PE/PEN and SH only among themselves; not across different shields. Exchanging swaps pair index, color/number and cross-section/diameter at the definition points. Exchanging two shields affects shielded connections indirectly (name changes may break template matching; result shown immediately).
- Moving a connection that carries a shield also moves the shielded connections.
**Acceptance:** Moving a PE conductor to a non-PE template is refused; exchanging two conductors swaps their colors.

### CAB-027 Automatic assignment of cable connections `[core]`
**Shall:** Seized Schematic shall assign part connections to cable connections automatically in two modes.
**Details:**
- Mode "Reassign all": part connection properties overwrite cable connection properties; only the potential type is compared; shield organization retained but designations may change.
- Mode "Keep existing properties": assignment only if identifying properties match; existing properties kept, additional part properties added. The identifying properties are function definition, shield designation, pair index, potential type, color/number and cross-section/diameter. Matching rules: where the part connection has a value, the cable connection must carry the same value; blank part property matches anything; shielded conductors also match unshielded connections but an already found shielded match takes preference. Example for cross-section: part 5/cable 5 match; 5/2 no; 5/blank no; blank/5 yes; blank/2 yes.
- Requires a selected cable definition and a part on the cable; sequence of cable connections is re-sorted using CAB-010; terminal strip sources order by terminal order.
- Data on definition points updated like in CAB-026.
- Commands are also in the cable navigator and the Edit cable dialog under "assign cable connections".
**Acceptance:** Keep-existing leaves a manually colored wire alone while blank-color part rows fill empty ones.

### CAB-028 Edit cable dialog `[core]`
**Shall:** Seized Schematic shall provide an Edit cable dialog showing cable data and the mapping of cable connections to part connections.
**Details:**
- Opens for a selected cable line/shield, connection or definition point with Association = Cable, or from the cable navigator; connections are refreshed on opening; title shows the full cable DT; cables with representation type External or Graphic are not shown.
- Table "Cable information" (one row, configurable columns): part number [1] (further part columns optional) with "..." for part selection (new part's templates appear at once), length with unit, source/target columns, etc. Non-editable cells are grayed. Graphical preview shows the part image of the selected cell. Popup: Device selection (select cable part from connection properties), Properties (global).
- Table "Connections": cable connections with targets next to function templates of the part (template properties not editable). Order: with a part, the part's template order is fixed and overriding connections take their template's position; without part or with no matching template, connections follow after the templates sorted alphanumerically by color/number, named before unnamed; unnamed in graphical order per plot frame.
- Columns (configurable): Status (icon: overlays a template / free template), Connection color / number (button opens project color list), Color (graphic) (shows color if code is defined in project colors, else black labeled box), Shield (graphic) (marks shield extent; connection point as dot; oval when shielded connections are consecutive, interrupted otherwise; multiple shields side by side), Pair index (graphic) (dot marking pairs; only the part before a dot counts so 2, 2.1, 2.2 belong together), Connection association (Cable / Individual connection, see CAB-002).
- Selecting a cell shows the connection's page in the preview with a marker at the position.
- Arrow buttons move the selected connection to free template positions (rules of CAB-026); exchange button swaps two.
- Popup: new cable connection (creates connection), delete cable connections (unplaced only), collect cable connections, assign cable connections (CAB-027), properties (global).
- Collect cable connections: finds further connections between the same sources and targets not belonging to any other cable and appends them as candidates to the lower part of the table; the user decides membership by Association.
**Acceptance:** Open for a cable with a 4-core part and 3 wires: one free template shows with a free status icon.

### CAB-029 Cable navigator `[core]`
**Shall:** Seized Schematic shall provide a navigator listing project cables in tree and list views.
**Details:**
- Tree: cable DTs with their cable definition lines, shields and cable connections below. List: by default identifying name, function definition, source DT, target DT, plus all connection-capable properties and cable properties (number of connections, cross-section/diameter...).
- Common navigator features (filter, quick input, etc.) apply.
- Dialog-specific commands: New (function definition selection), Delete (also removes placement; deleting placed functions can alter connections), Place (Shift = individual functions mode; Backspace = place-device dialog), Assign (hang function data on cursor to assign to a component; component must have at most as many connection points as the function; multiple functions consecutively or block-wise), Route (topology), Show/Hide routing connections, Edit (Edit cable), Number cable DT, Collect cable connections, Assign cable connections (keep existing / reassign all), Automatic cable selection, revision marker edit/delete, go to variants, insert into search results, list with preselection, select in tree, edit in table, properties, properties (global).
**Acceptance:** Select two cables, choose Number cable DT, and the numbering dialog opens.

### CAB-030 Cable and shield property tabs `[core]`
**Shall:** Seized Schematic shall provide Cable and Shield tabs for editing cable properties.
**Details:**
- Reachable from graphics, cable navigator or device navigator; in "global" editing the tab title carries "(device)" and edits all representations.
- Fields: Displayed DT (proposed automatically when auto-numbering on insertion is enabled; left empty for newly inserted shields; a menu or button creates or picks a DT); Full DT (structure identifier of the environment plus displayed DT; a button opens the Full DT editor, e.g. to choose another mounting location); Type (cable type; "..." opens part selection, overwriting old data without conflict dialog); Function text (plus read-only "function text (automatic)" = manual text else path function text, and "function text (common)" = automatic text or that of the main function); Number of connections (expressions per CAB-024); Length (with unit; default unit from project settings); Connection cross-section/diameter + Unit (list dialog, unit auto-filled for predefined values); Voltage with unit (auto-filled on part selection); Name of shield (shields only; auto-filled when an existing shield-type function is reused); Main function (kept in sync with the symbol/function data tab, cleared automatically when the DT already has a main function).
- Formatted properties available for reports: cross-section/diameter with unit; number of connections and cross-section (e.g. 4x1.5); also with unit; also with length; type plus connections plus cross-section; the same with length (examples "NYY-J 4x1.5 mm2 20 m").
- Flag "Use connected devices as source and target" on main and auxiliary functions.
- A per-cable exclusion flag for length summation is added through the property table (CAB-031). "Allow manual cable selection only", "Cable assignment diagram form" are likewise table properties.
**Acceptance:** Entering "3x3" in number of connections yields 9 for automatic selection.

### CAB-031 Adding up cable lengths `[core]`
**Shall:** Seized Schematic shall total the lengths of cables per complete cable type and create cable project parts.
**Details:**
- Project-wide only (project selected). Cable lengths must be entered. Parts must carry length basis data: quantity per packaging, price unit and quantity unit (example: 4 rolls of 25 m: price unit 25, unit m, quantity/packaging 4).
- Cables are combined by "complete cable type" = identical cable type, number of connections, cross-section/diameter and its unit (parts may differ).
- Dialog columns: Lengths in (unit from project cable settings), Complete cable type, Calculated length (sum), Longest single length, Part number (part of the longest cable; popup to choose another, even shorter), Part variant, Part length, Required quantity (= calculated length / part length, editable, e.g. three 57 m pieces need three 100 m drums). Popup: Part selection (quantity recomputed), Delete (removes the cable parts concerned from later reports).
- On OK the old cable project parts are removed, new ones created, the quantity on individual cables is reset to zero. Project parts are visible and editable in the bill of materials but overwritten at the next calculation; they are shown when the "cable project parts" option is active in part settings and the project-part column is enabled.
- Exclude cables: a per-cable exclusion flag (added through the properties table); prefabricated cable parts are always excluded. A message appears if a main part has quantity zero (possibly produced by this calculation).
**Acceptance:** Three cables of 57 m of one type produce one project part with calculated length 171 m, longest 57 m and required quantity 2 for 100 m drums, editable to 3.

### CAB-032 Cable parts in reports `[core]`
**Shall:** Seized Schematic shall control output of cable-related parts in part reports.
**Details:**
- Part report settings: Cable parts (parts on lines/shields), Cable project parts (from length summation), Connection parts (on definition points or unplaced connections), Cable connection parts. Defaults can be set in project report settings.
- Cable parts of quantity zero can be filtered (product group cable AND quantity 0); outputting them shows accessories and premade cables outside the summation while project parts show what to order.
- Display/output settings: "Restrict output of cables" with "output from number of connections" minimum.
- New report generation or update of an existing one.
**Acceptance:** Enable cable project parts and see aggregated cable drum parts in the summarized parts list.

### CAB-033 Cable assignment diagrams `[ext]`
**Shall:** Seized Schematic shall generate cable assignment diagrams that document standardized cable structure and usage.
**Details:**
- A diagram shows cable structure, end equipment (plugs), project use of the cable, and may include cable parts.
- Only cables with a value in property "Cable assignment diagram form" are included; this report type cannot be assigned through the general output-to-pages settings. Other report blocks may be limited via manual filters; the form property is usable for sorting and filtering (one block per form name). Cable diagram can be filtered to cables with empty form property. Cables with an assignment diagram can be hidden from DT lists and bills of materials by filter (output by default).
- Generation per cable type combined with a summarized parts list form: all cables with the same form go into one block; sorting only within a block. Result: block with pages of the diagram and the summarized parts list.
- Setup: place an "insertion point of next form" in the diagram form with report type summarized parts list, option "new page" (own page vs same page) and chosen next form; assign the form property to all cables of one cable type (select main functions in the navigator list showing cable type, add the property in the properties tab, browse for form); create report by choosing report type, then starting page structure identifier.
**Acceptance:** Two cable types with different forms produce two report blocks each with diagram and parts pages.

### CAB-040 Topology concept and pages `[core]`
**Shall:** Seized Schematic shall provide a topology planning layer in the two-dimensional editor for building routing path networks and routing connections.
**Details:**
- Purpose: plan routing tracks through which any connections, cables, tubes or pipes are routed; determine route and length of each routed object.
- A network can be created independently of other project content and is structured through the identifier structure (pages, devices...), e.g. one location designation per network by splitting pages and using structure boxes.
- Networks may be placed or unplaced. A page type "Topology" exists; symbols placed there automatically get representation type "Topology"; no autoconnecting on topology pages. A network may be drawn on any page type, but only topology pages give the automatic assignment.
- Additional representation type "Topology" for functions and connections; connections of this type take part in synchronization.
- Connection filters control which connections may use a track.
- Background images (including imported DXF/DWG drawings) can sit on a layer with the "background" setting, always at the very bottom (below autoconnect lines), as a basis for drawing the network.
- Reports: topology routing path list (routing paths with data and routing points, or topology functions with data), routing path diagram (per path the connections and cables passing), routed cables/connections (all routed objects of the project).
**Acceptance:** Place a symbol on a topology page and verify it gets representation type Topology and no autoconnect lines appear.

### CAB-041 Routing paths `[core]`
**Shall:** Seized Schematic shall model topology routing paths as sections connecting routing points or topology functions, manually drawn or automatically generated.
**Details:**
- Always representation type Topology (fixed). Optionally made of a material and may carry a part. Default look: dark red line with snap points at start, end and center.
- Manual routing path: drawn like a polyline through any points; only start and end points are snap points, intermediate vertices are graphics only; cannot be closed. Both ends must attach to a routing point, a topology function or a topology interruption point. Where two paths cross, a routing point must be set at the crossing, otherwise connections cannot switch from one path to the other.
- Length properties: routing length (manual), routing length (automatic) = sum of partial lengths of the geometry (scale aware), and segment length (manual entry for non-scaled drawings or Z-axis values). If no routing length is entered it is computed from page scale and graphical length.
- Automatically generated routing paths: connections never enter a path in the middle; when a topology function has no path attached, a path from it to the closest routing point is created, persists across routing runs, shown orange. Typical use: many targets in an enclosure placed near one routing point. Their length is not computed automatically; only a manually entered length counts.
- Properties shown for an uneven number of segments at the middle segment, for an even number at the segment before the middle.
**Acceptance:** Drawing a path through three vertices ending on an empty area is refused or completed only on a valid end object.

### CAB-042 Routing points and structure routing points `[core]`
**Shall:** Seized Schematic shall support routing points and structure routing points as the junctions of a routing path network.
**Details:**
- Routing point: curve, wall cut-out, offset, outlet, enclosure opening, jump-in position for a connection to a target, junction or link between paths; routing paths always end at routing points (a routing point interrupts paths). Optional material. At most one topology connection point (default: insertion point).
- Function definition decides ordinary or structure routing point.
- Structure routing point: represents one identification structure and its connected topology functions; topology functions can be created at it manually or automatically; lets users route between identification structures (e.g. between enclosures) without placing all connected devices. Has the Connected structures tab (CAB-061).
**Acceptance:** A structure routing point is created by choosing the "topology structure routing point" function definition and shows the extra tab.

### CAB-043 Topology functions and their special cases `[core]`
**Shall:** Seized Schematic shall support topology functions with topology connection points, including terminal strips, plugs, cable definition lines and interruption points.
**Details:**
- A topology function is a normal function with representation type Topology; additional symbol libraries offer topology symbols sized for page scales 1:1, 1:20, 1:50 and 1:100 (so that enlarged symbols stay readable on pages drawn at reduced scale). A symbol with a topology connection point gets type Topology on insertion. Placing a multi-line function as Topology (e.g. from the device navigator) selects the topology symbol per function category matching the function definition.
- One topology function per device; terminal strips may have several.
- Main function is placed in topology; auxiliary functions are handled in the connection point pattern.
- Topology connection points exist only to build the network (not evaluated as normal connection points, no autoconnect between them); usually one per symbol variant; a symbol must never combine topology and ordinary connection points. The function still has logical function connection points, visible only in the connection point pattern. Paths attach to topology connection points; routing connections attach to the function connection points of the pattern.
- Cable definition lines on topology pages automatically get representation Topology and function definition "topology cable"; they have no topology connection point and no DT adoption on crossed connections.
- Topology interruption points continue a path on another page like normal interruption points; at most one topology connection point (default insertion point).
- Terminal strips: only strips (not single terminals) are topology functions; terminals live in the strip's connection point pattern. A strip may appear in several networks but only once per network; in each network only connection points that connect to topology functions of that network are placed in the pattern, extending automatically during routing. The pattern at strips is local; "update connection point pattern" rebuilds it from all terminals with their parts and then breaks direct relation to the terminal parts. Terminals without connection point designation use connection point logic (internal/external) during routing.
- Plugs: a plug device may contain several devices (e.g. male and female pin definitions with same DT); each plug definition needs its own topology function; pins live in the plug definition's connection point pattern.
**Acceptance:** Placing a terminal strip twice in one network is refused; in two networks it gets two partial patterns.

### CAB-044 Inserting topology functions `[core]`
**Shall:** Seized Schematic shall offer several ways to create topology functions.
**Details:**
- From a navigator: multi-line function is mapped by function definition to a topology function and placed.
- Directly from the insert center: unspecific functions that later must be assigned to multi-line functions (e.g. "Assign" command in the device navigator).
- With devices: create devices in the topology navigator and place them, or drop devices onto topology pages from the insert center; if the device has a macro with representation type Topology, the topology functions are created from it.
- Unplaced devices can be handled in the topology navigator.
**Acceptance:** Dragging a multi-line contactor from the device navigator onto a topology page creates a topology function with the matching symbol.

### CAB-045 Routing connections: concept, rules and properties `[core]`
**Shall:** Seized Schematic shall generate and maintain routing connections with route and length data.
**Details:**
- Two steps: (1) routing connections are generated from highlighted multi-line connections; (2) all routing connections in the selection are routed in the network. Both source and target need topology functions.
- A routing connection has all multi-line connection properties plus routing track data. If no track is found a non-routed routing connection is created (direct path, even diagonal; thin orange line by default).
- Routing connections are copied when their targets are selected; deleted when both targets are deleted. Routed ones are drawn pink by default.
- Single-line cables can also produce routing connections (flagged as generated from single-line); single-line individual connections cannot be routed. Multi-line representation takes precedence: when both exist multi-line is used; adding multi-line to a single-line cable replaces the single-line routing connection.
- Protected routing: if set on any representation of a cable or any of its connections, the cable is skipped by routing; existing track and length remain. Useful for prefabricated cables, whose part length is transferred to the cable on part selection; deviations between cable length and part length can be found by a check run.
- Project settings (Routing connections > General): wire termination processing (dual sleeve use is ignored for topology), connection filter criteria (values later selectable on routing paths), global extra length; the "Route" tab is not evaluated for topology.
- Routing is limited to connections with one of these function definitions: conductor/wire, general connection, tube, pipe, non-electrical, optical fiber, process engineering.
- Properties written on connections: connection length (whole mm; sum of passed paths and points, pattern lengths from X/Y/Z position plus additional length, connection point lengths at both ends, and the global extra length), connection point length source/target (how far the connection must project beyond the last routing point), routing track (passed path DTs separated by semicolon; empty = non-routed, cleared when route removed), routing track specification (filled when the user edits the route manually; connection filters are then ignored for this connection and the specification wins even if a filter would forbid it), wire termination processing, connection dimension source/target (taken from the pattern).
- Additionally on cables: cable length (rounded to full mm), cable connection point length source/target, routing track, stripping length source/target (longest connector from device entry point plus pattern additional length).
**Acceptance:** Route a connection between two topology functions; its routing track lists passed path DTs separated by semicolons and its length is an integer in mm.

### CAB-046 Routing procedure and route command `[core]`
**Shall:** Seized Schematic shall route selected connections through the network on command and support two planning workflows.
**Details:**
- Selection can be pages or project in the page navigator, an area in the multi-line schematic, connections in the connection navigator, or objects in topology/device/other project data navigators. Multi-line connections and/or routing connections whose source and target have topology functions are routed.
- Missing function connection points on topology functions are created automatically.
- The most efficient (shortest) track is calculated; the routing connections are displayed and the properties listed in CAB-045 are written (connections and cables).
- Workflow A (from multi-line planning): define multi-line functions, cables and connections (cable connections must be uniquely identified); define the network on a topology page; place multi-line functions as topology functions; route.
- Workflow B (from topology planning): define the network; place topology functions (define their connection point patterns if no multi-line equivalent); define the cables (as topology functions via the topology navigator, or as multi-line functions via the New device command of the device navigator); generate routing connections in the "interconnect devices" dialog where predefined cables can be chosen; route.
- A topology navigator allows designing networks without graphics.
- Tip: selecting a routing path and choosing "Cables / connections" lists the objects passing through it.
**Acceptance:** Selecting a project and running Route yields routed connections with filled tracks for all eligible connections.

### CAB-047 Height differences and partial routing paths `[core]`
**Shall:** Seized Schematic shall support vertical connections between networks at different levels through partial routing paths.
**Details:**
- Partial routing paths (function definition "topology partial routing path") are routing paths in distributed representation connecting two routing points, on different pages (e.g. floors) or the same page, or simply continue a network onto another topology page without height difference.
- Exactly two with the same DT must exist: one main, one auxiliary; their data are synchronized.
- Properties: height difference (routing length with sign: + upwards, - downwards; only filled if a direction was given) and direction (none / upwards / downwards).
- Procedure: at the lower network insert the partial path on the routing point where the vertical segment starts (two dedicated symbols for up and down exist in the special symbol library), enter DT and routing length, direction Upwards, main function on. At the upper network insert the second on the connecting routing point with same DT, direction Downwards, routing length empty, main function off. Show the height difference in the display tab if the symbol does not do it already. Routing then passes via the vertical path; the path appears once in the routing track and its length counts in the total.
- Quick insertion: in the routing path command press backspace; the symbol selection is prefiltered to category "topology routing track" containing partial paths.
**Acceptance:** Route a cable between floors; its track includes the vertical path once and the total includes the height.

### CAB-048 Routing path type `[core]`
**Shall:** Seized Schematic shall record how routing paths physically carry cables (pipe, duct, platform...) and propagate this to routed objects.
**Details:**
- Routing path type is a selectable, multilingual list value on a routing path; one type per path; values entered once are selectable on other paths; available as list column and filter criterion in the topology navigator and in topology reports.
- Routed cables and connections get a read-only property listing the types of all passed paths, semicolon-separated in track order; displayable at the function in the editor, in cable and connection navigator lists, in cable reports and connection lists.
- Summarized parts lists can evaluate by path type (time and cost of laying).
**Acceptance:** A connection through a duct then a platform shows "duct;platform".

### CAB-049 Connection length determination and cable routing `[core]`
**Shall:** Seized Schematic shall compute connection and cable lengths from path lengths, connection point lengths and extra lengths.
**Details:**
- Connection length = total length of passed paths and routing points (manual or automatic) + connection point lengths of source and target + global extra length. Distribution of the global extra: half to the path/point total, a quarter to the source connection point length, a quarter to the target.
- Connection point length per end = length derived from the connection point pattern (sum of X, Y, Z position values, i.e. rectangular wiring, plus the Additional length of the pattern entry, or if that is 0 the part's default additional length; for local patterns the default is ignored) + the "connection point extra length" property on source/target function (for example distance from last routing point to the item).
- Cables: all connections of a cable are routed automatically once the first is. Then the paths used by most connections form the "joint path", stored on the cable as routing track; all connections are routed again with it as default. Cable length = joint path length + connection point lengths at source and target. The cable's connection point length at an end is the longest of its connections' pattern-derived lengths (entry point to connection point) plus the extra length on the function, plus a quarter of the global extra.
- Cables can only be routed if each connection is unambiguously identified (color/number and pair index must differ).
- Stripping length source/target: the highest per-connection value computed from pattern X+Y+Z plus additional length as above.
**Acceptance:** Path total 3000 mm, source pattern length 200 mm, target 150 mm, global extra 400 mm: connection length = 3000+200 (half of extra) + (200+100) + (150+100) = 3750 mm.

### CAB-050 Order length of routing path material `[ext]`
**Shall:** Seized Schematic shall compute order lengths of routing path materials and of routed parts for output in summarized parts lists.
**Details:**
- Total length of all routed connections/cables with the same part can be summed. Routing paths with a material part (duct, conduit, platform) allow computing required order length in meters or in units.
- Basis: delivery length (mm) held on mechanics-type parts of the product group "routing path (topology)", transferred to the part data on part/device selection and shown on the Parts tab of the routing path.
- Used length per path comes from the part reference property "subset / length", filled from the automatic routing length once a part is selected and synchronized both ways; a manual entry on the part reference becomes the manual routing length.
- Output: placeholder text with option "properties formatted/calculated" in the summarized parts list form; a part-reference property giving the project-unit total length adds up the lengths of every function (connections, paths, busbars...) that uses the same part (unit from the project cable settings; for connections it comes from the connection settings). Example formula: total length / delivery length * 1000 + 0.4999 (rounding reserve) gives units; 10.5 m of ducts with 2000 mm delivery length gives 12 m or 6 units.
**Acceptance:** 10.5 m total with a 2 m delivery length yields 6 units.

### CAB-051 Connection point patterns for routing `[core]`
**Shall:** Seized Schematic shall use connection point patterns to locate and size connection points of topology functions during routing.
**Details:**
- Source of connection points: function connection points of the topology function, or if no local ones exist the part data (assigned pattern or function templates). X/Y/Z position and additional length exist only in patterns, not in function templates. Without a pattern or points, points are generated from the multi-line functions during routing.
- Missing X/Y/Z values: routing at position (0,0,0); a larger addition for connection point length should be given then; stripping length cannot be computed (0).
- Local pattern: search is local only; undefined points do not exist and are created at (0,0,0) during routing.
- Pattern from part: if the point is defined on the part (connection point designation, plug designation, and for terminals level and internal/external index filled) those values are used; with zeros for positions, routing is at (0,0,0); not defined in the points tab: defaults of the pattern tab apply at (0,0,0). Only one additional length counts: the point's own, otherwise the pattern default.
- Without any pattern, targets can still be routed if suitable function connection points exist or can be generated: if exactly one suitable topology function exists, the point is created there; if several candidate functions have either none or both with a suitable point, the connection cannot be routed and the pattern must be edited manually.
**Acceptance:** A terminal with no coordinates routes at (0,0,0) and the cable stripping length shows 0.

### CAB-052 Connection splicers in topology `[ext]`
**Shall:** Seized Schematic shall route connections through connection splicers that have continuous connections.
**Details:**
- A splicer can be a topology function; with several splicers in one device only the main function has representation Topology and stands for the device.
- Without continuous connections: handled like normal devices; connections ending there are routed directly source to target.
- With continuous connections: each connection stores which splicers it passes. To pass, the splicer position must be defined via a routing point: place the splicer near a routing point on the track (an automatic zero-length path is created) or connect it by a manual path.
- Routing algorithm: determine track, inspect routing points on the track for directly attached splicers (single automatic or manual path), write their DTs in sorted order source to target into "connection splicers passed through (sorted)", then route again passing through those. Missing splicers (not a topology function or off the track) cause a message; user must move the splicer or change the route.
- Connection properties: splicers exist (filterable), splicers passed through (semicolon-separated, sorted alphanumerically), passed through sorted (indexed from source to target), distance between splicer and source (indexed).
**Acceptance:** A connection with two splicers lists them in source-to-target order and reports distances.

### CAB-053 Inserting routing points and routing paths `[core]`
**Shall:** Seized Schematic shall provide interactive commands to place routing points and routing paths on topology pages.
**Details:**
- Routing point: command, click to place, property dialog (if the user setting "while inserting routing points and routing paths" is on), data on the Routing point tab, structure routing point by choosing the function definition (adds Connected structures tab), repeat placing until cancelled. Navigator command "generate routing point" creates unplaced ones.
- Routing path: command; hovering over a topology function, routing point or interruption point highlights it; click highlighted object or free space to start; click further points; end by clicking an object; "complete routing path" command or spacebar ends freely. Property dialog on completion. Navigator command "generate routing path" creates unplaced ones.
**Acceptance:** Draw a path from a routing point to a topology function; both ends snap to the objects.

### CAB-054 Connection filters for routing paths `[core]`
**Shall:** Seized Schematic shall let routing paths restrict which connections may pass through them.
**Details:**
- Project setting (routing connections > general > connection filter tab): choose a connection property as criterion (e.g. connection color/number) and list up to 100 free-text values (e.g. Blue, Red). Values are purely textual and must also be present on connections.
- On a routing path: property "connection filter" opens a dialog listing the project values with a general Active switch and per-value active switches; selected values appear in the property; only matching connections are routed through that path afterwards. Multiple paths can be edited at once.
- A manual routing track specification overrides filters (CAB-056).
**Acceptance:** A path allowing only "Blue" is bypassed by a red wire unless that wire has a manual track specification.

### CAB-055 Routing between identification structures `[ext]`
**Shall:** Seized Schematic shall route connections between different identification structures via structure routing points that generate topology functions and paths.
**Details:**
- Precondition: two structure routing points connected by a path (placed or not); multi-line or single-line functions exist and are connected.
- Automatic: mark both structure routing points; command "generate functions automatically" creates unplaced topology functions from functions matching each point's identification structure, connected with unplaced paths to the point; then Route generates unplaced routing connections between the functions of structure 1 and structure 2.
- Manual: for each structure routing point, dialog "generate functions manually" (CAB-063): choose functions and move them to the connected list; OK creates unplaced topology functions + unplaced paths; reopening shows and allows change of generated functions (also automatic ones).
- Placing: place the structure routing points and path on a topology page, then place unplaced topology functions (place > topology: attached to cursor, placed consecutively) or place > automatic, which connects them consecutively to the structure routing point.
- More than two structures require further structure routing points. The Connected structures filter limits generation (CAB-061).
**Acceptance:** Two enclosures with different location designations get unplaced routing connections after the automatic procedure.

### CAB-056 Changing a route `[core]`
**Shall:** Seized Schematic shall let users reroute connections interactively between routing paths.
**Details:**
- Routed connections can be moved to another path; non-routed ones can be placed on a path to become routed.
- Drag the center snap point of a path (or the unrouted orange line) onto another path; a connection list opens (those routed through the source path preselected) with a "change route" check box per row; OK reroutes selected connections and fills routing track specification with the new path.
- Manual rerouting disables connection filter consideration for that connection. To restore: delete the specification value or drag the connection away from the path.
**Acceptance:** Drag one of three connections to another path; only it is rerouted and its specification is filled.

### CAB-057 Fill capacity `[ext]`
**Shall:** Seized Schematic shall estimate the fill ratio of manual routing paths.
**Details:**
- Preconditions: routing path cross-section with unit entered on paths; routed objects have parts with outside diameter; connections/cables routed.
- Command calculates project-wide and writes the fill capacity (percent) property of manual paths; removes the property where no cross-section is given. Display via property arrangement.
- Intended for steering routes away from over-allocated paths.
**Acceptance:** A path with cross-section 1000 mm2 and routed cables totalling 400 mm2 shows 40 percent.

### CAB-058 Topology navigator `[core]`
**Shall:** Seized Schematic shall provide a topology navigator for managing networks.
**Details:**
- Tree and list: routing paths, routing points and targets (only topology functions, not whole devices) with the full identifier structure; icons distinguish device (target main function with Topology representation), routing point, routing path, topology auxiliary function. List can show further properties.
- Predefined filters to show paths, points or targets separately; standard filter/quick input features.
- Commands: generate routing point (properties dialog), generate routing path, generate target (function definition choice creates a topology function), new device (part selection), delete (placed functions are removed from the editor, connections may change), place (shift individual functions, backspace place-device dialog), assign, route, go-to variants, insert into search results, list with preselection, select in tree, edit in table, properties, properties (global).
**Acceptance:** Using the path-only filter shows only routing paths.

### CAB-059 Routing path / routing point properties tab `[core]`
**Shall:** Seized Schematic shall provide a tab for routing path and routing point data.
**Details:**
- Fields: Displayed DT (auto-suggest if auto-numbering), Full DT (structure editor), Technical characteristics, Function text (with automatic and common variants as in CAB-030), Routing length (empty = computed from scale and graphic length), Function definition (selection; for points picks simple vs structure routing point; synchronized with symbol/function data), Main function (cross-reference capable; off = auxiliary function, Parts tab hidden; cleared automatically when DT already has a main function), property group incl. "suppress in device tag list".
**Acceptance:** Clearing the main function flag hides the Parts tab.

### CAB-060 Connection point pattern tab (topology) `[core]`
**Shall:** Seized Schematic shall provide a tab to view and edit the connection point pattern of a topology function.
**Details:**
- Scheme selection (column configuration scheme controlling visible columns and order).
- "Local connection point pattern": on = pattern copied from the part (pattern or function templates) and stored on the function, editable, preserved in part synchronization; off = part data read-only, only identifying fields editable (connection point designation, plug designation, bus interface name, and for terminals level and internal/external index); identical identifying values mean the same point.
- Columns: row, status (unchanged from part / defined on part but not on function / defined on function but not on part, the last two arising when identifying fields are changed or points added), connection point designation, plug designation, bus interface name, level, internal/external index, X/Y/Z position, routing direction (automatic, up, down, left, right), X/Y/Z vector, additional length, connection category (e.g. screw, spring-cage), connection dimension (bolt diameter, thread such as M3 or G1/8, etc.), min/max cross-section, max number of connections, dual sleeve prescribed, min/max AWG.
- Direction, min/max cross-section and dual sleeve are not used by topology routing.
- Command "update connection point pattern": read the part pattern and generate points from multi-line functions; matching points are merged into one row, otherwise two rows.
**Acceptance:** Changing the plug designation of a part-derived row yields two rows with differing status icons.

### CAB-061 Connected structures tab `[ext]`
**Shall:** Seized Schematic shall store a filter on structure routing points for automatic topology function generation.
**Details:**
- Table of criteria with Active, Negated, Criterion (property), Operator, Value; rows AND-combined. The filter applies to the structure routing point and those connected to it, restricting which multi-line/single-line functions of the matching identification structure get topology functions.
- Example: three structure routing points for =A1+O1-U1, =A1+O2-U2, =A1+O3-U3; filter location designation = O2 on the first yields routing connections only between U1 and U2.
**Acceptance:** With the example filter no routing connections involve =A1+O3-U3.

### CAB-062 Cables / connections dialog for a routing path `[core]`
**Shall:** Seized Schematic shall list the cables and connections passing through a selected routing path.
**Details:**
- Table with DT, source, target and routing track information; a cable whose connections all pass is listed once by cable DT.
- Commands: Edit (opens Edit cable; only for cables), Properties, Properties (global).
**Acceptance:** A complete cable appears as one row.

### CAB-063 Generate topology functions dialog `[ext]`
**Shall:** Seized Schematic shall let users choose which main functions become topology functions at a structure routing point.
**Details:**
- Area "main functions without topology": tree (by structure identifiers, entries without structure under "without structure identifier") and list (column configuration); filter, quick input; arrow buttons move selection (multi-select) to/from "connected topology functions", which shows functions to be created or already created.
- OK creates unplaced topology functions linked via unplaced paths to the structure routing point.
**Acceptance:** Moving three devices and confirming creates three unplaced topology functions linked to the point.

### CAB-070 Wire harness and cable unit management `[ext]`
**Shall:** Seized Schematic shall manage wire harnesses and cable units through definitions that carry data and parts.
**Details:**
- Wire harness definition identifies the harness and holds its data and parts; cable unit definition does the same for cable units. A harness is identified by DT plus wire harness name, a cable unit by DT plus cable unit name.
- Editing: property dialog (primary data in top fields of first tab) and the wire harness navigator.
- Assignment of functions and connections to a harness/unit via the properties "wire harness name" / "cable unit name" (table editing for quick mass change; usable as filter criteria and list columns in navigators).
- Parts: first line of the Parts tab = assembly part (optional; may or may not exist in parts management); further lines (max 999) for parts without corresponding functions. Parts may also be stored only on components (connections, cables, pins...).
- Reports: harness/unit parts can appear in bill of materials and parts reports; part settings "wire harness assembly parts" (first line) and "wire harness component parts" (parts of main functions with a harness/unit name and further lines 2-1000) are AND-combined with other part settings (e.g. outputting a cable of a harness requires both the harness component option and the cable part option). Equivalent options exist for manufacturing data export/labeling.
**Acceptance:** A cable with a harness name and both options active appears in the parts list.

### CAB-071 Insert wire harness / cable unit definitions `[ext]`
**Shall:** Seized Schematic shall allow defining harness and cable unit definitions as schematic symbols or predefining them in navigators.
**Details:**
- Insert via insert center by searching the corresponding symbols; enter data in the Wire harness or Cable unit tab.
- Predefinition in the wire harness or device navigator, placement later; definitions must be placed in order to be copied.
**Acceptance:** Place a harness definition symbol; it appears in the navigator.

### CAB-072 Wire harness data import `[ext]`
**Shall:** Seized Schematic shall import wire harness and cable unit data from an external harness design tool's exchange file with synchronization.
**Details:**
- Import synchronizes with existing functions/connections; items only in the project may be deleted; non-existing data are imported as unplaced functions and connections; cable units in the file are included.
- Flow: choose import command and file, review in the synchronization dialog, set an action per row, confirm.
- Active filters in the dialog do not limit the import; the entire file is imported per set actions (deactivate filters first and check actions).
**Acceptance:** Importing a file with new connections creates them unplaced.

### CAB-073 Synchronize wire harness data dialog `[ext]`
**Shall:** Seized Schematic shall show source versus project harness data and let users set an action per item.
**Details:**
- Tabs Functions and Connections; table with left side from source and right side from project; column headers are project properties; fixed columns Row, Status, Action. Optional: wire harness name, full DT, marked for deletion; configurable.
- Status/actions: New (import or none), Identical (none), Changed (change or none; also delete if marked for deletion; changed fields dark gray with tooltip showing project value), Invalid (none; e.g. source or target missing), and deleted-in-source items.
- Filter drop-down plus status filter (all, changed, deleted, identical, new); option to display only relevant columns (full DT, status, action, changed columns).
**Acceptance:** A connection with missing target is shown Invalid with only action none.

### CAB-074 Wire harness data export `[ext]`
**Shall:** Seized Schematic shall export selected harness and cable unit data to an exchange file.
**Details:**
- Select definitions in editor or navigator; export command opens dialog showing sources, file name entry; if the file exists ask to supplement or overwrite. Cable units are included.
- Option "apply to entire project" exports all project data (not only harness data) and leaves the source field empty.
**Acceptance:** Exporting into an existing file prompts for supplement versus overwrite.

### CAB-075 Wire harness navigator and property tabs `[ext]`
**Shall:** Seized Schematic shall provide a navigator and property tabs for harnesses and cable units.
**Details:**
- Navigator tree: project (if several open) > harnesses and cable units > first part and components subdivided by function definition categories; extra parts under "other wire harness components"; cable connections show source and target separated by an arrow; accessory/part-source/part-target levels where part allocation says accessory. List view configurable. Filter/quick input as common.
- Commands: New (harness or unit definition), Delete (with prompt; placement removed), Rename (tree only; changes name of harness/unit and of its components), Place, revision marker edit/delete, go-to variants, insert into search results, list with preselection, select in tree, edit in table, properties, properties (global).
- Tab Wire harness: wire harness name (drop-down of previous values), Displayed DT, Full DT, technical characteristics, function text (+automatic/common), engraving text (history list), mounting site (descriptive, history list), main function flag, property group.
- Tab Cable unit: same fields with cable unit name.
**Acceptance:** Renaming a harness in the tree updates the harness name of all its components.
