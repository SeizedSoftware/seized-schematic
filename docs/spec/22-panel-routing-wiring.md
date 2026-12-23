# 3D Wire Routing and Wire Fabrication Data

## Overview
This area covers the generation of physical wires, cables and tubes inside the 3D mounting layout ("layout space"): building a network of routing paths, routing schematic connections through it (or freely through space), computing wire length, routing track, termination processing and duct fill, optimizing nets, bundling wires, and exporting the result as manufacturing data for wire fabrication machines. It sits between the schematic (multi-line connections, parts with connection point patterns) and production: its output is a wiring instruction list and machine control files. It depends on the 3D layout editor (part placements, mounting surfaces, wire ducts), the parts database, and the project/company settings system.

## Concepts and data model

**Routing connection (3D connection).** A connection with representation type "3D mounting layout". It carries every property of its multi-line (2D) counterpart plus routing information. It is created only from an existing multi-line connection whose source and target both have a placed 3D part placement. Single-line connections cannot be routed (the command is disabled for them).

**Eligible function definitions** (others are ignored by routing): conductor/wire, connection general, tube, pipe, non-electrical connection, optical fiber, wire jumper, process engineering.

**Routing connection properties written at routing time**

| Property | Type / unit | Meaning |
|---|---|---|
| Length | length (project unit) | Source-to-target length: sum of all traversed routing paths and routing ranges, plus connection point pattern extra length, wiring cut-out extra length, global extra length, minus bend-radius correction |
| Routing track | text, DTs separated by `;` | Ordered list of routing paths, routing ranges, wiring cut-outs traversed; items with mechanical feedthroughs add their own DT. Empty = not routed; cleared when route is deleted |
| Routing track specification | text | Filled when the user manually changes the route; takes precedence over connection filters (see RTE-018) |
| Wire termination processing source/target | enum/text | Planned termination (e.g. sleeve, lug, crimp) |
| Connection dimension source/target | length | Copied from the part placement connection point pattern |
| Routing direction source/target | enum | Direction in which the wire leaves the device toward the track; derived automatically after routing |
| Dual sleeve prescribed source/target | bool | Copied from placement or part connection point pattern |
| Bundle, Bundle group | text/number | Bundling result (see bundling requirements) |
| Stripping length source/target | length | Optional per-connection override used by some machine exports |

**Connection status** (used in the wiring manager): Not routed, Routed, Non-routable, Protected, Exported, Non-exportable.

**Routing aids (graphical objects in a layout space)**
- *Wire duct*: automatically receives an automatic routing path.
- *Routing path*: line segment; automatic (generated, not selectable/editable) or manual. Attributes: Length (editable reserve), Length (automatic, geometric, read-only), Routing path cross-section (manual paths only, for fill capacity), connection filter.
- *Curve*: spatial path from start point plus >= 2 control points; each control point has X/Y/Z position, gradient vector and a bending factor.
- *Routing range*: transparent cuboid in which wires take the shortest direct (or orthogonal) path rather than following a path.
- *Wiring cut-out*: cuboid on a mounting panel/partition/wiring-comb face that passes connections to the rear; attribute Extra length.
- *Routing accessories*: parts with function definition cable/tubing clamp, tie or protection.
- Each routing aid has a Layout space: connection filter property.

**Routing path network.** Computed per layout space from all routing paths (position, direction, predecessor, successor). Routing across layout spaces is impossible.

**Wire fabrication machine definition ("scheme").** A named company-level configuration (per machine type) with tabs for general output settings, termination mapping, machine commands, wire master data, labeling, and machine limits. Several schemes per machine type can exist.

**Units and defaults conventions.** Project unit is mm or inch. Where a field says "unit optional", a bare number is read as mm (lengths), mm2 (cross-sections); AWG or inch must be typed explicitly. Lengths in inch are converted to mm at export; AWG is not converted to mm2 (except where stated).

## Requirements

### RTE-001 Routing connection definition and eligibility `[core]`
**Shall:** Seized Schematic shall generate 3D routing connections from multi-line connections whose source and target have 3D part placements, and shall report length, track, termination data and duct fill derived from them.
**Details:**
- A routing connection inherits all properties of its multi-line connection and adds routing track data.
- Single-line representation connections are not routable; the routing command is disabled for them.
- Only connections with the eligible function definitions listed in the data model are routed.
- Display: drawn in the connection color and the outside diameter of the assigned wire part; if either is missing, a default rendering is used. Connections without an assigned part are drawn as lines (no diameter known). With an assigned wire part, color and diameter come from the part, which also prepares the connection for ordering/manufacturing.
- Recommendation: store parts on multi-line connections before routing.
- Routing yields: wiring tracks, wire lengths, termination processing, duct fill.
- Reports based on routing: wires parts list (wiring instruction for the enclosure) and control files for wire fabrication machines.
- The connections navigator shows routing connections with a distinct icon (function, representation type 3D mounting layout).
**Acceptance:** Route a conductor between two placed devices with a 1.5 mm2 black wire part; the 3D connection appears black at the part diameter and has a length and a track. A single-line connection cannot be routed.

### RTE-002 Routing workflow and prerequisites `[core]`
**Shall:** Seized Schematic shall execute routing as an ordered sequence: connection and part definition, 3D placement, routing path network, routing connection generation, track determination.
**Details:**
- Routing acts on selected objects; selection may come from the layout space or any project navigator, including individual or multiple connections in navigators.
- If the routing path network is stale, it is recalculated automatically before routing.
- If a part placement has no connection points defined, they are generated before routing.
- Routing command: user selects connections by dragging a rectangle that encloses the part placements and connections to route; the shortest/most efficient track is computed and shown in 3D.
- After routing the connection holds Length, Routing track, Routing track specification, Connection dimension, Routing direction, Wire termination processing and Dual sleeve prescribed.
- Routing can alternatively be started from the wiring manager (see RTE-006).
**Acceptance:** Edit a duct, then route without regenerating the network; the network is rebuilt automatically and the connection routes.

