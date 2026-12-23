# Terminals and Plugs

## Overview
This area covers the engineering objects that realise detachable or screw-type wiring interfaces: terminals (grouped into terminal strips) and plugs (grouped pins, including couplings and receptacles). It defines how they are created, identified, ordered, numbered, jumpered, shown in a distributed manner, assigned parts and accessories, and how their data feed terminal and plug reports. Both object families are "functions" that share a device tag (DT), function definitions, connection point logic, parts management and the navigator/property-dialog infrastructure of Seized Schematic. The terminal strip and plug editors are table-driven tools that write their changes back to the schematic.

## Concepts and data model

### Terminal-side entities
| Entity | Description |
|---|---|
| Terminal strip | Identified by a DT. May exist with or without a terminal strip definition ("non-default strip" when no definition exists; it appears in reports but carries no strip properties). |
| Terminal strip definition | A main-function-like object carrying strip-level data (forms, mounting site, output suppression flags, parts, optional legacy function templates). Can be placed or unplaced; must be placed before it can be copied. |
| Terminal | A function with a function definition of terminal kind. Attributes: DT, terminal designation (stored in the terminal/pin designation property), description, connection point designations and descriptions, level (integer >= 0), main-terminal flag, distributed-terminal flag, terminal category, "allow same designations" flag, device position, sort code, saddle jumper option, manual saddle jumper strings (IDs 20350 internal / 20351 external), switching jumper (internal/external), switching lock, terminal opened, distributed terminal index, labeling type, connected PLC address (automatic and manual), up to 50 part references. |
| Terminal connection point | Has a type (conductor/wire, saddle jumper, jumper, direct connection point, ...), an internal/external side, potential type (-, +, L, M, N, Undefined, PE, PEN, SH), number of targets, "transfer potential to" list, cable-connection flag and form position (A-D). |
| Terminal device / independent area | A group of terminals with an identical device position (e.g. a multi-level terminal). Exactly one main terminal per device when main terminals are used. |
| Jumper | A special connection. Five types exist: saddle jumper, wire jumper, switching jumper, insertable jumper, and a generic jumper. Also "internal jumper" (inside a terminal function) and "direct connection". |
| Accessory | Part attached to a terminal or strip. Alignable accessories appear as own rows in the strip order; non-alignable ones are plain attached parts. |

### Plug-side entities
| Entity | Description |
|---|---|
| Plug | Identified by a DT; combination of pins. Covers plugs, couplings and receptacles under one concept. |
| Plug definition | Strip-like main function for a plug. A device may have at most three plug definitions: male-and-female combined, male-only, female-only. Each part (catalog component) may contain only one plug definition. |
| Pin | A function that is a male pin, female pin, or a combined male/female pin. Attributes: DT, pin designation (same designation property as terminals), description, connection point designations/descriptions, assignment to male/female pin end (Automatic / Male pin end / Female pin end), saddle jumper option, sort code, parts. |

### Shared rules
- Each terminal/pin may appear only once per representation type; inconsistent states are permitted but reported by the check run.
- Limits: 50 part references per terminal / strip definition / pin position (one is taken by the main part, so 49 accessory parts); 32 wiring plus jumper targets per terminal.
- Terminals and strips may exist independently of each other; entering a new DT on a terminal creates a strip without a definition, entering an existing DT assigns the terminal to that strip.
- Order inside a strip is defined by device position, then sort code, then terminal designation as tie-breaker.
- Navigators (terminal strips, plugs), the edit dialogs and the property dialog all read and write the same underlying properties; edits in tables are written back to the schematic.

## Requirements

### TRM-001 Terminal capability overview and limits `[core]`
**Shall:** Seized Schematic shall let users create and manage terminals and terminal strips with function-definition-driven defaults, within defined capacity limits.
**Details:**
- Terminals and strips can be created from a selection of function definitions covering common terminal types, each producing default properties.
- Terminals can exist without a strip and strips without terminals.
- Terminals are either main terminals or auxiliary terminals so that multi-function terminals (several separate terminals in one housing) can be represented.
- Up to 50 part references per terminal and per strip definition.
- Each terminal manages up to 32 wiring and jumper targets.
- Potential types can be set per terminal (per connection point).
- Multi-level terminals with configurable level count are supported.
- Terminal connections can be shown distributed (distributed terminals).
- Terminal strips can be imported and exported (interchange format is defined in the data exchange area).
- Sorting, numbering with schemes, and jumpering (automatic or manual) are available.
**Acceptance:** Create a terminal with 33 targets; the 33rd is rejected or flagged. Assign 51 parts to a terminal; the 51st is rejected.

### TRM-002 Terminal strip definition and strip-level report settings `[core]`
**Shall:** Seized Schematic shall manage a terminal strip through a terminal strip definition that identifies the strip and holds its data, forms and part information.
**Details:**
- A strip definition can be placed on a page or kept as an unplaced function; placement is required to copy it.
- The strip DT is renumbered with the generic device-tag numbering, not the terminal numbering.
- A report form can be set per strip for terminal diagrams and terminal connection diagrams; it overrides the form from the report settings. Individual strips can be excluded from terminal plans.
- Strip structure can be held by parts on main terminals (recommended) or by a legacy device definition stored in the strip definition (see TRM-006).
**Acceptance:** Set a strip form on the definition and generate a terminal diagram; the strip uses that form regardless of report settings.

### TRM-003 Terminal management properties `[core]`
**Shall:** Seized Schematic shall support per-terminal identification and classification properties.
**Details:**
- A terminal occurs at most once per representation type.
- The function definition predefines maximum number of targets, possible number of saddle jumpers, potential type and potential transfer; each can be overridden individually in the terminal's connection point logic.
- Terminal category characterises the terminal (feed-through, isolating, switching, diode, ...); it is available to reports for selecting terminal graphics.
- The terminal designation identifies the terminal within the strip and may be displayed rotated (per the ISO 81714-2 convention) when the project setting "Display rotated connection point designation" is on; pin designations and general connection point designations rotate with it.
- A part may only be entered at a main terminal; it is output in reports such as the parts list.
- "External" terminals (not in this project's schematics) may be managed and their cross-references specified and shown.
- "Allow same designations" suppresses duplicate-designation messages (typical for PE/PEN); it should not be used when the terminal is placed in several representation types because global editing becomes ambiguous.
**Acceptance:** Two terminals with identical designation yield a check message unless "Allow same designations" is set on them.

### TRM-004 Device position and sort code `[core]`
**Shall:** Seized Schematic shall order terminals by device position and sort code and assign these automatically when necessary.
**Details:**
- All terminals of one terminal device share the same device position; it fixes the device's position in the strip and the order of individual terminals within the strip.
- The sort code orders terminals within a device; it matters only among terminals of equal device position.
- Both are assigned automatically only when needed, namely when a terminal with a device position or sort code already exists in the strip, so that new terminals go to the end and existing devices/order are unchanged. Both can also be typed manually.
- Triggers for automatic assignment: editing in the Edit terminal strip dialog, sorting, generating terminals and multi-level terminals, inserting a device (always assigns a device position), copy/paste with online numbering, macro insertion, opening projects created by version 2.4 or older.
- Terminal devices are preserved on copy/paste; copying single terminals of different multi-level terminals does not merge them.
- Resulting strip order: by device position, then sort code, then (if sort code equal or empty) terminal designation.
**Acceptance:** In a strip with sorted terminals, paste a terminal; it lands at the end with new device position and existing order unchanged.

### TRM-005 Main terminals and independent areas `[core]`
**Shall:** Seized Schematic shall support main terminals that split a strip into independent areas, each with its own part and function templates.
**Details:**
- The strip definition acts as main function; terminals are main or auxiliary. A main terminal behaves like a main function: its function templates are shown in the strip navigator and device selection is possible.
- Inserted terminals are main terminals by default (each forms its own area). The Main terminal checkbox converts a terminal to auxiliary.
- An area runs from a main terminal (inclusive) up to the next main terminal (same device position scope). Terminals before the first main terminal form the first area, defined by the strip definition; with no main terminals the whole strip is one area defined by the strip definition; with no strip definition that first area has no function templates.
- Example: terminals 1-7 with main terminals 3 and 6 give areas {definition,1,2}, {3,4,5}, {6,7}.
- Property "Do not use main terminals": strip is not divided; defined only by the strip definition; main terminals behave as auxiliary; part function templates on terminals are not used for structure, but parts are still reported; free function templates are reused on copy/paste.
- Recommendation (to be reflected in warnings/help): build a strip entirely from main-terminal areas or entirely from the strip definition; mixing is allowed but unclear.
- For 3D panel layout use, parts must be on main terminals, since only devices with a part are shown there; this is also a precondition for interfaces to external terminal configuration programs.
- Device selection assigns function templates only inside one independent area and keeps multi-level terminals intact.
**Acceptance:** Strip with main terminals at 3 and 6: device selection on terminal 3 only consumes templates for terminals 3-5.

### TRM-006 Function template assignment and legacy strip structure `[core]`
**Shall:** Seized Schematic shall overlay a part's function templates onto terminal functions within an area, and support a legacy strip structure via function templates on the strip definition.
**Details:**
- With the strip definition holding a part with templates and "Do not use main terminals" active: templates dictate terminal order; device position and sort code only set the order in which terminals are matched to templates. Without templates the terminals alone determine order.
- With a part on a main terminal: its templates are overlaid by that terminal and its auxiliary terminals (those with the same device position), regardless of whether a free template exists at the main terminal. Within the area, sort code defines the match order.
- Assignment never crosses area boundaries.
- Legacy structure (compatibility only): allowed only if the strip has no main terminals or "Do not use main terminals" is set. The strip then forms one area; the strip's device definition (list of function templates stored in the definition) fixes its structure and cannot be changed by deleting terminals; it can only be removed by deleting templates or the definition. Templates are keyed by terminal designation (optional), function definition and level; a template without designation fits any designation. A deleted placed terminal remains in the strip and can be placed again. The structure can be transferred by copy or macro.
- Function templates can be generated from selected terminals lacking them (status icon changes) and deleted from terminals having them, in the Edit terminal strip dialog; precondition: only auxiliary terminals, or "Do not use main terminals" active.
**Acceptance:** Generate templates from three terminals, delete one terminal in the schematic; it remains listed in the strip and can be placed again.

### TRM-007 Multi-level terminals `[core]`
**Shall:** Seized Schematic shall model multi-level terminals as consecutive terminals with level numbers in one independent area.
**Details:**
- Each terminal carries a level (0 = simple terminal; >0 = level, 1 = lowest in the housing). Levels may be ascending or descending in strip order.
- Terminals form a multi-level terminal if they share DT, directly follow each other in sort order, have strictly increasing or decreasing levels and share the device position. A multi-level terminal never straddles two areas; it has exactly one main terminal and all its other members are auxiliary.
- Levels may mix functions; saddle-jumper connection points can exist on every level, on a subset, or be absent (single-point levels). Potential type is settable per level. They are drawn with normal terminal symbols.
- Main terminal may be the lowest- or highest-level one and holds the parts. If the highest level is main, the template order is reversed automatically during part selection (no separate variant needed): main at level 1 gives ascending templates; main at level > 1 gives descending templates.
- A multi-level terminal with part number and multiple templates is an independent device, can be inserted as a device and device-selected. The main terminal should map to the first template; otherwise the check run reports it.
- Manual definition: set Level, set the same device position on all members, use sort code for in-device order, clear Main terminal on secondary terminals.
- Program-assisted definition in the Edit terminal strip dialog: "Generate multi-level terminal" merges all selected terminals into one; "Generate multi-level terminals" asks a level count N and builds as many N-level terminals as possible from the selection (8 selected, N=3 gives two 3-level terminals, two left alone). Levels are assigned descending where not already filled; highest level becomes main, others auxiliary. If the main terminal was already main and has a part, its templates are overlaid and levels follow the templates. Also available from the graphical editor/navigator via an Extras command where the graphically first terminal becomes main. "Do not use main terminals" must be off.
- "Disconnect multi-level terminals" removes selected terminals from the group; required before moving a single level elsewhere; blocked while alignable accessories are docked until those are disconnected.
**Acceptance:** Select 8 terminals, run multi-level generation with 3 levels: 2 three-level terminals and 2 loose terminals result.

### TRM-008 Multi-level terminal numbering rules `[core]`
**Shall:** Seized Schematic shall control designation reuse within a multi-level terminal.
**Details:**
- Strip property "Allow same designations within multi-level terminals": on = levels may share a designation; off = designation unique per level.
- It only affects numbering with the "Numeric" scheme (not "Device definition" or "Initiators"). When on, all terminals of the multi-level terminal get the same number; with page-based sequence the graphically first terminal decides.
- When only part of the strip is selected, only fully selected multi-level terminals are numbered this way; partially selected ones receive the designation of their first terminal (navigator order).
- "Keep alphabetical elements" (numbering dialog) has priority over this property. Example: levels 3, 4+, 5- with both enabled become 1, 1+, 1-.
**Acceptance:** Numbering the example above yields 1, 1+, 1-.

### TRM-009 Potential terminals `[core]`
**Shall:** Seized Schematic shall support potential terminals that distribute one potential over many connection points.
**Details:**
- A potential terminal is one terminal function/template with n connection points (use 3 to 8 with dedicated symbols) and level 0; the internal levels are not planned.
- Connection point designations (a, b, c, ...) are mandatory so reports can show the exact connection point of a target.
- In a terminal diagram, column A shows terminal designations centred, external connection points left and internal right with their designations; column B shows saddle jumpers.
**Acceptance:** Three 4-point potential terminals on strip -X1 output rows with connection point designations a-d in the diagram.

### TRM-010 Terminal accessories `[core]`
**Shall:** Seized Schematic shall distinguish alignable and non-alignable accessories on terminals and strips.
**Details:**
- Non-alignable: attached parts without own strip position (examples: covers, terminal labels, cross-connectors, switching jumpers and locks, attachment nuts, partitions, other labels, plug housings/accessories, test accessories). Entered as a part on the terminal or strip definition; not shown in terminal reports or the strip editor rows; shown only in the "Preview accessories" column. Classification is by product subgroup in parts management with the part's "Alignable" flag cleared.
- Alignable: positioned before/after terminals in the strip. Entered on the relevant main terminal (or the strip definition when main terminals are unused). Eligible product subgroups (sixteen): tools, other labels, partition, mounting rail, rails, undefined, general, terminator, end clamp, cover, strip label, terminal label, cross-connector, plug housing, plug accessories, test accessories; the part's "Alignable" flag must be set.
- Reports with "Display alignable accessories" produce extra lines for them (and do not repeat them in the terminal line); this does not apply to product-subgroup-specific placeholder texts, where accessories are always included.
- Max 49 accessory parts per terminal/strip definition (50 minus main part).
- Legacy parts database conversion: the Alignable flag is set automatically for terminal-group parts in the subgroups terminal, strip label, rails, mounting rail, partition, end clamp, terminator, cover, other labels, tools, plug accessories and test accessories (i.e. the same list minus general, undefined, terminal label, cross-connector, plug housing).
**Acceptance:** A part with Alignable cleared shows in Preview accessories only; with it set it gets its own row.

### TRM-011 Jumper types and defaults `[core]`
**Shall:** Seized Schematic shall support five jumper types as connections with special properties and apply type defaults.
**Details:**
- Five types exist: saddle jumper, wire jumper, switching jumper, insertable jumper, and a generic jumper. Wire jumpers span distant terminals; saddle jumpers are screw-in metal bridges for adjacent terminals (duct in the middle); insertable jumpers are comb-like elements on connection points; saddle/insertable jumpers can skip a few terminals.
- The connection's function definition decides the jumper type and wins over terminal-level settings.
- Default when two neighbouring terminals of one strip are drawn connected: saddle jumper (if both are saddle-jumper capable and not PE/PEN); non-neighbouring terminals of the same strip: wire jumper.
- Terminal field "Saddle jumper": Automatic (default for newly placed terminals), Automatic start of jumper (no jumper to the preceding terminal), Automatic end of jumper (no jumper to the following terminal), No automatic jumper (none either side).
- Capability is visible in connection point logic (extra function connection points of type "Saddle jumper"; count in "Number of saddle jumpers") and in the Edit terminal strip dialog (dot symbol in saddle-jumper columns).
- A drawn connection can have its type changed via its connection definition point (e.g. wire to insertable).
- Workflows to be supported: set connection function definition per connection (insertable/wire); set terminals to "No automatic jumper" to get a wire jumper chain shown in the Jumpers (internal) column; set to "Automatic" for saddle jumpers shown in the Saddle jumpers (internal) column.
**Acceptance:** Three adjacent saddle-capable terminals drawn connected produce a saddle jumper spanning all three in the strip editor; with "No automatic jumper" a wire jumper results.

### TRM-012 Automatic and manual saddle jumpers `[core]`
**Shall:** Seized Schematic shall generate automatic saddle jumpers and allow manual saddle jumpers stored on the jumper-start terminal.
**Details:**
- Automatic: directly neighbouring saddle-capable non-PE/PEN terminals with the same function definition (generic "terminal, general" may jumper with any), matching level for multi-level terminals, no alignable accessory between them, and at least one connection point with a non-zero number of saddle jumpers.
- Manual: can span non-neighbours; no drawn connection required (allows skipping terminals that must stay unconnected). Created separately for internal and external saddle-jumper connection points via buttons in the Edit terminal strip dialog (active only if selected terminals have that option). Existing manual jumpers inside the selection are merged into one continuous jumper where possible and extra nodes added.
- Storage: on the start terminal in properties Manual saddle jumpers (internal) / (external) as `step/levelstep;step/levelstep`, step = terminal increment to next jumpered terminal, levelstep = level increment. Example: X1:1,X1:3,X1:5 gives `2/0;2/0` on X1:1. A multi-level terminal counts as one device: jumper from X1:2 (level 2) to X1:5 (level 0) over a 3-level terminal gives `2/-2`.
- Because stored on the terminal, manual jumpers are device-oriented: length stays when other terminals are edited, but inserting a terminal between redirects the target. If no partner is found the jumper shows as defective with an open end in the dialog for repair or deletion.
- Delete buttons remove manual jumpers (internal/external) between selected terminals.
- Display: automatic red, manual black.
- User setting "Delete manual saddle jumpers during copying" clears this information on copy/paste in the graphical editor.
- Pin variant: pins offer the options none, manual jumper start, manual jumper end, manual jumper center.
**Acceptance:** Create a manual jumper between X1:1 and X1:5 skipping unconnected terminals; stored string appears on X1:1; inserting a terminal between changes the spanned target without changing the string.

### TRM-013 Saddle jumper slots `[core]`
**Shall:** Seized Schematic shall manage up to five saddle jumper slots on saddle jumper connections.
**Details:**
- Property Saddle jumper slot on connections and connection definition points, only meaningful for saddle-jumper connections. Values: Automatic (default) or slots 1-5.
- Automatic: only two slots are used (internal and external side of the connection point), chosen from the connection point's internal/external setting. An explicit slot number overrides internal/external.
- Slot shown in the strip editor (slot 1 under Saddle jumpers (internal), slot 2 under (external), slots 3-5 in own columns, without the capability dot) and available to reports and external editing.
**Acceptance:** Assign slot 4 to a saddle jumper; it appears in the "Saddle jumper slot 4" column.

### TRM-014 Switching jumpers and isolating terminals `[core]`
**Shall:** Seized Schematic shall model switchable jumpers and isolating terminal state.
**Details:**
- Switching jumper links a terminal to the next one with states Open/Closed, defined independently for external and internal sides (properties Switching jumper (external)/(internal)). Uses saddle jumper connection points when present, else the terminal connection points; external jumpers use only external points, internal only internal.
- Closed affects logic (connections, potentials) and generates a switching jumper connection to the next terminal; Open has no logical effect, it only records state.
- Isolating terminal: state from Switching lock (terminal is locked/not switchable) and Terminal opened (if set, the internal/external link is cut so potential transfer inside is interrupted). May be shown in the schematic via those properties or block properties. For distributed terminals the project setting "Connect associated distributed terminals automatically" must be on for potential transfer detection.
- Workflow: set property to Closed on terminal 1 and 2 to get switching jumpers 1->2 and 2->3; the strip editor column shows state.
**Acceptance:** Set Terminal opened on an isolating terminal; the potential of the external side no longer propagates to the internal side.

### TRM-015 Rules for automatic jumper creation `[core]`
**Shall:** Seized Schematic shall apply fixed rules when updating connections to decide the jumper kind between terminals.
**Details:**
- Saddle jumper only between terminals meeting TRM-012 automatic conditions.
- Connection between terminals where at least one does not allow saddle jumpers: wire jumper if they are general terminals or a general and a PE/PEN terminal.
- Between two PE/PEN terminals: always a direct connection, no targets, saddle option irrelevant.
- Terminals with "Direct connection" points connected to each other generate direct connections, shown in strip editor saddle columns as rectangles (saddle jumpers are circles); same in reports.
**Acceptance:** Two PE terminals drawn connected give a direct connection with no targets.

### TRM-016 Connection point-specific terminal reports `[core]`
**Shall:** Seized Schematic shall output terminal data either per connection point pair or per target in terminal diagrams and terminal connection diagrams.
**Details:**
- Placeholder elements: Terminal connection point internal / external.
- Form property "Connection point-specific output" on: one line per external/internal connection point pair; terminals with more than two points spread over several rows; points without targets are omitted. Side (internal/external) comes from the connection point logic; by default targets below the terminal in the path are external and above are internal (e.g. 4 points: 1 internal, 3 external). Unconnected terminal connection points are also output. Jumpers between internal and external points are not reported as jumpers.
- Off: target-specific; for each internal/external target the connected terminal connection point can be output via the placeholders. Internal-external jumpers are still not evaluated as jumpers when a form uses placeholders Target via connection point, Connection via connection point, or Connection/cable via connection point.
- Saddle jumpers in point-specific reports: only non-saddle connection points are listed and their saddle jumpers shown with them; so saddle jumpers appear only if at least one non-saddle point exists on the same side; internal-to-external saddle jumpers are not listed. Manual saddle jumpers are placed between the final connection point and the one before it. Therefore if all non-saddle points are external, saddle points must be external; if all internal, internal; if mixed, either. Target-specific reports list all saddle jumpers.
- Direct connection points (type "Direct connection point") are evaluated like normal points with designations output; exception: function definitions with rail contacts (e.g. PE terminal with rail contact) do not output them.
- An "External targets" view toggle in the graphical editor shows small arrows at external targets.
**Acceptance:** With connection point-specific output on, a terminal whose connection points 1-2 carry targets and 3-4 are unconnected terminal points yields rows only for the occupied pair and the unconnected points per the rules above; internal-external jumpers are not listed as jumpers.

### TRM-017 Distributed terminals concept `[core]`
**Shall:** Seized Schematic shall let one terminal function be represented by several distributed terminals placed where needed.
**Details:**
- Applies to potential and general terminals. Each distributed terminal shows 0..n of the function's connection points depending on which connection point designations it holds.
- Targets are analysed only on connection points that have a designation; those linked by saddle jumpers, internal jumpers or direct connections need none.
- Distributed terminals form one terminal function if they share function definition, identifying DT, terminal designation and level number; they all overlay the same function template. Connection point designations in the function must be alphanumerically ascending.
- Distributed terminal index property disambiguates identical terminal designations (e.g. within a signal); equal index = same function; entered manually or assigned by optimization.
- The Edit terminal strip dialog merges associated distributed terminals into one row; navigators mark them with a special icon.
- Copy/paste does not reuse free function templates; they are numbered per online numbering settings.
- Global editing: data of one terminal function is combined (per level for multi-level); on conflicts the value from the distributed terminal with the smallest connection point designation wins; terminals are first merged per representation type, then across representation types in global-editing order. If connection point designations/descriptions change in global editing they are written back to all distributed terminals, only into fields that were already filled.
- Reports merge distributed terminals of one function and output the merged properties.
- Cross-reference property: from the first distributed terminal (main terminal, else smallest non-empty connection point designation) to all others with the same terminal designation; the others refer back to the first. Default layer is a dedicated property-placement layer, switchable via layer settings.
- Insert-time layer note: connection point designations of distributed terminals are visible/printable only if the corresponding property-placement layer for terminal connection point designations has Visible and Print on.
**Acceptance:** Two distributed terminals X1:1:a and X1:1:b report as one terminal in the strip editor; cross-reference on X1:1:a points to X1:1:b.

### TRM-018 Distributed potential terminals and variable terminals `[core]`
**Shall:** Seized Schematic shall represent potential terminals and variable-connection-point terminals as chains of distributed terminals with correct potential transfer.
**Details:**
- Potential terminal X1:1 with points a-h shown as eight distributed terminals X1:1:a[0] ... X1:1:h[0] (level 0 as only one level exists). With "Connect associated distributed terminals automatically" on, they are tied together on connection update even without drawn lines.
- Function definition "Terminal, variable" allows any number of connection points (entered in the symbol/function data). For distributed use set "Transfer potential to": first point lists the last point, last point lists the first (20 points: point 1 -> 20, point 20 -> 1, others empty) when each symbol has one point.
- If symbols have multiple points, list every point to which potential transfers: e.g. a 5-point symbol with a transfer to point 13 lists 2,3,4,5,13 on point 1; 1,3,4,5,13 on point 2; ... and 1,2,3,4,5 on point 13.
**Acceptance:** Terminal with 20 points and the described transfer settings places potential on all distributed parts after connection update.

### TRM-019 Jumper generation for distributed terminals `[core]`
**Shall:** Seized Schematic shall derive internal, saddle and wire jumpers from connections between distributed terminals, optionally optimising them.
**Details:**
- Internal jumpers are made between associated distributed terminals (same function definition, DT, designation, level); saddle or wire jumpers between non-associated ones. Distributed terminals with same DT and occupied designation but different connection point designations are one logical terminal.
- Project setting "Connect associated distributed terminals automatically" (should stay on by default for potential forwarding): internal jumpers created at the last connection point of the terminal function at connection update; order in the strip navigator matters. When off, a check run reports associated but unconnected distributed terminals.
- Setting "Jumper optimization": drawn connections are ignored for jumper creation (they only show that terminals are mutually connected); saddle jumpers are created instead of wire jumpers where possible, and internal jumpers regenerated. Saddle jumpers sit on the first distributed terminal (smallest connection point designation), between the final connection point and its predecessor; the type of the last point's connection point decides the jumper kind (normally "saddle jumper"). When off, drawn connections generate the jumpers and the user must draw them.
- Example: terminals 1 and 2 each connected thrice to terminal 3 produce saddle jumpers 1-2 and 2-3 plus five internal jumpers (1:a-1:b, 2:a-2:b, 2:b-2:c, 3:a-3:b, 3:b-3:c).
- Net-based connections are incompatible with jumper optimization.
- Project settings dialog "Distributed terminals" contains: default function definition for new distributed terminals, "Placing from number of connection points" (min. number of designated points for which a terminal is split into distributed terminals when inserting devices or placing from the navigator; otherwise the whole terminal is placed; values 1,2,3,4,6,8,never), Connect automatically, Jumper optimization.
**Acceptance:** Enable optimization with the example network; expect exactly two saddle jumpers and five internal jumpers.

### TRM-020 Optimize distributed terminals `[core]`
**Shall:** Seized Schematic shall provide an optimization command that merges placed distributed terminals into complete terminal functions and assigns designations.
**Details:**
- Entry: Devices > Terminals > Extras > Optimize distributed terminals.
- For each connection point with at least one wire (any connection except saddle and internal jumpers) a connection point designation is assigned; the first distributed terminal of each function (strip navigator order) gets Main terminal set.
- Inputs: part number and variant for each of PE/PEN, N, SH and ordinary terminals (variant empty = 1; first function template of the part overwrites all properties including emptying filled fields; parts whose template has a terminal designation are skipped with a message because designations would merge everything); default function definition used when no part is given/assignable.
- Keep existing terminal designations: on = designations kept, duplicates distinguished via automatic distributed terminal index; connected distributed terminals with same DT and designation are collected until occupied points equal the point count of the part/function definition (each point needs an occupied distributed point); collected set gets the same index. Off = designations reassigned per online numbering, collection by DT only (e.g. 8 distributed terminals, 3-point definition: three functions numbered 1, 2, 3).
- Keep existing connection point designations: on = all kept, even for unoccupied points or points with only saddle/internal jumpers; off = cleared, then only occupied points are re-filled.
- Keep existing distributed terminal index (only effective if keep designations on): on = retain manual or earlier values; off = reassign.
- Allow combining of terminals that are connected to each other: reorders mutually connected terminals adjacently, sorted by jumpers; PE/PEN excluded unless "Also PE terminals" is checked.
- Extent: Selected / All of the selected terminal strips / All of all terminal strips.
**Acceptance:** Eight distributed terminals on -X1 with a 3-point definition and keep-designations off yield terminal functions 1, 2, 3.

### TRM-021 PLC address determination for terminals and pins `[ext]`
**Shall:** Seized Schematic shall derive the PLC address connected to a terminal or pin and show it in terminal/plug diagrams.
**Details:**
- Properties "Connected PLC address (automatic)" (derived) and "Connected PLC address" (manual entry shown in diagrams).
- Search: internal targets first, then external; extended recursively through connected terminals/pins; first PLC connection point found supplies its address. If none, targets reached via internal and external jumpers are searched. A manually entered address stops the search. Changing a PLC connection point updates dependent automatic values.
- Recommendation: orient the terminal so the internal side faces the PLC point.
**Acceptance:** A terminal wired to a PLC input with no manual address displays that input's address; entering a manual address overrides.

### TRM-022 Insert terminals and terminal strip definitions on a page `[core]`
**Shall:** Seized Schematic shall create terminals and strip definitions by placing symbols or definitions, adopting or creating strips by DT.
**Details:**
- Placement via symbol insert center (home > symbols > navigate to terminal) or as a device (when parts are known) so multi-level terminal members are placed one after another; function definition and level appear as placement aid and the N key cycles functions.
- After placing, the properties dialog Terminal tab takes device data (e.g. displayed DT). Existing DT assigns to that strip; new DT creates a strip without definition.
- While placing, the cursor shows identifier with "?" (e.g. -X?) if no terminal is found in the DT adoption search direction (a new strip is created on placement); if a terminal exists in that direction the identifier is hidden and the DT is adopted. Holding Shift inverts: with none in the direction the last used strip is used; with one present a new strip is created.
- Strip definition: Insert > Terminals > Terminal strip definition; place; fill Terminal strip definition tab.
**Acceptance:** Place a terminal next to an existing -X1 terminal along the search direction; it takes DT -X1.

### TRM-023 Create terminal strips and terminals in navigators `[core]`
**Shall:** Seized Schematic shall allow creating strips, strip definitions and terminals unplaced from navigators, with or without default properties.
**Details:**
- Strip: navigator command "Generate terminal strip definition" opens the properties dialog; with no data input a non-default strip arises. Default-property strip: select a DT, New, choose Terminal strip definition (lowest tree level) in function definitions dialog, then edit properties; created below the DT.
- Terminals: select strip definition or terminal below a strip, "Generate terminal" (Terminal tab: designation, connection point designations; clear Main terminal for auxiliary). With defaults: select DT or definition, New, pick a terminal in the function definition tree.
- Bulk: "New functions" generates many functions of one definition by numbering pattern; "New terminals (devices)" generates terminals from a part's function templates (may differ in definition).
- Drag and drop of selected strips or terminals from the navigator onto an open page copies and places them.
- Non-default strips are visible in reports but cannot hold properties.
**Acceptance:** Drag a terminal from navigator to a page; it is placed with strip assignment intact.

### TRM-024 Insert distributed terminals `[core]`
**Shall:** Seized Schematic shall place distributed terminals directly or by expanding a device.
**Details:**
- Direct: Insert > Terminals > Distributed terminal; the function definition from the distributed-terminals project settings is applied; Terminal tab needs at least the DT; connection point designation/description may be filled later by optimization. Existing DT joins the strip; new DT creates a definition-less strip; an existing terminal designation joins that terminal. Backspace changes the symbol.
- As device: terminal selected under Devices > Electrical engineering > Component > Terminals > Terminal; if designated connection points >= "Placing from number of connection points" the first distributed terminal hangs on the cursor showing its first designation (Tab changes connection point direction; N cycles functions; Space jumps to next terminal device). Placement makes the first one a main terminal; the rest follow with designation and description; empty designations are skipped; symbol/macro stored on the function template is used; after all designations the next function is offered. Numbered automatically.
- Each connection point designation yields its own distributed terminal; showing several points on one symbol requires manually entering further designations.
- Tip: use symbols that omit internal connection points for clarity.
**Acceptance:** Terminal with 4 designated points and threshold 3 is placed as 4 distributed terminals, first being main.

### TRM-025 Terminal strip definition properties tab `[core]`
**Shall:** Seized Schematic shall provide a property tab for editing terminal strip definitions.
**Details:**
- Reachable from the editor, strip navigator, device navigator (Properties or Properties (global)) or when generating a definition. Global mode edits all representations and labels the tab "(Device)".
- Fields: Displayed DT (auto-suggested if automatic numbering on insert is set; popup/[...] to create or choose), Full DT (structure identifiers + displayed DT; [...] opens Full DT dialog, e.g. to change mounting location), Terminal diagram form (overrides report settings; list plus "Browse" for any directory), Function text (plus read-only derived Function text (automatic) and Function text (common)), Connection point diagram form (same pattern), Mounting site (describing) (drop-down of previously used values), Main function checkbox (auto-cleared on target when a main function already exists for the DT; synchronised with the symbol/function data tab).
- Properties: "Do not use main terminals"; four output-suppression flags in the Settings category: exclude from the terminal/plug diagram, from the terminal-connection diagram, from the strip/plug overview, and from the terminal line-up diagram.
**Acceptance:** Set "No output to terminal diagram" on a strip; the generated diagram omits it.

### TRM-026 Terminal properties tab `[core]`
**Shall:** Seized Schematic shall provide a property tab for editing terminals.
**Details:**
- Same access paths as TRM-025; global mode adds tabs "Terminal strip definition (device)" and "Parts (Device)". Non-editable properties are grayed.
- Fields: Displayed DT, Full DT (as above); Designation (stored in terminal/pin designation; typing a colon in Displayed DT moves the remainder into Designation); Description; Connection point designation (shows designations of this and DT-adopting functions; multiple separated by paragraph marks; editing a single place changes only that one; overwriting with one value sets only the first; deleting all clears all; not stored in one property - property "Connection point designations (all)" covers only this function); Connection point description; Level (0 simple, >0 multi-level, 1 lowest); Function text (+ automatic/common derived texts; common falls back to the main function's text); Saddle jumper (Automatic, Automatic start of jumper, Automatic end of jumper, No automatic jumper; preset from the function definition's saddle option); Function definition ([...] filtered to terminals; synchronised with symbol/function data tab); Main terminal; Distributed terminal (a distributed terminal hides the Connections tab; unchecked = all function points on this terminal); property list incl. Terminal category, Allow same designations, Terminal device position.
- Rotated designation display setting applies only to the "Default setting" property arrangement.
**Acceptance:** Entering `X1:5` in Displayed DT results in DT X1 and Designation 5 (as per colon rule).

### TRM-027 Connections tab for terminals `[core]`
**Shall:** Seized Schematic shall allow per-connection-point editing of terminal target presentation.
**Details:**
- Present only for projects from older versions configured to use it; for terminals and pins.
- One tab per function connection point of type Conductor/wire (others, e.g. jumper types, are hidden; changing a point's type to jumper removes its tab).
- Table of targets (target read-only), columns: Connection point (Internal/External), Cable connection point (checkbox; marks the connection as a cable connection for automatic cable generation), Form position (row A-D in reports). Defaults come from connection point logic; later logic changes refresh values. Changed values apply to reports and target tracking.
- Popup: Reset connection properties (all points of the terminal reset to logic values); Hide jumper destinations (jumper targets omitted from Target column for all points).
- Fields Number of targets and Potential type (-, +, L, M, N, Undefined, PE, PEN, SH) per point.
- Terminal: Swap internal/external in the strip editor swaps Connection point and Form position of first and second symbol points here.
**Acceptance:** Set a target to External and form position C; the terminal diagram outputs it in row C.

### TRM-028 Terminal strips navigator `[core]`
**Shall:** Seized Schematic shall provide a navigator listing all strips and terminals of the project with creation and editing commands.
**Details:**
- Opened from Devices > Terminals > Navigator or View > Navigators > Open > Terminal strips. Tree grouped by strip DT with strip definitions and terminals below; list view shows function definition and identifying name by default and further configurable properties (terminal designation, saddle options, ...).
- Filter drop-down (Not activated, filters, [...] filter manager with create/edit/delete/copy/export/import); popup on filter: Deactivate / Activate <last filter>. Quick input rows per filter criterion.
- Popup commands: New (function definitions dialog; opens at the object's current definition), New functions (pattern generator), New terminals (devices), Generate terminal strip definition (only if none exists), Generate terminal, Delete (after prompt; recursively for tree levels; deletes placed and unplaced functions including their placements; may change connections), Place (Shift = individual functions mode; Backspace = Place device dialog for macro selection/representation type), Assign (attaches the selected function to a component by click; needs at least as many connection points as the component; multiple functions assignable successively or by frame), Edit (Edit terminal strip dialog), Number terminals, Sort terminal strip (criteria submenu), Edit/Delete revision marker (changed objects only), Go to (cross-referenced / all representation types / graphic), Insert into list of search results, List with preselection (tree only), Select in tree (list only), View (DT-oriented vs device-oriented; device-oriented groups terminals by device position, one main terminal per device), Edit in table, Properties, Properties (global).
**Acceptance:** Switch to device-oriented view; a 3-level terminal appears as one node with three children.

### TRM-029 Edit terminal strip dialog: table and columns `[core]`
**Shall:** Seized Schematic shall provide a table editor for a strip showing terminals with targets, jumpers and part data.
**Details:**
- Opened from Devices > Terminals > Terminal strip (selection from editor) or navigator Edit; terminals selected at open are preselected. Optional graphical preview shows placements of marked terminals (all pages/spaces if several representations), useful to see jumpered terminals.
- Display config is stored as a scheme (drop-down; [...] opens column configuration). Non-editable cells are grayed.
- Columns (selectable): Status (placed/unplaced, overlays function template, free templates left), Row (consecutive; a main terminal with its auxiliary terminals, templates and accessories share a grouped field forming a movable block), Target (external/internal; full DT + connection point designation), Jumpers (external/internal) (graphic of wire jumpers relative to the strip), Saddle jumpers (external/internal) (dot if capable; existing jumpers drawn; red automatic / black manual; direct connections as rectangles), Saddle jumpers (combined, ignores side), Saddle jumper slot 3-5, Function definition, Placement, Placement (external/internal) (including all placements of distributed points; connection-point-oriented view adds unconnected points), Cable (external/internal) (full cable DT + color/number), Main terminal, Terminal designation (editable, written back; can be entered for free function templates so a function is assigned on Apply; accessory rows show the part number here), Level, Preview (schematic: points, saddle option, category; external left, internal right, potential types by color, levels indented), Preview accessories (+ tooltip), Connection point designation (external/internal), Connection point designations (all), Connection point descriptions (all) (editable, written back), Connection point cross-section, Terminal with LED, Terminal opened, Switching jumper (external/internal), Switching lock, PLC address (from connected PLC address (automatic)), Function text, Potential type of connection points (Undefined if they differ), Block properties 1-10, Check run messages available, Part number 1-10 (selectable via [...], parts only at main terminals), Part variant 1-10, Part type number 1-10, Part designation 1-3 per index (language follows UI language, not project source language), ERP/PDM number 1 per index, Labeling type, Connection color/number and designation (external/internal), Graphical display in reports 1-10 (values replaced in reports by graphics from a form's assignment table), Check run status (icon of the highest severity), Check run message text (first message of highest severity).
- Accessory rows show Part number/variant/type number/designation 1-3/ERP number with index [1] regardless of the main-terminal position, so accessories at positions 11-50 are visible.
**Acceptance:** Show Part number [1] and Preview columns; an accessory row displays its part number in the Terminal designation column.

### TRM-030 Edit terminal strip dialog: toolbar and commands `[core]`
**Shall:** Seized Schematic shall provide commands in the strip editor for accessories, multi-level terminals, jumpers, sorting, checks and swapping sides.
**Details:**
- Arrow buttons move whole rows (blocks stay together; multi-level terminals preserved).
- Toolbar: Add alignable accessories (part selection), Disconnect alignable accessories (only marked rows; terminals kept), Delete alignable accessories, Generate multi-level terminal(s), Disconnect multi-level terminals (blocked with docked accessories), Generate/Delete manual saddle jumper (external/internal). Splitting and resorting multi-level terminals: first delete sorting then split; the reverse order may re-merge them. Delete sorting clears the device position; splitting gives each terminal its own device position; with empty device positions consecutive terminals from one main terminal to the next are merged.
- [Sort] options: Delete sorting (clears device position and sort code, dissolves devices, sort by designation; terminals flagged "Sorting (graphical)" follow graphic order), Numeric (only digit-leading designations are sorted ascending by value, others stay in place), Alphanumeric (by numeric value, then alphabetical), Page-based (graphic order per plot frame logic; unplaced first), By external cables (terminals sharing a cable adjacent; only for connections already in a cable), By jumpers (connected terminals adjacent, then saddle jumpers regenerated, also manual jumper settings). All except Delete sorting keep terminal devices. Examples on the list [2,3,4,A10,PE,1,10A,10,5,PE]: numeric sort moves only digit-leading entries into value order within their own slots, giving [1,2,3,A10,PE,4,5,10A,10,PE]; alphanumeric gives [1,2,3,4,5,10,10A,A10,PE,PE].
- Popup: New functions; New terminals (devices) (DT fixed to current strip; inserted below the marked terminal without breaking devices, at end if nothing marked); Delete; Generate/Delete function templates (generate only with "Do not use main terminals"); Enter alignable accessories at upper main terminal (toggles which main terminal receives the accessory part; arrow in Row column; topmost accessory goes to the strip definition if on); Disconnect (selected rows only; full multi-level with accessories disconnects both); Check terminal strip (check run dialog with a preset terminal scheme; unsaved edits are saved after confirmation; results shown in Check run status/text columns for this dialog's terminals, rest in message management); Go to (graphic) (closes dialog); Customize row (row height for all rows); View: connection-point-oriented (rows for all connection points including unconnected); Number terminals; Move; Connection point: Swap Internal/External (for marked cells in terminal connection point columns, per point); Terminal: Swap Internal/External (flips internal/external in the connection point logic for all marked terminals; saddle/jumper columns refresh after applying); Device selection (for a marked main terminal or marked levels; apply edits first); Properties (global).
- Using New functions / New terminals (devices) saves pending dialog changes immediately after a cancellable confirmation.
- Dialog compatibility settings are referenced but defined elsewhere.
**Acceptance:** Apply "By jumpers" sort; mutually connected terminals become adjacent and saddle jumpers are rebuilt.

### TRM-031 Alignable accessory workflow `[core]`
**Shall:** Seized Schematic shall let users add, detach and delete alignable accessories in the strip editor.
**Details:**
- Accessory shown as a separate shaded row with preview; if assigned to a terminal, terminal and accessory form a block with row numbers merged.
- Add: select a terminal row, Add alignable accessories, pick parts (multi-select) from the parts tree; rows appear below the cursor; accessories can be moved freely; the Row column arrow shows whether it is assigned to the upper or lower main terminal; Apply stores the part entries on the terminal. With "Do not use main terminals", parts go to the strip definition. Several marked terminals: selected accessories go to each marked main/multi-level terminal.
- Sequence on the strip when moved is stored as a sort code in the property "Sorting of part on terminal strip" (visible on the main terminal or the strip definition).
- Delete: select block, Disconnect (accessory becomes separate row), select accessory row, Delete (removes the part entry).
**Acceptance:** Add an end clamp, Apply; the part appears in the main terminal's parts list and the row is blocked with it.

### TRM-032 Sorting and moving terminals `[core]`
**Shall:** Seized Schematic shall let users reorder terminals manually and shift terminal numbering.
**Details:**
- Manual sorting: select rows (Ctrl for several), move with arrow keys or drag and drop (thick red line marks the insertion point below which items land). Device position (numeric) and, within a device, sort code are assigned. After OK, order = sort code; equal/empty sort codes fall back to designation.
- Multi-level terminals/devices are kept; to move without keeping them, disconnect first.
- Move dialog: field "By how many" (integer; positive moves toward the front/down, negative up/back); the selected terminals and all following ones to the strip end shift by that count, changing terminal designations and existing sort codes; used to open or close gaps. Multi-level terminals are kept and the lowest level's properties decide the shift; disconnect first to avoid this.
**Acceptance:** Move terminals 3-4 by 2 on a 6-terminal strip; designations of 3-6 become 5-8.

### TRM-033 Generate terminals (devices) dialog `[core]`
**Shall:** Seized Schematic shall generate a batch of terminals from a part's function templates and a numbering pattern.
**Details:**
- Opened from the strip navigator (on a DT) or from the strip editor (DT fixed).
- Fields: Full DT (editable only from the navigator; may name a new DT), Numbering pattern (defines designations), Part number (selector; part must have at least one terminal template), Part variant, Number of new functions (derived from the pattern), Number by levels (checked = number by level; unchecked = per terminal).
- First terminal generated per device becomes main and gets the part.
- Example: part with four templates (levels 4,3,2,1; main is top level 4) and pattern `1,1+,1-,1PE,2-5PE` generates 20 terminals as five multi-level terminals with designations 1,1+,1-,1PE through 5,5+,5-,5PE, assigned in template order.
- If the project setting "Consider macro when generating devices" is on and the part has a macro, the macro must contain terminals or none are generated.
**Acceptance:** Using the example pattern yields 20 terminals in five 4-level devices.

### TRM-034 Number terminals and pins dialog `[core]`
**Shall:** Seized Schematic shall provide a numbering command for terminals and pins with scheme, sequence, scope and exclusion options.
**Details:**
- Entry points: Devices > Terminals > Number (selection in editor/navigators/page navigator), strip editor popup, and equivalent plug commands for pins (Devices > Plugs > Number, Number pins in plug editor). Each terminal/pin gets a unique alphanumeric or numeric designation.
- Scheme (with [...] opening Settings: Numbering).
- Sequence: Like sorting (current navigator order); Page-based (report order from the plot frame: IEC projects by column, NFPA by row); Cable-based (order of placed cable connections); Level-based (terminals only; multi-level assignments retained); Page-based alternative orientation (opposite of the plot frame's report direction).
- Extent: Selected; All of the selected strips/plugs; All of all strips/plugs.
- Numeric settings: Start value, Increment (e.g. 5 gives 1, 6, 11), Prefix, Suffix; digit count from the online numbering format project setting.
- Non-floating (PE/PEN, N, SH) each separately: Do not modify (terminals with at least one such potential point are ignored), Number, Do not modify but include in sequence (terminals only; they hold their position in the counting). Example with PE: `1,4,PE,8,2` -> Do not modify: `1,2,PE,3,4`; Number: `1,2,3,4,5`; include in sequence: `1,2,PE,4,5`.
- Multiple terminals (those with Allow same designations): Do not modify; Number same (identical designations get identical numbers); Number individually.
- Terminals with alphabetical characters: Do not modify (skipped); Keep alphabetical elements (alphabetic parts retained, purely alphabetic designation gets the old text appended to the new number; successive terminals with different suffix but same number keep sharing the number); Number (all renumbered, overwriting). Example `1,1+,1PE`: Do not modify -> `2,1+,1PE`; Keep -> `2,2+,2PE`; Number -> `2,3,4`.
- Allow change in sorting: on = sequence may change during numbering for terminals with empty sort code (manually set sort codes respected); off = empty sort codes are first filled from the current designation so order stays.
- Only number marked ones: only designations that are empty or start with "?" are numbered. Filling gaps (sub-option): existing designations are respected, first free designation from the start value goes to the first "?" and numbering continues with increment skipping used values; if off, duplicates may occur. Example `1,?,3,4,?,?,7,8`: fill gaps -> `1,2,3,4,5,6,7,8`; no fill -> `1,1,3,4,2,3,7,8`. With "Device definition" or "Initiators" schemes, terminals with no free designation are left unnumbered.
- Also number those controlled by PLC.
**Acceptance:** Apply the "?"/fill-gaps example; result 1..8.

### TRM-035 Numbering scheme settings `[core]`
**Shall:** Seized Schematic shall let users define named numbering schemes for terminals and pins.
**Details:**
- Dialog "Settings: Numbering", opened with [...] in the numbering dialog; create/edit user schemes (toolbar plus scheme selector).
- "Default formats" checkbox: when on, choose According to online numbering format, or According to device definition (designations from function templates). When off, a table is used: Quantity field sets the row count; each row's Designation is the designation for the nth terminal/pin, applied in series. Clipboard paste of a column from a spreadsheet into the table is supported (e.g. A001-A100).
**Acceptance:** Define Quantity 3 with A1, A2, A3 and number three terminals; they receive A1-A3.

### TRM-036 Terminal column configuration scheme `[core]`
**Shall:** Seized Schematic shall let users configure which columns appear in the strip editor.
**Details:**
- Dialog opened by [...] next to Scheme in the strip editor: scheme selector with toolbar, checkbox list of columns, arrow buttons to reorder, Preview checkbox for the schematic preview.
- Schemes are stored per user; to ship one with the project it must be exported and handed over separately.
**Acceptance:** Reorder two columns; the strip editor reflects the new order after closing.

### TRM-037 Plug concepts and variants `[core]`
**Shall:** Seized Schematic shall manage plugs, couplings and receptacles uniformly as plugs consisting of male and/or female pins.
**Details:**
- A plug is a combination of pins regardless of gender; counterparts may be managed separately or together (together: plug = entire component).
- Capabilities: create from function definition selection; arbitrary male/female pin mixes; assign individual male and female pins to each other; hierarchical device plug connections; pin ordering; numbering with schemes; parts on pins for reports and manufacturing export/labeling.
- Combined management: a pin is one function (female at connection point 1, male at 2 per function definition); plug diagrams print male and female on separate report pages.
- Separate management: plug normally holds only male pins; the counterpart holds female pins. Male and female are one pair when they have the same DT and pin designation (e.g. XS1:1 with XS1:1); connection point designations optional.
- Device plug-in connectors: one side carries a device DT (A), the other a connector DT (X); nested forms (-A-X) are supported.
- Different DTs on male and female sides allowed; special symbols with Direct connection points create direct connections between them (e.g. -X1:1 to -X2:1); the line at connection point 2 is absent; visible as autoconnect line only if far enough apart. Several plugs can mate with one counterpart (e.g. -X8 and -X9 male vs -X10 female). Direct connections override designation-based pairing. For unplaced pins, direct connections are made in the interconnect-devices dialog; also needed when pins are on different pages or not adjacent; alternatively connect via interruption points.
- Separate management requires plug definitions on both sides; in the plug editor only the page of the selected pin can change (moves pin between male and female side).
**Acceptance:** Place male XS1:1 and female XS1:1; they are recognised as one pair without explicit connection.

### TRM-038 Plug data editing, counterpart references and parts `[core]`
**Shall:** Seized Schematic shall support editing plug data, cross-references to counterparts, and part assignment on plug definitions and pins.
**Details:**
- Edit locations: properties dialog, plug navigator, Edit plug dialog.
- When placing a pin, a DT and pin designation are suggested; the pin designation is mandatory and uniquely identifies the pin within the plug; a pin can be removed from the properties dialog. Counterparts need no explicit selection (same DT + pin designation).
- Plug definition holds type of plug, number of pins, etc.
- Property "Cross-reference to plug counterpiece": on a plug definition shows a reference to the counterpart definition (not for combined male/female plugs); on a pin shows the matching pin (same DT: position only; unplaced direct connections: name and position of the connected counterpart).
- Parts: managed at the plug definition. Fully configured plugs: all parts (housing and pins) on the definition. Freely configurable plugs: housing part on the definition, pin parts on pins. Parts on pins are output in reports and manufacturing/labeling exports but do not create function templates in the navigator (pins overlay the main function's templates only).
- Each catalog part may hold only one plug definition; modular plugs with multiple definitions must be built as assemblies or modules in parts management.
**Acceptance:** Place a pin without designation; OK is refused.

### TRM-039 Insert pins and plug definitions `[core]`
**Shall:** Seized Schematic shall create pins and plug definitions on pages, adopting or creating plugs by DT.
**Details:**
- Insert > Plugs > Pin: place; Backspace opens symbol selection to switch pin symbol; pin tab takes device data. Existing DT assigns to that plug; unknown DT creates a plug without a plug definition.
- Cursor shows "-X?" when no pin is in the DT adoption search direction (placing creates a new plug); with a pin present the identifier is hidden and the DT adopted; Shift inverts (last used plug vs new plug).
- Insert > Plugs > Plug definition: place and fill the Plug definition tab. Plug definitions must be placed to be copied.
- Plugs can be inserted as devices via insert center with parts known: definition and pins are placed in succession and the pin's function definition is the placement aid (N key cycles).
**Acceptance:** Place pin next to an existing pin along search direction; it takes that plug's DT.

### TRM-040 Create plugs, plug definitions and pins in navigator `[core]`
**Shall:** Seized Schematic shall create plugs and pins unplaced from the plug navigator.
**Details:**
- Plug definition kinds: Male and female pins (one combined function), Only male pins (male end), Only female pins (female end). Submenu of "Generate plug definition". Properties edited in the Plug definition tab.
- Predefined: select DT, New, choose a plug definition in function definitions; created beneath the DT.
- Non-predefined plug: only enter a plug DT on a pin; visible in reports but holds no properties.
- Under separate management, male pins default to the male-end definition and female pins to the female-end definition; pin property "Assignment to male / female pin end" overrides, enabling female pins on the male end and vice versa.
- Generate pin: select plug definition or pin, Generate pin > Male and female pin / Male pin / Female pin; fill Pin tab. With defaults: select DT or plug definition, New, choose a pin function definition; Pin (or Male pin/Female pin) tab. "New functions" creates several pins at once. Drag and drop from navigator to page copies and places pins.
- Edit plug: Devices > Plugs > Plugs, numbering and sorting by popup.
**Acceptance:** Generate a "Only female pins" definition under -X5; it is flagged as the female end.

### TRM-041 Plug definition properties tab `[core]`
**Shall:** Seized Schematic shall provide a property tab for plug definitions.
**Details:**
- A plug may consist solely of male pins, solely of female pins or both. Global mode edits all representations (tab titled "(Device)").
- Fields: Displayed DT, Full DT, Plug diagram form (overrides report settings, with Browse), Function text (plus automatic/common derived values), Connection point diagram form, Mounting site (describing), Main function (auto-cleared when a main function already exists; synced), Function definition (filtered to plug definitions; synced).
- Settings properties (three output-suppression flags): exclude from the terminal/plug diagram, exclude from the connection (pin-connection) diagram, exclude from the strip/plug overview.
**Acceptance:** Set "No output to plug overview"; the overview omits the plug.

### TRM-042 Pin properties tab `[core]`
**Shall:** Seized Schematic shall provide a property tab for pins.
**Details:**
- Pin may be male, female or combined; global mode adds "Plug definition (device)" and "Parts (Device)" tabs.
- Fields as in TRM-026 (Displayed DT, Full DT, Designation determining the pin position in the plug and stored as terminal/pin designation, colon rule, Description, Connection point designation and description with the same multi-value editing rules, rotated display setting, Function text group, Function definition filtered to pins).
- Additional: Assignment to male / female pin end (Automatic: by DT and function definition, male pin to male-end definition and female to female-end when DTs match; Male pin end; Female pin end), Saddle jumper (none; manual jumper start; manual jumper end; manual jumper center).
**Acceptance:** Set "Female pin end" on a male pin; the pin appears on the female side in the plug editor.

### TRM-043 Plugs navigator `[core]`
**Shall:** Seized Schematic shall provide a navigator listing plugs and pins analogous to the strip navigator.
**Details:**
- Opened from Devices > Plugs > Navigator or View > Navigators > Open > Plugs. Tree by plug with definitions and pins below; list view columns include function definition, identifying name, designation, plug assignment (male/female pin end).
- Filter, quick input, and shared commands as in TRM-028: New, New functions, Delete, Place, Assign, Edit revision marker, Delete revision marker, Go to variants, Insert into search results, List with preselection, Select in tree, Edit in table, Properties, Properties (global).
- Plug-specific: Generate plug definition (Male and female pins / Only male pins / Only female pins; a device may have at most three definitions, one of each kind, and only if the kind does not exist), Generate pin (Male and female pin / Male pin / Female pin), Edit (Edit plug dialog), Number pins.
**Acceptance:** Try creating a second male-only definition for the same DT; the command is unavailable or rejected.

### TRM-044 Edit plug dialog `[core]`
**Shall:** Seized Schematic shall provide a table editor for a plug's pins with targets, parts and sorting.
**Details:**
- Shows the selected plug definition only (when separate male/female definitions exist, just the active one). Combined pins show two rows per pair with a graphic of the connection between them. If opened from a male pin, male-pin fields are editable; from a female pin, female fields. The Connection graphic indicates which side the male/female pins are on. Scheme-based column selection with column configuration dialog.
- Columns: Target (female/male pin end) (full DT + connection point designation), Cable (female/male pin end), Function text of target, Placement of target (page name and column), Jumpers (saddle jumper graphic), Pin designation, Potential type of connection points (Undefined if mixed), Function definition per end, Connection (graphic), Block properties 1-10, Check run messages available, Part number 1-10 (selectable) and Part variant 1-10, Connection color/number and designation per end.
- Toolbar arrows move whole rows. [Sort]: Delete sorting (clears sort code), Numeric (digit-leading designations ascending by value, others stay), Alphanumeric, By position (graphic order per plot frame logic, unplaced first), By external cables (pins sharing an external cable adjacent; needs existing cable connections).
- Popup: New functions, Customize row, Number pins, Properties (global).
**Acceptance:** Sort by external cables after cabling; pins sharing a cable are contiguous.

### TRM-045 Sorting pins `[core]`
**Shall:** Seized Schematic shall let users reorder pins within a plug.
**Details:**
- Select a plug definition or pin, open the Edit plug dialog, mark rows (Ctrl multi-select), move with arrow keys or drag and drop (thick red line marks the drop position), or run an automatic Sort.
**Acceptance:** Drag pin 5 above pin 2; the order updates.