### RTE-003 Dynamic entry distance to routing paths `[ext]`
**Shall:** Seized Schematic shall compute routing tracks near items using a distance-dependent rule instead of a hard minimum.
**Details:**
- Baseline: a minimum clearance of 10 mm between an item and the point where a connection enters a routing path.
- When the actual clearance lies between 10 mm and the connection radius, the engine still tries to find an optimal track, taking wire diameter and minimum bending radius into account.
- If clearance exceeds 10 mm, tracks are placed up to half the available distance; if a neighbor is closer than 10 mm, tracks are still fitted inside the available gap.
- Goal: avoid unexpectedly long tracks or unrouted connections when clearances are small.
**Acceptance:** A wire next to an item 8 mm from a duct routes successfully instead of failing.

### RTE-004 Wire termination processing from connection point pattern `[core]`
**Shall:** Seized Schematic shall determine the planned wire termination and its matching part for each connection end from the connection point pattern and write them to the routed connection.
**Details:**
- Connection point pattern properties used: permissible conductor types, min/max cross-section, max number of connections, wire termination processing, wire termination processing part number (selectable per possible cross-section).
- Part selection for termination parts is by technical properties, e.g. sleeves: cross-section (mm2 or AWG), sleeve length, total length; cable lugs: min/max cross-section; crimp contacts: contact type, plug diameter, contact version.
- Conductor class on connection parts is matched against the permissible conductor type of the connection point pattern so connection parts and wires fit the connection point; the cross-section range of the pattern should match both.
- At routing: the pattern's termination processing is written to Wire termination processing source/target; for "Crimp", the part matching the connection cross-section is chosen and added to the 2D connection's parts list with part allocation "Part (source)" / "Part (target)". Termination parts can be listed in reports (connection lists, bills of materials).
- Validation (check runs, reported as messages): conductor class vs permissible conductor type; whether a termination and a part could be found; whether connection cross-section and number of wires at a point fit the pattern's range and maximum.
- Precedence/compatibility: a defined termination in the pattern wins and overwrites existing termination parts on the connection. If both pattern columns (termination, termination part number) are "Undefined", the legacy procedure (RTE-005) applies. Mixing procedures should be avoided.
**Acceptance:** Pattern says "Crimp" with a 2.5 mm2 sleeve part; routing a 2.5 mm2 wire adds that part to the connection with allocation "Part (source)" and sets the termination to crimp; a 10 mm2 wire raises a cross-section message.

### RTE-005 Legacy termination settings and dual sleeves `[ext]`
**Shall:** Seized Schematic shall support a project-level fallback mapping from connection category to wire termination processing and a dual-sleeve policy.
**Details:**
- Project settings (Routing connections > General, tab Wire termination processing): table mapping each connection category (list taken from the parts database connection point category values) to a termination; a default termination used when the connection point has no category.
- Values are copied to the connection at routing and used in export. Supported for compatibility only; the pattern-based method has priority.
- "Use of dual sleeves" policy: Always use (two connections at the same point always get a dual sleeve at export); Use when prescribed (default; only if the point's pattern, local or at the part, marks dual sleeve as prescribed); Never use.
- Dual sleeve policy is ignored for routing in a topology.
**Acceptance:** Policy "Use when prescribed": two wires on a point not flagged export without a dual sleeve; flag it and they export with one.

### RTE-006 Wiring manager `[core]`
**Shall:** Seized Schematic shall provide a wiring manager dialog that lists, filters, routes, deletes and exports routing-relevant connections.
**Details:**
- Opened from the routing group of the Edit tab. Content follows the current selection (layout space navigator, 3D mounting layout navigator, connections navigator, etc.); the title shows the first selected object; "No valid selection" if nothing displayable.
- Lists connections with eligible function definitions whose source and/or target are placed in the same layout space or can still be placed there, including those not yet placed. Saddle jumpers and non-routable types are hidden. Representation types are merged: one row combines 2D and 3D data (Properties (global) mode).
- Toolbar: total count; status filter buttons with counts - not routed, routed, exported, non-routable, protected, non-exportable; Update (re-evaluates the selection; F5 refreshes only already listed rows). Changes made elsewhere appear live.
- Columns (configurable via Configure representation): function definition, layout space, source DT, target DT, connection color/number, connection designation, cross-section/diameter with unit, length with unit, check run status/number/message of the first message from routing or export, status; further columns (e.g. routing track, potential type) can be added. Table cells are read-only; double-click opens the property dialog in Properties (global) mode; all selected connections can be edited in that mode.
- Source/Target cells: context items to jump to the source/target; double-click opens that device's properties.
- Context menu: Go to 2D/3D connection, Go to 2D/3D source/target (only on matching cell), Route, Free routing, Delete route (status returns to Not routed or Non-routable; row disappears if the connection no longer exists), Synchronize selection in navigators, plus the generic table menu.
- If routing a connection fails, the first message text is shown on its row. Working through the "not routed" filter until empty is a supported workflow.
- Export: marked connections can be exported to wire fabrication; statuses update afterwards. The list can be limited to one layout space/enclosure so one enclosure can enter production while others are edited. The export-time settings check (check run for wire fabrication data) must be enabled for its messages to show.
**Acceptance:** Select a layout space, filter "Not routed", route all rows; the counter for routed rises and the "not routed" list becomes empty.

### RTE-007 Routing accessories `[ext]`
**Shall:** Seized Schematic shall provide placeable routing accessories of three kinds: cable/tubing clamp, tie and protection.
**Details:**
- Parts with the corresponding function definitions; inserted via Insert > Devices > Other > Routing accessories, with standard placement options.
- Clamp: holds large-section wires, cables, tubes; graphic from an assigned 3D macro (must contain a routing path) or generated from part dimensions (path then auto-created); placeable on a mounting surface. To guide a connection through an existing clamp, route it via Change route with the clamp as target routing path.
- Tie: bundles connections of a routing path or curve; placed anywhere on the path/curve; displayed as a ring concentric to it. Part properties Minimum/Maximum bundle diameter (accessory data tab) define the bundle size it can handle.
- Protection (e.g. spiral sleeve): shields bundled connections from mechanical/thermal influence; placed by start and end point along one or several contiguous paths/curves; ring-shaped, concentric. Same min/max bundle diameter properties.
- Bundle diameter calculation needs an outside diameter with unit on the connection's part (Technical data level).
**Acceptance:** Place a tie on a curve carrying wires whose combined diameter exceeds the tie maximum; a warning/mismatch is detectable by comparing computed bundle diameter to limits.

### RTE-008 Phase busbar connections `[ext]`
**Shall:** Seized Schematic shall let connections be replaced by phase busbars, either converted from schematic connections or inserted as a definition line, and exclude them from wiring and wire fabrication.
**Details:**
- A phase busbar is a single- or multi-phase mechanical conductor attached to device terminals instead of wires; connections realized this way carry the function definition "phase busbar connection".
- Method 1, conversion: command Edit > Phase busbar connection > Generate. User drags a rectangle selecting part placements (only normal items, PLC cards, device boxes are considered). The dialog (RTE-009) lists connections with representation types multi-line and 3D mounting layout whose source and target are both within the selection (e.g. conductor/wire).
- Method 2, insertion in schematic: see RTE-010.
- Converted/inserted phase busbar connections are ignored for wiring calculation and wire fabrication. A DT and a part can be assigned to make the busbar a placeable device.
**Acceptance:** After converting a connection, it no longer appears among routable connections or in the export.

### RTE-009 Generate phase busbar connections dialog `[ext]`
**Shall:** Seized Schematic shall provide a dialog to convert connections to phase busbar connections, revert them and assign DT/part.
**Details:**
- Columns: DT (identifying), function definition (shows conductor/wire before, phase busbar connection after; resets on delete), source, target; configurable representation.
- Context menu: Generate phase busbar connection (converts marked rows, deletes all other properties on them; 3D-representation connections become non-routed connections that should then be deleted in the connections navigator, e.g. using a filter on that function definition or the project compress option "remove unplaced connections"); Delete phase busbar connection (restores conductor/wire, deletes all its properties; re-route afterwards); Assign phase busbar; Select all; Adjust column width; Configure representation.
- Assign phase busbar dialog: DT field (typed, chosen from list, or via DT selection dialog) and Part field (part selection); a 3D macro on the part is used when placing. After assignment the busbar appears as an unplaced device in the 3D mounting layout navigator and can be placed from there.
**Acceptance:** Convert, assign DT and part, see the busbar listed as unplaced in the 3D layout navigator; delete it and the connection is conductor/wire again.

### RTE-010 Inserting a phase busbar in the schematic `[ext]`
**Shall:** Seized Schematic shall allow a phase busbar to be drawn across existing connections on a schematic page and later placed in 3D.
**Details:**
- Command Insert > Cables/connections > Connection > Phase busbar; user draws a definition line across the connections.
- Properties dialog shows auto-generated DT and function definition "phase busbar"; a part is chosen in the Part tab; the busbar then appears as a device in the 3D mounting layout navigator.
- Combined connections get function definition "phase busbar" and are excluded from wiring/wire fabrication.
- Placement: open the layout space, set viewing angle top-down, drag the busbar from the navigator; if the part has no 3D macro a Dimensions dialog asks for width, height, depth; the busbar hangs on the cursor and is snapped onto the devices' connection points.
- After placing, re-route: previously existing routing connections at that position are replaced and no longer displayed.
**Acceptance:** Place a busbar over three terminals; the previously routed wires between them vanish after re-routing.

### RTE-011 Wiring systems with wiring combs `[ext]`
**Shall:** Seized Schematic shall support routing in wiring systems that use wiring combs instead of ducts.
**Details:**
- Wiring combs are user-defined extrusion rails; in the outline editor of extrusions, mounting surfaces "wiring comb front" and "wiring comb rear" can be defined (Insert > Logic commands).
- On the front mounting surface a wiring cut-out is automatically created with the comb and gets its own DT, placed hierarchically under that surface in the layout space navigator.
- Recommended procedure: place devices on a horizontal profile; place wiring combs (with auto cut-outs) above and below; place a routing range behind the combs so connections go front to rear through the cut-outs; to connect to e.g. a door, add a routing path or curve touching both a door path/curve and a routing range of the wiring system.
- Resulting route order: comb front, through cut-out, rear, routing ranges.
**Acceptance:** A wire between two devices on a rail routes through two cut-outs and a rear range; the track lists them in order.

### RTE-012 Displaying connection points in the layout space `[core]`
**Shall:** Seized Schematic shall visualize connection points and their directions on 3D part placements.
**Details:**
- View > Layout space > Connection point designations: points drawn as red cuboids; designation readable at close zoom; all placements with connection points become 50% transparent; hovering gives a tooltip with plug and connection point designations.
- View > Layout space > Connection point directions: direction shown as a red arrow.
- Purpose: judge whether position/direction suits paths and ducts; fix either the direction or the path course. Points cannot be deleted, moved or copied graphically; edit via the placement's properties (connection point pattern).
**Acceptance:** Enabling the view shows a red cuboid at each connection point and an arrow with direction.

### RTE-013 Manual and automatic routing paths `[core]`
**Shall:** Seized Schematic shall support automatic routing paths in ducts and user-drawn manual routing paths.
**Details:**
- Drawn as blue lines with snap points at both ends and the middle.
- Manual path: drawn like a line (prompts start and end point), ends can snap to snap points of existing paths (automatic or manual) or be free. Like a polyline, each end point becomes the next start; repeats until cancelled (Esc / cancel menu). Insert > Routing aids > Routing path. Placement options offer offsets. For far items (e.g. door back) the 3D viewpoint should be rotated.
- Properties: Routing path cross-section (manual only; value used for fill capacity, none entered means no fill calculation); Length (editable, e.g. to reserve slack for a hinged door) and Length (automatic, geometric, read-only).
- Automatic paths: created with the network (RTE-019); not selectable/editable.
**Acceptance:** Draw a path ending on the snap point of another path; both are part of the network after regeneration.

### RTE-014 Curves `[ext]`
**Shall:** Seized Schematic shall support spatial curves as manual paths for electrical and fluid power connections.
**Details:**
- Definition: start point and at least two successive control points; the last placed control point is the end. Each control point stores X, Y, Z, gradient and bending factor.
- Displayed as blue lines with snap points at start/end/control points. Snapping to existing routing path points (start, center, end) is possible; free input or placement options (X/Y/Z offsets) also.
- Mounting surface under the cursor is activated automatically; with an active surface all points lie in it. Free placement shows a bounding cuboid (rectangle when in a surface).
- Orthogonal mode toggled by a key: cycles X, Y, Z axis then XY, XZ, YZ planes.
- During editing a key changes gradient at the control point, other keys change bending factor.
- Flow: Insert > Routing aids > Curve; start point prompt, then control points; finish with space.
- Curve tab in properties: list of segment points (start, end, control points) with delete button (removes all control points except one; disabled when only one remains); Position X/Y/Z (numeric only); Gradient X/Y/Z (numeric only); Bending factor (non-negative numeric only).
**Acceptance:** Create a 4-point curve, edit a control point's gradient numerically, the curve shape updates; negative bending factor is rejected.

### RTE-015 Editing curves `[ext]`
**Shall:** Seized Schematic shall allow control points to be added, moved and curve ends aligned tangentially.
**Details:**
- New control point (Edit > Routing connections): select a curve (or freely routed connection) in the layout space or navigator; existing control points show as blue cuboids, the new one as red on the cursor; click to place on the curve; repeatable. Curvature and gradient adjustable via keys at the point.
- Change curve run: select the curve; at a control point a coordinate triad appears; hovering an arrow turns it green; click an arrow and drag to move along that axis; may switch axis; click to place.
- Align curve run tangentially: pick a curve end (red snap square), then an edge of an object; the curve end is rounded and made tangent to that edge. Use cases: run along a mounting surface tangentially (fix with clamps), or enter a connection point perpendicular to avoid sharp bends for thick wires. Holding Shift at edge selection rotates the alignment by 180 degrees.
- A freely routed connection is re-routed after its curve changes.
**Acceptance:** Align the bottom end of a curve with a vertical edge; the end tangent equals the edge direction (or its reverse with Shift).

### RTE-016 Routing ranges `[ext]`
**Shall:** Seized Schematic shall support routing ranges as volumetric areas inside the routing network where wires take direct paths.
**Details:**
- Wires in a range go by the shortest direct line (or orthogonal, per setting RTE-027), e.g. for rear-side wiring of mounting panels.
- Placed like locked areas: Insert > Routing aids > Routing range; start point on an active surface, then pulled out like a rectangle; result is a transparent cuboid. Placement options with relative coordinates.
- No item may lie in or protrude into a range (not considered by routing); a check run validates this.
- Adjacent ranges are not connected automatically; join via manual routing paths ending on the range edges.
- Resize: Format tab fields Width, Height, Depth (reference: bottom-left corner), or graphically with Change length (Edit > Graphic): touching one of four front corners shows a 3D triad; select an axis (green); drag with free click, snap/projection point, grid, or typed positive/negative value; one dimension at a time. New size shows in Format tab.
**Acceptance:** Place a range behind a panel, route a wire between two rear-side points, the track includes the range's DT.

### RTE-017 Wiring cut-outs `[ext]`
**Shall:** Seized Schematic shall support wiring cut-outs that lead connections through panels to the rear.
**Details:**
- Cuboid placed like a locked area on an active face of a panel (Insert > Routing aids > Wiring cut-out; start and end point like a rectangle; relative coordinate entry possible).
- Property Extra length: if empty, project setting "extra length wiring cut-outs" (default 2 mm) applies; added once per connection passing through.
- Contains a single routing path, so it accepts connections from one direction only.
- Its edges may be start/end of lines or curves; connections pass through it when manual tracks are specified so.
- Used with automatic paths generated between placements and the cut-out in the network.
- Resize only via Format tab Width/Height (bottom-left reference), or by selecting and dragging direction arrows at corners/side midpoints with handles to neighboring objects shown for precise positioning.
**Acceptance:** A connection passing a cut-out with extra length 5 gains exactly 5 over the same route with 0.

### RTE-018 Connection filters `[ext]`
**Shall:** Seized Schematic shall let routing aids restrict which connections may use them via filter values.
**Details:**
- Project settings (Routing connections > General, tab Connection filter): select one connection property as criterion via property chooser (e.g. connection color/number); table of up to 100 free-text values (e.g. Blue, Red). The same filter list serves topology routing paths.
- Application: in the layout space select ducts/paths, open placement properties, property Layout space: connection filter, value editor: enable overall Active checkbox, then enable individual values. The property shows the enabled values.
- Values are matched textually and must also exist on the connection (parts) as text.
- During routing only matching connections use the filtered path, range, cut-out or duct.
- Filters are ignored for a connection once its routing track specification is set; the specification overrides (e.g. a disallowed voltage still routes through the specified path).
**Acceptance:** A duct filtered to "Red" is skipped by a blue wire when a longer alternative exists; after manual routing track specification it may be used.

### RTE-019 Routing path network generation and removal `[core]`
**Shall:** Seized Schematic shall build the routing path network from layout objects and be able to remove automatic paths.
**Details:**
- Command Edit > Routing connections > Generate routing path network; selection of layout objects in space or navigator; one or several layout spaces (a joint report is produced; each space gets its own network; cross-space routing impossible).
- Every wire duct gets an automatic path; ducts placed adjacent are connected; open duct ends receive a transverse path to accept connections; routing ranges enter the network fully without paths.
- Ducts need not touch: the project setting "distance tolerance for adjoining wire ducts" (default 5 mm) defines bridgeable gaps.
- Info per path (position, direction, predecessor, successor) forms the network used for track computation. Regenerate after any path change.
- Delete automatic routing paths (dropdown on the generate command): removes all automatic paths of the open layout space.
**Acceptance:** Two ducts 4 mm apart become connected; at 6 mm (default tolerance 5) they do not.

### RTE-020 Routing, route deletion and views `[core]`
**Shall:** Seized Schematic shall route selected connections in the network and offer views to inspect the network and its use.
**Details:**
- Route command: see RTE-002. Result properties described in the data model. Example: a connection passing three ducts.
- Routing path view (View > Routing connections): highlights all ducts, tracks, paths through which connections may pass (automatic paths excluded); all placements set to 50% transparent except ducts and ranges of the valid network. Optionally filtered by connection filter criteria (View > connection filter dialog): ranges/ducts meeting at least one active criterion are highlighted, others transparent.
- Routing path network tracking: after choosing the command, click any duct/path/curve; the whole connected network is colored; clicking another switches; connection filters are respected. Used to verify network continuity.
**Acceptance:** Tracking from a duct colors every connected duct and path and no unconnected one.

### RTE-021 Free routing `[ext]`
**Shall:** Seized Schematic shall route connections along spatial curves outside the routing path network.
**Details:**
- Use: large sections, network cables, complex enclosures, flexible connections to hinged doors, fluid power hoses.
- Command: Edit > Routing connections > Route dropdown > Free routing, or "Free routing (layout space)" in connections navigator, or "Free routing" in wiring manager. Connections may be selected before or after; same selection options as normal routing (rectangle).
- A curve is computed between source and target; the wire leaves tangentially to the connection point direction and enters the target tangentially to its point direction. Result carries the standard routing properties.
- Modify later with New control point and Change curve run; the connection is re-routed.
- Commonly fastened with accessories (RTE-007).
**Acceptance:** Free-route a connection, move one control point, the length updates.

### RTE-022 Inserting a routing connection manually `[ext]`
**Shall:** Seized Schematic shall create a routing connection directly between two chosen connection points.
**Details:**
- Command: Edit > Routing connections > Route dropdown > Routing connection. Connection point view activates (and connection preview should be on to avoid duplicates).
- Prompts: source then target; each chosen either directly on a connection point or by selecting a placement then picking from its connection point list.
- Routing connection dialog: option "Route connection in the routing path network" (default) or "Route connection freely" (curve editable afterwards via curve edit commands).
- The connection is generated, routed and shown. No counterpart is created in the multi-line schematic; a check run warns about routing connections without schematic counterpart; the user should add missing source/target devices with part data and connect them.
- Requires the network to be generated.
**Acceptance:** Pick two points; result is routed and a missing-counterpart message appears.

### RTE-023 Entry point into the network `[ext]`
**Shall:** Seized Schematic shall let users force which duct or routing aid a connection enters the network at.
**Details:**
- Precondition: connections or routing connections exist, routing path view on.
- Flow: Edit > Routing connections > Entry point into routing path network; select sources/targets via rectangle (highlighted); pick a wire duct or routing aid (path, range, cut-out); a Connections dialog lists the connections of the selected source with those from the selection pre-marked; mark the Selection column checkbox for those to be re-routed; OK.
- Works for unrouted (get routed through preselected paths) and routed (re-routed) connections.
**Acceptance:** A connection forced to enter at the left duct has that duct as first element of its track.

### RTE-024 Changing a route `[core]`
**Shall:** Seized Schematic shall let users move connections from one routing path to another and fill the routing track specification.
**Details:**
- Command Edit > Routing connections > Change route. Modification points (cuboids) appear on manual and automatic paths and on visible unrouted connections.
- Flow: prompt source routing path: hover a modification point (red-framed snap) and click; prompt target routing path: hover, a white line previews, click; a Connections dialog lists all connections through the source path (pre-marked ones those displayed); tick Change route column for those to move; OK.
- For tubes several source and target paths can be chosen (finish source selection with space).
- Unrouted connections can be placed onto a path this way, creating routing connections.
- The paths/ranges are written into Routing track specification at the selected connections; thereafter connection filters no longer apply to them.
- Advice: the specification must list all paths of the new shape; incomplete specifications (e.g. only the paths before and after a bend) can lengthen freely routed cables.
- Also applies with a connection-based dialog to change routing direction (RTE-025).
**Acceptance:** Move one of three wires to another duct; only that wire's track and specification change.

### RTE-025 Change routing direction `[ext]`
**Shall:** Seized Schematic shall let users override the direction in which a connection point searches for the network.
**Details:**
- For one or more selected devices with defined connection points; dialog field Routing direction with options: Automatic, Left, Up, Right, Down (same set as in connection point pattern creation).
- Purpose: set a direction when the pattern's direction does not suit.
- Automatic rule: for terminals, internal points go up and external points go down; for other devices the last character of the connection point description decides: odd digit up, even digit down.
**Acceptance:** Setting Right makes the routing direction property of attached connections "right" after re-routing.

### RTE-026 Fill capacity `[ext]`
**Shall:** Seized Schematic shall compute and display duct and path filling from routed connections.
**Details:**
- Available cross-section of automatic paths is computed from duct dimensions; manual paths inherit it if connected to an automatic path, otherwise need the Routing path cross-section property. Consumption comes from wire outside diameters.
- Three color states: red = full (at/above limit), yellow = between alert and limit, green = below alert. Project settings: fill capacity limit (default 80%) and warning at (default 70%).
- View > Routing connections > Fill capacity: ducts become 80% transparent; colored surfaces on duct floors; transparent cuboids around manual paths colored by state.
- Update command (Edit > generate network dropdown > Update fill capacity) after each change to network or routed connections.
- Caveat: when no connection point pattern exists and length mode is "by connection point position", overlong wires make fill inaccurate.
**Acceptance:** With limit 80%, a duct holding 75% shows yellow, 85% red.

### RTE-027 Route settings (length calculation) `[core]`
**Shall:** Seized Schematic shall provide a project-level Route settings tab controlling length and network behavior.
**Details:**
- Distance tolerance for adjoining wire ducts (default 5 mm).
- Extra length wiring cut-outs (default 2 mm).
- Include minimum bending radius in length calculation (checkbox): per 90-degree bend a length reduction is deducted; skipped for connections whose part has no minimum bending radius. Without a radius, perpendicular bends get no correction.
- Fill capacity limit and warning at (percent; defaults 80 / 70).
- Diagonal connection form from cross-section: threshold at or above which electrical connections in the network enter the path diagonally instead of orthogonally (default behavior is orthogonal: first perpendicular out of the device to the duct plane, then turn); avoids bends that violate radii for thick wires; applies only to electrical connections in a network.
- Connection length when no connection point pattern exists: (a) by connection point position (automatic) - fixed direction and position derived from designation (even, odd, alphanumeric) plus a safety amount; fast, may produce too-long wires; (b) by maximum routing track - same defaults but also evaluates alternatives with source/target direction up/down and takes the largest result; fewer overlengths, slower.
- Routing path type in routing range: diagonal (default, shortest) or orthogonal (longer, clearer to mount).
**Acceptance:** Switching a range to orthogonal increases routed length versus diagonal for an offset entry and exit.

### RTE-028 Global extra length `[core]`
**Shall:** Seized Schematic shall add a configurable global extra length to every connection length.
**Details:**
- Project settings tab; separate values per discipline (trade).
- Absolute: fixed length in project unit (mm or inch), up to two decimals, negatives allowed.
- Percentage: 0 to 100, no decimals, negatives allowed only for electrical engineering.
- Context item "Go to default" resets all fields.
**Acceptance:** 10% on a 500 mm wire yields 550 mm total (other additions aside).

### RTE-029 Automatic net optimization `[ext]`
**Shall:** Seized Schematic shall rebuild nets as shortest daisy chains.
**Details:**
- Objective: all connection points stay connected; total wire length minimal; at most two connections per connection point; always a daisy chain. The first connection's properties (including function definition) are applied to all connections of the net. Fixed connections (jumpers, direct, internal) are untouched.
- Precondition: routing connections exist; a component containing them is selected (layout space, enclosure, mounting surface, placement, connections). A message results if no net or an incomplete net is selected.
- Options dialog: Apply to nets from number of connections (min 2); to number of connections (max 2000; larger nets skipped and logged in system messages); Also optimize partially selected nets; Close daisy chains into a ring (adds a connection first to last point); Apply to entire project (all nets with placed targets in all layout spaces).
- Preview of result dialog: columns row, status ("New" = gets a new track; "Cannot be optimized" = incomplete or already optimal), source, target, connection designation, DT (full), color/number, cross-section/diameter with unit, part number [1] (first part). OK re-routes connections marked New.
**Acceptance:** A star-connected net of 4 points becomes a daisy chain with shorter total length and the same connectivity.

### RTE-030 Manual net optimization `[ext]`
**Shall:** Seized Schematic shall let users define daisy chains by clicking part placements.
**Details:**
- Nets may be bridged by net-connecting functions, potential transmission or jumpers; manual optimization applies this logic to placements and creates new chains. Fixed connections stay.
- Precondition: one complete net selected. Command: Edit > Optimize nets > Automatic dropdown > Manual.
- Interaction: placements to connect are red, others transparent; hidden sources/targets shown. Click placements in desired order; connections are created in click order. Colors: green = placements with a single net point and two connections; yellow = a single net point and one connection (may close a ring or start a new chain). Placements with several net points open a connection point picker. Key N starts a new chain. After the last click the net is checked to be a single complete block.
- Dialog: Close last daisy chains into a ring; Route connections (route new connections in their new tracks). OK applies.
**Acceptance:** Clicking A, C, B yields connections A-C and C-B.

### RTE-031 Bundling routing connections `[ext]`
**Shall:** Seized Schematic shall group routed wires into numbered bundles for prefabrication.
**Details:**
- Two ways: automatic (numbers written into the Bundle property by the program, Bundle group also set) and manual (user types numbers into Bundle). The data can be exported to machines.
- Command: Edit > Routing connections > Bundle with routing connections selected in the connections navigator.
- Dialog Bundle routing connections: list of bundling schemes with Bundling scheme name, Description, detail button; toolbar: new, delete, to first/last, up/down, swap. Schemes run top to bottom; bundle numbers set by earlier schemes are not overwritten. Numbers are consecutive per scheme.
- Example order: scheme 1 filter color=RD, scheme 2 color=BK, scheme 3 no filter, each sorting and new-bundle on cross-section: red wires bundled by cross-section first, then black, then all others.
- General settings (not part of scheme): Start value (default 1) and Increment (default 1; only unused numbers in the project are assigned, gaps filled); max number of wires per bundle (empty = unlimited; exceeding starts a new bundle); max total conductor cross-section per bundle (empty = unlimited); Bundle daisy chains with priority (nets with more than one connection are bundled before others) with Beginning at number of wires (0 = no limit; chains with fewer wires follow normal criteria; ignored if priority off); Apply to entire project (forced on if nothing selected, off by default when connections are selected); Preview of result.
- Preview dialog: columns row, source, target, Bundle (existing), New (editable to move the connection to another bundle). OK commits.
**Acceptance:** With max 3 wires per bundle, 7 equal wires yield bundles 1, 2, 3 of sizes 3, 3, 1.

### RTE-032 Bundling scheme: filter, sorting, new-bundle criteria `[ext]`
**Shall:** Seized Schematic shall let each bundling scheme combine a filter scheme, a sorting scheme and a new-bundle-on-change scheme.
**Details:**
- Scheme detail dialog: Scheme (selectable with toolbar to add/remove), Filter (list; detail opens a filter editor to create/edit filter schemes), Sorting, New bundle if property value has changed (each with its own editor).
- Sorting dialog: scheme selector; list of category/property criteria added via property selection dialog (source, target, connection sections). Multiple criteria combine with AND: wires sharing all go into one bundle; source and target are both considered.
- Example criteria: grouping sign for item designation (automatic: bundling per enclosure/mounting panel, ordered by layout space; enclosures before mounting panels when both exist; bundles numbered in graphical order - targets sorted, connections sorted by first target then by graphically last target, then bundled sequentially, numbered in creation order); DT source; DT target; Net (all connections of a net share a number; does not itself optimize or swap source/target); color/number; cross-section/diameter; bundle group; type designation; part number (first main part); mounting surface; connection point designation; connection point description; terminal/pin description.
- By connection point position: checkboxes Source X/Y/Z and Target X/Y/Z, using position data from global or local connection point pattern, so wires from the same layer of connection points are bundled together (devices with stacked point layers are wired bottom to top).
- New-bundle-on-change dialog: same structure and by-position options; whenever the value of any listed property changes between consecutive connections, a new bundle starts.
**Acceptance:** Sort by DT source: wires from K1 and K2 get different bundle numbers.

### RTE-033 Wire fabrication export overview and wires parts list `[core]`
**Shall:** Seized Schematic shall export wire manufacturing data in a generic wires parts list and in machine-specific formats.
**Details:**
- Machine formats (each separately enabled): Rittal Wire Terminal WT, Steinhauer PWA, CadCabel, Metzner Triathlon, Komax Zeta. Plus the generic "General wires parts list".
- Generic list content per wire: consecutive number; color/number; cross-section/diameter; source full DT and connection point designation; target likewise; length (no unit); termination source; termination target; routing direction source/target; bundle number; connection number; routing track (item numbers or DTs of ducts/ranges passed).
- Sorting of the list is textual by bundle number (1, 10, 2, ...); use leading zeros to avoid it.
- WT machine data needs an import template made in the machine's own software.
- After every machine export a result dialog shows: format name; scheme name and output path; number of exported components; alternative exports; list of non-exported components with reasons; reference to system messages.
**Acceptance:** Export two wires; list has consecutive numbers 1,2 with all columns; a wire above max length is listed as not exported with reason.

### RTE-034 Configuring and running wire fabrication export `[core]`
**Shall:** Seized Schematic shall provide scheme-based machine configuration and an export dialog.
**Details:**
- Configuration: File > Settings > Company > Wire fabrication > machine; pick the scheme, edit tabs, or create a new machine definition; saved definitions are listed in the export dialog by name. Behavior described for the generic list applies to all machines; tabs and values differ.
- Export preconditions: project open, matching machine defined, layout space and connections navigators open, routing connections exist, connections selected in navigator/wiring manager, or an area selected in the layout space/navigator.
- Command: File > Export > Manufacturing data > Wire fabrication > machine. Dialog fields: Scheme (shipped with manufacturer name; others via detail button opening settings), Language (output language of internal routing-direction texts if user left them empty; chosen among installed dialog languages), File path (directory; path variable insert), File name (extension derived from format; one name for multiple files; for fixed-name machines only the path is configurable), Export manufactured wirings again (off = only new; deleted connections are never exported), Apply to entire project (all connections; respects the re-export option). Imports default settings.
- Output: file(s) in the target directory (several files for some machines) passed to machine software.
**Acceptance:** Run export twice without re-export option; second produces zero connections; with option on it re-outputs them.

### RTE-035 Settings dialog structure and General tabs `[core]`
**Shall:** Seized Schematic shall present the machine scheme dialog with machine-dependent tabs.
**Details:**
- Reachable from company settings or via the scheme detail button in the export dialog. Tab set depends on machine: General, General (Komax), Wires / Single conductors, Conductor termination processing, Machine command, Labeling, Settings.
- General (WT, PWA, CadCabel, Metzner, generic list): File path (with path variables); File name (extension from format; manufacturer-fixed names allowed); Character set (generic list only): ANSI (Windows tools), ASCII (DOS tools), Unicode (platform independent); warn that target software must support the set, otherwise keep ANSI.
- General (Komax Zeta): Output directory with path variables; Generate subdirectories: None, or From properties (name composed from layout space and project properties with free text separators and a "directory separator" element to create nested folders, edited in a property format dialog).
**Acceptance:** Komax scheme with "From properties" and a separator element creates nested folders from layout space name.

### RTE-036 Conductor termination processing and machine commands (generic mapping) `[ext]`
**Shall:** Seized Schematic shall map wire termination values to machine conductor termination processing and machine commands.
**Details:**
- Conductor termination processing tab: table with Wire termination processing (selectable from definitions in project and company settings), Conductor termination processing single (for single wires, e.g. sleeves) and Conductor termination processing twin (twin sleeves); values come from the Machine command tab.
- Machine command tab: Conductor termination processing (feeds the previous tab), To cross-section (upper cross-section limit for which the command applies), Machine command (free text in the machine's own command language, obtained from manufacturer).
**Acceptance:** Mapping "crimp" to a sleeve processing with command text produces that command in the output for wires up to the cross-section limit.

### RTE-037 Komax wire termination processing tab `[ext]`
**Shall:** Seized Schematic shall configure per-termination machine operations for the Komax Zeta export.
**Details:**
- Toolbar: New row (appended), move up/down, Update (reloads terminations assigned to connection categories from project connections into the Wire termination processing column), Delete.
- Columns: Wire termination processing; Wire termination processing: Part number (one part per row; if such a part was written to a connection, the row's machine command and TerminalKey are exported, provided termination and "to connection cross-section" match; without a part, termination and cross-section decide); Machine command (cut to length, strip, crimp, tin, compact); To connection cross-section (unit optional: default mm2; AWG must be typed); TerminalKey (<= 25 characters, editable only for crimp; names the crimp contact parameter set in the machine software); Stripping length (0-25 mm; only for strip; unit optional mm or inch, converted to mm; a per-connection stripping length source/target takes precedence); Partial deduction (pull-off) length (only for strip; must be smaller than the stripping length, otherwise a message; leaves cut insulation sitting on the wire end as protection, removed at wiring); Compaction length (1-15 mm, only for compact; leave 1 mm to insulation, i.e. stripping length minus compaction length >= 1 mm); Tinning length (1-12 mm, only for tin; same 1 mm rule); Twist checkbox (only for crimp or tin; max cross-section 2.5 mm2 / AWG 14).
- Machine command meanings: cut to length = cut to desired length; strip = remove insulation at both ends; crimp = press connection elements onto ends; tin = solder strands; compact = ultrasonic compression of strands.
**Acceptance:** Entering pull-off 6 with stripping 5 shows a validation message.

### RTE-038 Wires and single conductors master data tabs `[ext]`
**Shall:** Seized Schematic shall store wire master data per machine.
**Details:**
- CadCabel Wires tab: toolbar Update (re-import wires and wire parts from project) and Delete; columns color, cross-section, part number, CadCabel wire type, CadCabel cable code (every wire in a CadCabel order needs both; selectable by importing the machine maker's spreadsheet).
- Komax Single conductors tab: toolbar New, move, Update (reload part numbers, colors, cross-sections from routed connections), Delete; columns: Part number (editable, or chosen via part selection which fills color and cross-section), Connection color (identifier like BK), Connection cross-section (unit optional mm2; AWG explicit), WireKey (machine parameter-set name, <= 25 characters, e.g. a standard wire designation with color and section), Labeling FontKey (<= 25 chars; text formatting parameter set), Marker tube TubeKey (<= 25 chars), Marker tube text size (10 sizes; default 2), Marker tube Layout (<= 25 chars).
**Acceptance:** Selecting a wire part fills color and cross-section.

### RTE-039 Labeling tab `[ext]`
**Shall:** Seized Schematic shall define label content and layout for wires printed on Rittal WT and Komax Zeta machines.
**Details:**
- Up to three texts per wire; positions may remain empty; lengths in mm or inch.
- WT: Print text Source (first end), Target (second end), Center.
- Komax: three hierarchy levels. Single conductor: Print labeling checkbox; per Connection start / end: Text 1-3 (picked and formatted with a format element chooser) and Distance text 1-3 from the connection end; Print continuous text checkbox; Continuous text (format elements, max 100 characters, default 39); Text spacing between repetitions; From connection length. Marker tube: Print and push on checkbox; per start/end Text line 1 and 2 (format chooser); Hose length. General: routing direction texts (up, down, left, right) printed on wires; Maximum number of characters per text (default 39); Invert rotation of text (printed text is automatically oriented to read horizontally or from the right depending on device rotation and approach direction; invert for machines that require it).
- Unit-less entries are mm; inch is converted to mm at export.
**Acceptance:** Text 1 = source DT printed at set distance; invert flag flips orientation.

### RTE-040 Machine capability limits `[core]`
**Shall:** Seized Schematic shall store per-machine processing limits and apply them in the export.
**Details:**
- Shorter wires than the minimum are exported at the minimum length; wires beyond the maximum length (or other limits) cannot be processed and are reported as not exported.
- Fields and defaults:

| Machine | Min length | Max length | Min section | Max section | Max wires/bundle | Max total section |
|---|---|---|---|---|---|---|
| Generic list | 1 mm | 150000 mm | - | 50 mm2 | 10000 | 10000 mm2 |
| CadCabel | 230 mm | 15000 mm | - | 16 mm2 | 32 | 80 mm2 |
| Komax Zeta | 240 mm | 3000 mm | optional | 6 mm2 | - | - |
| Metzner Triathlon | 230 mm | 15000 mm | - | 6 mm2 | - | - |
| Rittal WT | 230 mm | 10000 mm | 0.5 mm2 | 6 mm2 | - | - |
| Steinhauer PWA | 240 mm | 3000 mm | - | 6 mm2 | - | - |

- Further fields: Continuous text from wire length (generic, CadCabel, Metzner, Steinhauer; empty = endless text on all wires); Routing direction up/down/left/right texts (all except Komax, whose texts are on the Labeling tab); generic list only: "Do not convert connection cross-section into mm2" (AWG exported as given, e.g. 18AWG).
- Komax: unit-less lengths mm, cross-sections mm2; inch converted, AWG not converted.
- Defaults are machine-specific but editable.
**Acceptance:** A 100 mm wire in a CadCabel export is output as 230 mm.

### RTE-041 Removal list `[ext]`
**Shall:** Seized Schematic shall output a list of fabricated connections that were later deleted.
**Details:**
- Command: File > Export > Manufacturing data > Wire fabrication > Removal list.
- Contains connections that were exported and then removed from the project; requires prior export; tab-delimited Unicode text.
- Fields: Target file (choose existing .txt or new name); Only deleted connections - if on, connections that merely changed length after export are omitted.
**Acceptance:** Delete an exported wire, run list, the wire appears; with a length-only change it appears only when the option is off.
