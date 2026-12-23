# Harness Design: Formboard / Cable Drawings, Reports and Settings

## Overview
The Seized Schematic harness design module derives 2D production documents from its 3D harness design workspace (free 3D routing) and workdesk (constrained layout) documents. A **nailboard** (formboard) is the full-scale 2D layout of one or more wire harnesses used to build a physical assembly model; a **cable drawing** is a schematic production drawing for cable assemblies built from cable units. **Reports** are tabular summaries (bill of materials, wire list, cable list, ...) derived from the same sources, exportable to files or to external processors. This area also covers the three-level settings system (application, project, document) of the harness design module. Document derivation, 3D routing and the component library are described in other areas; this area refers to them by concept only.

## Concepts and data model

**Documents**
| Entity | Description |
|---|---|
| Nailboard | 2D document derived from wire harnesses of exactly one kind of source: either harness design workspace or harness design workdesk (never mixed). Template extension: nailboard template. |
| Cable drawing | 2D document derived from cable units; cable units from workspace and workdesk may be combined. Template extension: cable drawing template. |
| Report | Tabular document of one report type, derived from wire harnesses (or, for two types, from the entire project variant). Template extension: report template. |
| Source link | Reference from a 2D document or report to the harness / cable unit it was derived from, with source document name, last source update time, validity and up-to-date state. |
| Display configuration set | Named, importable/exportable set of default appearance/placement rules per object type; applied when deriving and re-applicable to existing documents. |
| Decoration | Conditional text / value / symbol attached to an object type inside a display configuration. |
| Layer | Named, ordered visibility/selectability group within one drawing; one layer is the default; object types can be associated with layers. |
| Plot frame | Page rectangle(s) defining printing area, paper, scale and multi-page tiling. |

**Settings levels:** application (per installation/user), project (stored in the project), document (stored with the open document; node named after document type and document name). Some settings apply only to objects/documents created afterwards (name templates, displayed value of active dimensions, units except significant figures).

**Wire harness tree (nailboard):** Wire harness node (parent of everything derived from it: bundles, cables, wires, parts, symbols, 2D elements, tables, diagrams, dimensions, hidden control points and nails) > Bundles (contain wires and cables routed in them) > Cables (contain wires) > Wires (leaf; may appear several times, under Wires and under each bundle/cable) > Parts (sub-groups: connectors; connectable objects; terminals; special components; leading parts; grommets; clips) > Symbols > 2D elements. Drawn objects not belonging to a harness are listed under free 2D objects, free symbols, free images.

**Common rules**
- Lengths: *raw length* = geometric length; *length* = raw length + global extra length + extra length (ribbon connectable object / special component pin) + embedded length (overlapping splice). Rounding to a multiple (project setting) applies to wires, cables and bundles.
- Property types for free properties: yes/no, color, date (default today), text (default), number-with-unit (auto-completes the default unit of the quantity; another unit may be typed).
- Out-of-date state: a 2D document is "up to date" only while its source documents have not changed since its last update.
- Placement commands are repeatable (re-invoke by space bar or by re-clicking the tool); coordinates can always be typed into a command bar instead of picked with the mouse.
- Hatches: line/outline fill patterns for bundles, cables and surface protections, editable per drawing without changing the library definition.

## Requirements

### HDOC-001 Nailboard / cable drawing workspace layout `[ext]`
**Shall:** Seized Schematic shall provide a nailboard and a cable drawing environment consisting of a navigation panel, a 2D working window, a properties panel, menus/ribbon tabs and a global search field.
**Details:**
- Nailboard purpose: prepare the final wire harness layout as a model for manufacturing. Cable drawing purpose: prepare the final cable assembly layout.
- Navigation panel (left side by default) has tabs: General info, Properties, Drawing source, Tree view, Layers, Global search.
- Working window (center by default) is where the 2D layout is edited; it sits under the tab of the open project element.
- Properties panel (right side by default) shows and edits properties of the current selection; can be reopened from the View > Panels menu.
- Search field (top right) finds commands and selects items whose part number or properties contain the typed string.
- Cable drawings are schematic compared with nailboards: segment lengths on screen are schematic but dimensions always show real values. Cables, bundles and surface protections are always drawn straight; wires leave them at an angle and then run straight. Only control points at start/end of cable components (insulation, shield, ...), bundles and surface protections are shown. Whole branches can be shortened/extended by dragging a control point (cable ties, clips, labels and special components behave as control points) or by the Move command; dimensions keep showing real lengths. Auto dimensions (see HDOC-014) are created when the cable drawing is created.
**Acceptance:** Open a nailboard and a cable drawing; verify the listed panels exist and that dragging a control point in a cable drawing leaves auto dimension values unchanged.

### HDOC-002 General info panel `[ext]`
**Shall:** Seized Schematic shall show and edit document-level information for the open nailboard, cable drawing or report.
**Details:**
- Read-only: name, creation date, last modification date.
- Editable: Creator (name), Revision (revision number or free note), Scale (nailboard/cable drawing only; informational text), Description (long text). Reports have no Scale field.
- These values are available to drawing headers (HDOC-033) so header text can be filled from them.
**Acceptance:** Enter a Revision value and confirm it appears in a placed drawing header.

### HDOC-003 Drawing source panel `[ext]`
**Shall:** Seized Schematic shall list the harnesses / cable units a 2D document is derived from, report its synchronization status, and allow adding and removing sources.
**Details:**
- Columns: Name (harness/cable unit), Source (source workspace/workdesk), Last update (of the source), Status (up to date or not; if not, use Update, HDOC-050), Last drawing update (date/time of last Update or of derivation), Electrical configuration (configuration of source data), Display configuration (name of the one used).
- Row text of a cable unit is italic when the cable unit is invalid, red when out of date but valid, red italic when both.
- Nailboards: workspace and workdesk harnesses cannot be mixed; a nailboard created from a workspace accepts only workspace harnesses, from a workdesk only workdesk harnesses. Cable drawings may mix both kinds.
- Add: ribbon command opens a selection dialog limited to the permitted source kind; confirming updates the table and the drawing immediately.
- Remove: multi-select with Ctrl/Shift, ribbon command, confirmation prompt, then removal from table and drawing.
**UI:** Table with the columns above; Add and Remove ribbon buttons; selection dialog; confirmation dialog.
**Acceptance:** Add a second harness from the same workspace and see both listed; attempt to add a workdesk harness to a workspace nailboard and see it not offered.

### HDOC-004 Tree view panel `[ext]`
**Shall:** Seized Schematic shall display the contents of the 2D working window as a hierarchical tree with per-object state controls and a context menu.
**Details:**
- One row per object; type-based automatic sorting by type then name.
- Quick-actions column (togglable) with up to three state icons per row: show/hide, selectable on/off, permanently highlighted. Icons appear only when the action applies; main category nodes have none. An icon for a hidden / unselectable / highlighted object is shown permanently, not only on mouse-over. Hidden objects are greyed.
- Context menu: Zoom to, Delete, Show, Hide, Hide all but selected, Highlight permanently, Remove permanent highlight, Remove all permanent highlights, Expand all, Collapse all, Go to source (jumps to the originating 3D document and zooms on the object).
- Keyboard: + expands node, - collapses node, * expands node with all descendants, / collapses everything.
- A tree view filter exists (see HDOC-019 for the filter language).
**Acceptance:** Hide an object through the quick icon, see the node greyed and the object vanish; press * on a node and see all descendants expanded.

### HDOC-005 Part navigator `[ext]`
**Shall:** Seized Schematic shall provide a modal part navigator for choosing component-library items when placing objects.
**Details:**
- Toolbar: Update (resync with the active library), Search (matches part number, description and designation; started by button or Enter), Tag drop-down (list items carrying a tag), Stop active query (clears all filters), Library drop-down (libraries connected to the project).
- Category tree: hierarchy defined by the application category tree setting (HDOC-062); content depends on where the navigator was opened from.
- Parts list: customizable columns (drag to reorder, drag off header to hide, column-customization window to restore, sort ascending/descending by header click or menu, autofit column / autofit all). The Part number and Part state columns can never be hidden. Parts whose status is not enabled in the status-availability setting (HDOC-063) are not shown.
- Detail tabs: preview graphic, user-defined properties, free properties, documents (attached documents and links of the part).
- Query section: number-of-pins value (applied on Enter); connectable-object-type buttons and connector (pin) type buttons -- all active at open, clicking one hides the matching category; a condition table where each row is property + operator (operator list depends on property type) + value, combined with AND, run by Start query, cancelled by Stop active query.
**Acceptance:** Query for 4-pin connectors with a free-property condition and verify only matching parts remain; clear with Stop active query.

### HDOC-006 Layers `[ext]`
**Shall:** Seized Schematic shall manage drawing layers with visibility, selectability, ordering, default layer and object-type associations.
**Details:**
- Layers panel lists layers with Visible and Selectable toggles. Higher layers overlap lower ones.
- Assignment: manual (properties panel), automatic for newly placed objects when their type is associated with a layer (also when deriving from a template), and semi-automatic via a Sort command that reassigns all elements per the associations and overwrites manual assignments (warn the user).
- Layer management dialog: add layer, remove layer, rename (double-click name), set as default (used when no type association exists), edit type associations (dialog listing object types for this layer), move layer one level forward/backward.
- Z-order commands (HDOC-044) act only within a layer.
**Acceptance:** Associate "dimension" with layer B, place a dimension and see it on B; run Sort and see earlier manual assignments replaced.

### HDOC-007 Object properties panel `[ext]`
**Shall:** Seized Schematic shall show selected-object properties in grouped sections that can be edited.
**Details:**
- General: Name (shown in tree), Part variant (if multiple variants), Part number (library name; library-placed objects only), Selectable, Layer, project-wide BOM identifier of the part, Highlighted permanently. Content differs per object type.
- Display: color, size, line pattern, line thickness (where meaningful for the type), hatch.
- Advanced: type-specific properties (tables, drawing headers, raster, fan points, ...).
- Attached documents: shown only when the library part has attached documents.
- Position: position, rotation, scale; varies by type.
- Free properties: imported from library, workspace or workdesk or entered here; five types (yes/no, color, date, text, number with unit); editable only when the application option "editable free properties" is on; property names are chosen from previously used names.
- Part properties: user-defined properties and properties from the electrical module's master data; toggle all vs. filled-only; text filter field.
- Avoid display configuration checkbox exists on objects supporting it (see HDOC-018).
**Acceptance:** Select a library connector, change its layer and a free property, and see both persisted after save and reload.

### HDOC-008 Create nailboard / cable drawing `[ext]`
**Shall:** Seized Schematic shall create a nailboard or cable drawing with a wizard from the project structure or from an open workspace/workdesk.
**Details:**
- Entry points: Add on the Nailboards / Cable drawings node, or Create command inside an open workspace/workdesk document.
- Steps: (1) Name and "open after creation" option; (2) base: default settings or a template file (nailboard / cable drawing template); (3) harness / cable unit selection; (4) electrical configuration (nailboards only); (5) display configuration to derive with. Finish creates the document.
- When started from an open document: "all" is checked and all harnesses / cable units of that one document are preselected; no other document can be a source; the electrical configuration step is skipped (the current configuration is used). When started from the project node: all is unchecked and any harness / cable unit from any workspace/workdesk document may be selected.
- Cable drawings always skip the electrical configuration step (derived from cable unit content only). "Not specified" means no electrical option is used.
- Nailboards derived from a workdesk: move harness segments is unavailable and control point bending radius cannot be edited.
**Acceptance:** Create a nailboard from an open workspace and confirm the configuration step is skipped and all harnesses are preselected.

### HDOC-009 Drawing templates `[ext]`
**Shall:** Seized Schematic shall save and reuse nailboard and cable drawing templates.
**Details:**
- Template content: drawing header, plot frame (with its border), tables (wire lists, BOMs, ...), free properties, layer configuration, imported images and DXF/DWG content, drawn objects (rectangles, circles, arcs ...), formatting of the active display configuration, translation settings. Which categories are stored is controlled by template settings (HDOC-075).
- Save as template from the File menu, choosing location and name.
- Deriving from a template fills tables automatically. If the harness does not fit the template's paper size, the plot frame switches to the next larger paper format.
- Table filters are not stored in templates (default filters are set in display configuration).
**Acceptance:** Save a template with a wire list, derive a new drawing from it, and see the wire list populated.

### HDOC-010 Environment elements (grids) `[ext]`
**Shall:** Seized Schematic shall provide built-in, non-removable environment objects: global grid, local rotation grid, local gap grid.
**Details:**
- Selectable only in the tree under the Environment node.
- Global grid: always present, invisible by default; orientation aid and optional snapping target for key points; display and snap behavior follow the global grid drawing option.
- Local rotation grid: visible only during Move wire harness segments; its Segment property sets the angular step.
- Local gap grid: visible only during Shrink segment; sets default grid distance and segmentation.
- Cable drawings have only the global grid.
**Acceptance:** Start Move segments and see the rotation grid; end the command and see it disappear.

### HDOC-011 Display configuration set management `[ext]`
**Shall:** Seized Schematic shall let users maintain multiple named display configuration sets for nailboards and cable drawings.
**Details:**
- Opened from project settings (requires an open project). Operations: add, delete, rename, set default, clone from existing, import, export.
- Editing a set does not change existing drawings; a set must be explicitly applied (HDOC-018).
- Each set holds per-object-type defaults (HDOC-012 to HDOC-015) and decorations (HDOC-016). Nailboard and cable drawing sets have different node lists.
- Default save location is the application path for display configurations (HDOC-061).
**Acceptance:** Clone a set, change a color, export, delete, re-import and verify the change survives.

### HDOC-012 Display configuration: items common to both drawing kinds `[ext]`
**Shall:** Seized Schematic shall expose, per object type, default appearance settings for annotations, balloons, dimensions and control points.
**Details:**
- Annotation: color, line pattern, line thickness, text box shape (rectangle, corners, circle, ellipse, line; visibility toggle), pointer symbol shape and size (not set, point, square, plus, cross, star, arrow), font, text color, text rotation angle.
- Balloons: color, distance from text center to start point, leader line angle, line pattern/thickness, text box visibility and shape, pointer shape/size, font, text color, text rotation, show-accessory (a balloon per accessory), aggregate-accessory (merge accessories sharing a library part), annotation positioning mode, accessory text box (visibility/shape), and -- only when aggregation is on -- quantifier position, text rotation, color, font.
- Dimension (applies to inner, outer and plain dimensions): color, font, prefix, suffix, show units, text offset from dimension line, line pattern, line thickness. (Cable drawings apply font/prefix/suffix/units to outer and plain dimensions only.)
- Control point: line pattern, thickness, color, size, show symbol; nailboard only: "round bending radii" -- when on control points keep their workspace bending radius, when off radius is 0; the option is only selectable for workspace-derived nailboards and is always on for workdesk-derived ones.
- Pin: line pattern, thickness, color, size (nailboard adds options in HDOC-013).
- Leading part, Part, Symbol: decorations only. Loop: position above/below the cable/wire, decorations (cable drawing adds loop diameter).
**Acceptance:** Set balloon aggregation on and verify quantifier settings become visible; off hides them.

### HDOC-013 Display configuration: nailboard-specific items `[ext]`
**Shall:** Seized Schematic shall expose nailboard-specific default settings.
**Details:**
- Cable tie, cable tie symbol, connectable object symbol, label, label symbol, special component diagrams, wire symbol: a "place" toggle controls whether the object is automatically placed when a nailboard is derived or the set is applied. Cable tie and label add line pattern/thickness (label also font); connectable object symbol and special components have a 2D pins visible toggle; each supports decorations.
- Fan point: line pattern, color, thickness, font, size, align text, fan-in toggle (wires drawn as one line vs. fanned out), show units, show pin symbol, wire span (angle between wires), pin note type, pin notes on/off, inner pin notes on/off (distance fan point to pin), inner note type and prefix, structureless reference designation (hide the structure part of the object name), inner note alignment (only if align text on) and offset (only for top/bottom alignment).
- Fan-in pin: line pattern, color, thickness, size.
- Pin: show wire terminal (draw the terminal's 2D symbol beside the connectable object symbol when it has one); default note (when off, exposes the pin note options listed under fan point, including note font and align note text).
- Special components: splice spider diagram font, leg length, leg text.
- Organizers (bundles, cables, surface protections): apply color (black vs. the 3D document color) per kind; per organizer sub-node: place, distance (text center to start), leader line angle/color/pattern/thickness, show leader, spacing (size of the virtual box decorations are placed around), hatch override with hatch choice, decorations, and for ribbon cables show ribbon grouped pins as squares instead of round.
- Wire harness: retain positions -- keep workdesk component positions during update.
- Wire symbol: one library wire symbol per configuration.
**Acceptance:** Turn off "place" for labels, derive a nailboard and see no label symbols.

### HDOC-014 Display configuration: cable-drawing-specific items `[ext]`
**Shall:** Seized Schematic shall expose cable-drawing-specific defaults including automatic dimensions.
**Details:**
- Cable tie, clip, label, special components: line pattern, thickness, color, show drawing (default symbol) and show symbol (library 2D symbol); at least one of the two must remain enabled. The symbol of the first 2D view is always placed; additional-view symbols (cable tie symbol, label symbol, connectable object symbol, special component symbol) are placed according to a place toggle and serve as the default 2D view when so configured. Label also has height; special components have drawing color and 2D pins visible, diagram color and splice spider settings.
- Coating: place, length (overrides length from the 3D document), width, color, decorations.
- Connectable object drawing: show wires (individually or as one hatched path from fan point to object), show pin symbol, decorations.
- Cable: place, distance, leader angle/color/pattern/thickness, show leader, spacing, apply color to cables, decorations; sub-nodes insulation, shield, twist (hatch override + hatch) and wire (line thickness). Bundle and surface protection organizer sub-nodes as in HDOC-013 plus apply-color toggles for bundles and surface protections.
- Shrink tubing overlap: line thickness, color, inner (dashed) and outer (continuous) offsets (default overlapping; negative allowed), show inner line, decorations.
- Wire: default line thickness.
- Auto dimensions: total length (longest branch); connector mode -- with connectable objects (branch lengths measured between dimension points) or without (between control points); toggles for surface protection/bundle dimensions, cable insulation/shield/twist dimensions, exposed wire lengths of unrouted wires, label/clip/cable tie/splice dimensions with attach mode (centered on symbol or at the outer symbol edge, left or right); per-branch total length; total length with / without connectors (between most distant connectors). Where several paths join two measured points the shortest is dimensioned; wire/cable length stored in loops is ignored.
**Acceptance:** Switch connector mode to "without" and verify dimension values change by the connector lengths.

### HDOC-015 Display configuration: table defaults `[ext]`
**Shall:** Seized Schematic shall store per-table-type presentation defaults in display configurations.
**Details:**
- Per table: place (connectable object and special component tables only), use header, use note, use title, auto-size text (fill cells regardless of font setting), header at bottom, header / odd-row / even-row background colors (existing sets default to fully transparent -- users must also set opacity), auto fit cell sizes, show unconnected wires and unconnected pins (connectable object and special component tables), content/header/title/note/grid-line/border-line formatting.
- Columns: show, sort (double-click toggles ascending/descending), add a column for a user-defined property (cable drawing also free and electrical-module part properties) and remove it, per-column filter (LIKE / NOT LIKE with wildcards, see HDOC-019).
- Sort by types: chosen part types listed first, in table order; takes priority over column sort.
- Item numbers: per part type global counter (count independently of other types), prefix, suffix, delimiters (turn a number into a range spanning the part quantity, joined by the delimiter). Changing these also changes balloons showing those numbers.
- Drawing notes table: font, show border, show numbers.
**Acceptance:** Set prefix "A-" and delimiter "-" for connectors with quantity 3 and see "A-1-3" style numbering propagate to balloons.

### HDOC-016 Decoration editor `[ext]`
**Shall:** Seized Schematic shall let users attach conditional decorations (text, external value, symbol) to object types in a display configuration.
**Details:**
- Fields: name, display condition (formula producing a Boolean, which must be the last element), text, external value (formula whose final element is text), 2D symbol from the library, font (for text and value), orientation relative to the object, color, alignment, rotation, priority, margin (distance from object).
- Display conditions can be set independently for texts, external values and symbols.
- Ordering: decorations with the same orientation are stacked by priority, highest priority nearest the object; equal priorities sorted alphabetically.
- Example behavior: a connectable object decoration with condition "user-defined property Warning equals Flammable!" and external value = the property value displays that value above the connector only when the condition holds.
**Acceptance:** Reproduce the Warning example and see the text only on connectors with that value.

### HDOC-017 Formula editor `[ext]`
**Shall:** Seized Schematic shall provide a context-sensitive formula editor for values, display conditions, tree-item names and property tags.
**Details:**
- Available properties depend on the opener (label decoration -> label properties; connectable object symbol -> connector, connectable object and terminal properties).
- Chain-building UI: each step selects a property or converter; the last element is forced by context (Boolean for display conditions, text for external values). Clicking an earlier step removes all later ones.
- Elements include property paths, constants, prefix/suffix text, path-to-text conversion, "in bill of materials" Boolean, free property lookup by name with Boolean comparison against a string.
- Also usable in text fields to show project/document properties and in name templates of tree items.
**Acceptance:** Build "Quantity: " prefix + quantity/packaging property and see the formatted text in a symbol.

### HDOC-018 Apply display configuration `[ext]`
**Shall:** Seized Schematic shall apply a chosen display configuration set to an open nailboard / cable drawing.
**Details:**
- Command in the data menu opens a selection dialog; OK reassigns properties of all objects per the set.
- Objects with "Avoid display configuration" checked keep their current properties (also fan points).
**Acceptance:** Mark one object as avoiding configuration, apply a set that changes colors, and see only that object unchanged.

### HDOC-019 Table and tree filters `[ext]`
**Shall:** Seized Schematic shall support filter expressions on table columns in nailboard, workdesk and report tables.
**Details:**
- Opened from the Edit columns dialog or the report ribbon; expressions apply to visible columns only.
- Builder: a root logical operator (default And, changeable) with add condition / add group; nesting allowed.
- Filters are remembered per table; different tables may carry different filters; they are not saved into templates; defaults can be preset per table type in a display configuration.
- Operators: equal and not equal (case-insensitive, exact), less, less-or-equal, greater, greater-or-equal (numeric only), LIKE / NOT LIKE (text, pattern with special characters and placeholders), is blank, is not blank (both types). Cell values are either text or number and the operator list follows the type.
**Acceptance:** Filter a wire list with "Length >= 500 AND Color LIKE R*" and verify the row set.

### HDOC-020 Drawing shape input: point, line, polyline, spline, polygon `[ext]`
**Shall:** Seized Schematic shall let users draw points, lines, polylines, splines and polygons in 2D documents using mouse and command bar interchangeably.
**Details:**
- Commands live in the Shapes menu. Free drawing or snapping to key points is possible with the mouse.
- Command bar: X/Y of each point (confirm with OK), or switch to distance mode (length + angle of the segment).
- Point: one click or one coordinate pair.
- Line: two points.
- Polyline and spline: any number of points; mouse finishes with right-click, command bar with Finish.
- Polygon: closed, at least 3 sides; right-click anchors the last point and closes; Finish in command bar.
- Each command repeats on space bar or re-click of the tool.
**Acceptance:** Draw a polygon with typed coordinates and confirm it is closed.

### HDOC-021 Drawing shape input: rectangle, grid, circle, arc, ellipse `[ext]`
**Shall:** Seized Schematic shall draw rectangles, grids, circles, arcs and ellipses by several definitions.
**Details:**
- Rectangle: first point, second point (width), third point (height); fourth completed automatically. Command bar: first point, next point or length+angle, then last segment length.
- Grid (pattern of horizontal and vertical lines): drawn like a rectangle; command bar adds number of rows and columns and length.
- Circle by center + radius; circle through 3 points.
- Arc by center + two points (arc spans second to third key point; command bar: radius+angle, then arc angle); arc through 3 points (the curve passes through all three points; the arc is drawn between the first and second points once the third is given).
- Ellipse by center of major axis, major-axis end point, then minor axis by mouse; or by 3 points where the first two are the major axis ends; command bar takes the minor half-axis length.
**Acceptance:** Create an ellipse through 3 points and verify the third point sets the minor half-axis.

### HDOC-022 Text and annotation objects `[ext]`
**Shall:** Seized Schematic shall provide free text fields and annotations.
**Details:**
- Text: click to place; command bar sets font properties and text, then Apply and drag, or X/Y + OK. Text content can be bound to project/document properties via the formula editor (double-click the Text property).
- Annotation (explanatory note with pointer): first click sets the base, second the annotation; free or snapped to key points; command bar: base X/Y, font, text, then next X/Y or length/angle; text box shape (rectangle, corners, circle, ellipse) and pointer symbol shape (none, point, square, plus, cross, star, arrow) with size.
**Acceptance:** Place a text bound to a project property and see it update when the property changes.

### HDOC-023 Table properties sections `[ext]`
**Shall:** Seized Schematic shall provide a common property model for placed tables.
**Details:**
- General: name (tree), selectable (re-enable via tree if off), layer (including a default-layer choice).
- Display: line type, color, thickness, hatch.
- Advanced: top-left and bottom-right coordinates (linked to position values); table group -- use title, use note, use header (default or user style), auto size, header at top/bottom, auto fit, Fit (resize cells to text), Edit (opens table settings), Columns (edit-columns dialog with show checkbox, selection order = column order, search bar, filter button; several tables of one type edit together); unconnected wires / unconnected pins flags (connectable object and special component tables: respectively show pins without wires / wires without pins); raster positions for wire lists (see HDOC-028).
- Position: top-left [x,y], scale factor.
- Free properties: same five types as HDOC-007.
- Interaction: drag corner handle to resize, top handles for column widths, title handle to move title, drag elsewhere to move table.
**Acceptance:** Select two BOM tables, hide a column once and see it hidden in both.

### HDOC-024 Add / remove objects to harness or cable unit `[ext]`
**Shall:** Seized Schematic shall attach manually placed 2D objects to a wire harness (nailboard) or cable unit (cable drawing) and detach them.
**Details:**
- Applies only to objects added in the 2D document, not objects derived from the 3D source.
- Add: pick object, then pick the control point to attach to; the object moves in the tree to the "2D objects" node under the harness / cable units node and then follows the control point when the segment moves.
- Remove: pick object; it returns to free 2D objects, free symbols or free images.
**Acceptance:** Attach a symbol to a control point, move the segment, and see the symbol follow.

### HDOC-025 Balloons `[ext]`
**Shall:** Seized Schematic shall place bill-of-materials number balloons on objects.
**Details:**
- Each balloon shows the item number of the object as listed in the No. column of the BOM table. Command for all objects adds balloons automatically; a separate command adds a balloon to the selected objects only. Deleted balloons are recovered by rerunning the command.
- Assembly/device balloons are influenced by two options, "prefer assembly/device symbol" and "break up in BOM" (see HDOC-026).
**Acceptance:** Place balloons, delete one, rerun, and see it return with the BOM number.

### HDOC-026 Bill of materials and component list tables `[ext]`
**Shall:** Seized Schematic shall place aggregated and single-line BOM tables, assembly/device content tables, accessory list tables and part accessory tables.
**Details:**
- BOM (aggregated): one row per distinct item with a quantity. BOM (single-line): one row per item instance, each wire piece separately. Placement: click or type the upper-left coordinates.
- Resizing and column handles as in HDOC-023; Edit opens table settings; Columns chooses/sorts columns; Fit sizes columns to text.
- Assembly / device content table: assemblies/devices, their accessories, total weight (= sum of sub-part weights including all accessories).
- Accessory list: all accessories of parts in the drawing's harness / cable unit.
- With "break up in bill of materials" off, an assembly/device and its sub-parts' accessories are listed under the assembly/device; when on, sub-parts replace the assembly/device and the assembly's own accessories fall under category "Others" in the accessory list.
- Part accessory table (select a part; place next to it): which accessories show depends on two flags -- break up ON + prefer assembly/device symbol ON: accessories of assembly and sub-parts; break up ON only: only accessories of the connectable object; prefer symbol ON only: only the assembly/device's accessories; both OFF: table empty even for connectable objects with accessories.
**Acceptance:** Toggle break-up and verify the accessory list changes category as described.

### HDOC-027 Content, unit, harness, surface protection and notes tables `[ext]`
**Shall:** Seized Schematic shall place bundle/cable content tables, cable unit tables, wire harness tables, surface protection tables and legends, and drawing notes tables.
**Details:**
- Bundle / cable content: information on wires, cables, bundles, surface protections leaving a selected control point.
- Cable units table (cable drawings): cable units the drawing was built from; quantity is by part number regardless of other properties (ERP number, name, ...).
- Wire harnesses table (nailboards): harnesses the nailboard was built from, grouped by part number.
- Surface protections table: protections used plus displayable objects they pass through (leading parts, clips, cable ties). Surface protection legend: legend of protections used. Both use cursor-hanging placement.
- Drawing notes table: two-column text file (name of note; note text) with a configurable column separator (must equal the setting in HDOC-066). Placement wizard lists notes, lets user order them and toggle each, with an update button to reread the file; the file can be changed after placement and the table refreshed with Update. Properties allow reordering, toggling display, border, numbering and font (defaults from display configuration).
**Acceptance:** Edit the notes file after placing the table, click Update and see the new note.

### HDOC-028 Connectable object, special component tables and wire lists `[ext]`
**Shall:** Seized Schematic shall place connectable object tables, special component tables and wire lists.
**Details:**
- Connectable object table: pins and attached wires of a connector; chosen via fan point selection (a selection dialog appears if several objects pass through that fan point). Special components table: component, wires through it and wire-to-pin mapping; chosen by clicking the component.
- Wire list: all wires of the drawing (all harnesses / cable units merged into one list), with source and target object and pin; optional columns: Show cables, show cable content (cables with their wires), and a raster position column. Raster position shows start and end cells ("OUT" for outside the raster), e.g. "OUT - B3", "G1 - A6", "OUT - OUT".
- All share the interaction model and properties of HDOC-023.
**Acceptance:** Place a wire list with raster positions and verify "OUT" for wires beyond the raster.

### HDOC-029 Entity and component symbols `[ext]`
**Shall:** Seized Schematic shall place 2D symbols for harness entities and library parts.
**Details:**
- Entity symbols (connectable object, label, cable tie, special component): select the entity (or fan point for connectable objects) then click to place, usually beside it; if multiple symbols or multiple objects at the fan point exist, a selection dialog appears.
- Part symbol (part, connector housing, backshell) and generic symbol: choose from the part navigator / symbol dialog, click to place with bottom-left corner at click; optionally pick a control point first to bind the symbol so it keeps relative position when its segment moves. Existing symbols can be bound later (HDOC-024).
- Wire symbols in connectable object and special component symbols are shown/hidden through a checkbox in properties (nailboards: all such symbols; cable drawings: only additional views).
**Acceptance:** Bind a part symbol to a control point and move the segment.

### HDOC-030 User control points and nails `[ext]`
**Shall:** Seized Schematic shall let users add control points to bundles/cables and place nails (nailboards).
**Details:**
- Control point: pick bundle/cable, slide to a position or type coordinates (coordinates are snapped onto the path). Not allowed on ribbon cables (shape determined by folds).
- Nail: marks where the bundle bends on the physical board. Attaches to a control point, retains relative position when the segment moves; multiple nails per control point. Optional offset: perpendicular to the path at a control point without branches; along the angle bisector at an angled branch; offset 0 puts the nail symbol edge (not center) on the path edge. Mouse snaps (movement visibly pauses) at the right offset/angle; continuing the movement releases it so the nail can be placed freely. Not allowed on ribbon cables. Nail symbol (default or library) and default nail size are settings (HDOC-075).
**Acceptance:** Place a nail with offset 10 and confirm it stays 10 from the control point after moving the segment.

### HDOC-031 Wire harness components in the nailboard `[ext]`
**Shall:** Seized Schematic shall represent harness components as defined in the data model with their specific properties.
**Details:**
- Wire harness node properties: name (read-only), layer (applies to all components and related data), scale ratio (two integers) for the whole harness; wires, cables, bundles cannot be scaled individually. Moving, hiding, showing and zooming operate on the node.
- Bundles and cables may carry hatching (display section).
- Control points: created by derivation or manually; not in the tree. Nailboard environment shows no workspace control point labels. Color, line type, thickness (display) and size (advanced) editable. Bending radius: 0 = pointed bend; non-zero = rounded; read-only original bending radius equals the minimum of bundle/cable content; value must be 0 or at least the original.
- Breakpoints: created by Shrink segment (HDOC-046), shown as two break lines plus a value; value type set in advanced properties.
- Pins: end points of wires, not in tree; notes are controlled via the owning fan point (HDOC-040).
**Acceptance:** Set a bending radius below the original and verify it is rejected.

### HDOC-032 Inner and outer dimensions `[ext]`
**Shall:** Seized Schematic shall measure real segment lengths between control points.
**Details:**
- Inner dimension (nailboards): pick two neighboring control points; value displayed inside the bundle/cable; movable by handle.
- Outer dimension (nailboards and cable drawings): pick two control points of the same sub-harness, then a third click or coordinates for placement; value shown outside. In cable drawings, dimension points (outermost left/right points of cable tie, clip, label, special component symbols; projected onto the path if the symbol sits beside it) are additionally selectable.
- If several paths connect the points the shortest is measured; length stored in loops is ignored.
- Dimensions have user-defined properties styled by project settings (HDOC-072).
- Update keeps dimensions created with the plain dimension command.
**Acceptance:** Measure two control points joined by two paths and verify the shorter is shown.

### HDOC-033 Drawing border and drawing header `[ext]`
**Shall:** Seized Schematic shall place library drawing borders and drawing headers.
**Details:**
- Border: choose from library dialog, click or type bottom-left corner; scalable/movable; defines the background area used by "fit to background" zoom.
- Header: table with text fields filled automatically (creation/modification dates, creator, description, revision, scale ...) from General info; created in the library. Fill command in advanced properties allows direct edit; "lock value" off = custom value, on = original library value.
**Acceptance:** Place a header, unlock a field, edit it, and confirm the library value is unchanged.

### HDOC-034 Raster with positions `[ext]`
**Shall:** Seized Schematic shall place one labelled raster grid per drawing to locate objects.
**Details:**
- Properties: label type (letters, numbers, basic grid, chessboard) with reverse (swap order direction), label alignment, show label, number of horizontal / vertical fields, size [x,y], show border, color, line type, thickness, font.
- Move by dragging a line. Printed with the drawing. Wire list position column shows start/end cell (HDOC-028).
**Acceptance:** Place a raster, try a second placement and verify only one may exist.

### HDOC-035 Spider diagrams `[ext]`
**Shall:** Seized Schematic shall place spider diagrams for special components.
**Details:**
- Shows all wires connected to the component and internal pins with their wires. Place by picking the component and clicking next to it or by center coordinates.
- Handles: center handle/lines to move the diagram, end handles to move leg ends. Advanced properties: leg length, leg text, notes bound to pin name and wire name by default (other properties selectable).
**Acceptance:** Place a spider diagram for a splice and change leg text.

### HDOC-036 Export and import of drawings `[ext]`
**Shall:** Seized Schematic shall export a drawing to PDF, DXF/DWG and image formats and import DXF/DWG geometry.
**Details:**
- Export writes the drawing as displayed (saved or not); exported PDF text is searchable. Embedded images are not exported. Save dialog chooses name and type.
- Import: select DXF/DWG, click two corner points (or type coordinates). The imported item appears under free symbols with editable name, selectable, layer, position (X,Y,Z), rotation (X,Y,Z), scale.
**Acceptance:** Export to PDF and search text; import a DXF and move it via position.

### HDOC-037 Visibility, highlighting and path display `[ext]`
**Shall:** Seized Schematic shall let users hide objects and highlight objects in several ways.
**Details:**
- Hide (menu or H key) and Hide all but selected; hidden nodes greyed in tree.
- Mouse-over highlighting toggle (also shows tooltips such as wire source/target, wire length, pin count). Tree hover highlighting still works if mouse-over is off, unless disabled in settings.
- Permanent highlight: via context menu, properties checkbox, or tree quick icon; visible through other objects but selectable only when directly visible; default color from application settings plus up to 15 named project colors (HDOC-072); the color last used is remembered per object while still defined; removing a project color falls back to the default. Remove per object or all.
- Permanent highlights can be stored in saved views and restored when a view is activated, controlled by a per-view toggle.
- Show whole path (nailboards): hovering (or permanently highlighting) a wire highlights the entire chain of objects it is routed in.
**Acceptance:** Save a view with highlights, clear them, restore the view, and see highlights return.

### HDOC-038 Bending radius edit and check `[ext]`
**Shall:** Seized Schematic shall allow editing and verifying bending radii in workspace-derived nailboards.
**Details:**
- Editable on control points of any path type (cable, surface protection, bundle, shield, insulator ...); changes path length accordingly. A control point with a bending radius cannot be used in Shrink segment and vice versa.
- Properties: control point size, bending radius, read-only original bending radius.
- Check mode: segments with radius below the permitted limit are marked with a red dashed line.
**Acceptance:** Enable check and verify an undersized radius is shown red dashed.

### HDOC-039 Compare nailboards `[later]`
**Shall:** Seized Schematic shall compare two nailboards and list differences.
**Details:**
- Wizard from the project tree context menu: choose second nailboard, select object kinds, select properties to compare. Result tab appears in the first nailboard's properties panel.
- Selecting a result row highlights the object; double-click or Zoom to zooms. Columns sortable. Update recomputes after either nailboard changes. Export writes results to a file. Second nailboard can be opened from the result tab.
- Detects e.g. length changes and source/target connection changes.
**Acceptance:** Change a wire length, rerun compare, and see the row.

### HDOC-040 Fan points `[ext]`
**Shall:** Seized Schematic shall provide fan point objects at control points where wires branch to pins.
**Details:**
- Properties: name, layer (or default); display line type, color, thickness, font (pin description); avoid display configuration; fan-in (single line) / fan-out (individual wires at angle); wire span and wire spacing (changing one recomputes the other); note type; direction (angle of all branches); show units; align text; pin note on/off; inner pin note flag (default note or custom inner note type, prefix, alignment, offset for top/bottom); structureless reference designation; position [x,y]; free properties.
**Acceptance:** Change wire span and see spacing recomputed.

### HDOC-041 Go to source `[ext]`
**Shall:** Seized Schematic shall navigate from a 2D object or report row to its source in the 3D document.
**Details:**
- From tree selection or context menu on a nailboard/cable drawing object or a report row; opens the source workspace/workdesk document, zooms to and selects the object.
**Acceptance:** Run on a wire list row and see the wire selected in the workspace.

### HDOC-042 Move, rotate, scale and flip `[ext]`
**Shall:** Seized Schematic shall transform selected 2D objects.
**Details:**
- Move/Rotate: multi-object; command-bar direction buttons, numeric entries in Position section, axis handle drag; command stays active until cancelled.
- Scale: nailboards -- DXF/DWG imports, tables, connectable object symbols, drawn shapes and entire harnesses; cable drawings -- DXF/DWG imports and drawn shapes. Handle drag or scale up/down buttons; proportions kept.
- Flip horizontally / vertically for multiple objects.
**Acceptance:** Scale a table with the up button twice and see factor change.

### HDOC-043 Moving harness segments, harnesses and cable units `[ext]`
**Shall:** Seized Schematic shall reposition harness geometry.
**Details:**
- Move segment (workspace-derived nailboards only): shapes paths using control points (also user control points, labels, ties). Base point chosen in the radial grid options; modes: free movement (no grid, angle by mouse), invisible grid (snapping without display), free grid (grid shown, free move), visible grid (grid shown and snapping). Button resets base point; Esc ends.
- Move whole harness (select in tree, drag corner handle) or a sub-harness (unconnected assembly part; command Move component after selecting any member). Same for cable units and sub-cable-units in cable drawings.
**Acceptance:** Move a sub-harness and verify the other sub-harness stays.

### HDOC-044 Z order `[ext]`
**Shall:** Seized Schematic shall order overlapping 2D objects.
**Details:** Bring to front, bring forward, send backward, send to back; movement is limited to the object's own layer.
**Acceptance:** Send an object to back and see it covered by a former lower object.

### HDOC-045 Hatch editor `[ext]`
**Shall:** Seized Schematic shall edit hatches used for paths in 2D documents.
**Details:**
- Opened from the Hatch list's Edit entry in Display section. Changes do not alter the library hatch. Name; live preview over a rectangle path.
- Outline group (enable): shape, distance between shapes, width and height (density and size), thickness, offset from path; Baseline checkbox draws a line between shape and path.
- First line group (enable): angle, distance, thickness, offset. Second line (enable) same fields. Equal offsets or offset on both lines gives parallel hatches.
**Acceptance:** Enable first line with 45 degrees and see preview update.

### HDOC-046 Shrink segment `[ext]`
**Shall:** Seized Schematic shall shorten/extend a bundle or cable in a nailboard via a broken view.
**Details:**
- Pick two control points (existing, user-defined, label or cable tie points). A leading part's end can be used only with a different kind of point and must be picked first as base; two end points of one leading part are not allowed. Points from the source must be neighbors; a source point combined with a user point need not be.
- Not allowed for control points with a bending radius; no bending radius may be set on a shrink segment point.
- A shrink handler appears; base point can be reset; set shrinking length or gap length in the command bar or drag; OK places gap and gap symbol. Control points inside the gap are hidden until the gap is deleted.
- Gap label types: shrinking (shortened displayed length), gap length (omitted length), residual length ratio (percent, ratio of gap to shrinking), only gap symbol.
- Limits come from the gap grid project settings (HDOC-072).
**Acceptance:** Shrink 100 mm with 20 mm gap and show label types.

### HDOC-047 Printing `[ext]`
**Shall:** Seized Schematic shall print drawings through plot frames.
**Details:**
- A plot frame must exist (Drawing > Plot frame). General: name, selectable, margins, multipage with columns/rows, print scale, show page numbering and alignment, show print scale and alignment. Print section: printer, printer properties (driver dialog), landscape/portrait, paper size (printer-dependent, includes user-defined sizes), print button.
- Paper size and orientation are synchronized with the driver dialog both ways; unsupported size triggers a message. User-defined sizes are best defined in the driver dialog.
- Multiple plot frames may have different printers/settings; settings are per frame. Print also via File > Print.
- Default margins, size and orientation are application settings (HDOC-066).
**Acceptance:** Set multipage 2x1 and print; two pages.

### HDOC-048 Selection and zoom `[ext]`
**Shall:** Seized Schematic shall provide selection and view commands.
**Details:**
- Selection tool: click, Ctrl-click for multiple, rubber band; selected objects highlighted (color in HDOC-066). Dragging moves objects, arrow keys nudge. Handles modify shapes (type-specific); handle highlight needs highlighting enabled.
- Zoom: fit all, fit to background, zoom to selection, zoom to area (drag).
**Acceptance:** Zoom to area and confirm the view fits the rectangle.

### HDOC-049 Translation editor `[later]`
**Shall:** Seized Schematic shall support multilingual drawing/report texts using a translation file.
**Details:**
- Standalone editor with translation file format (one column per language): new, open, save, save as, add language (name plus empty-translation option; otherwise copied from current language), remove (only added languages, confirm).
- File set in application settings (HDOC-063); each document enables user-defined translation and picks language (HDOC-075).
- Effects: reports -- column headers and the Type column of the BOM report; drawings -- table headers and titles, and column names in advanced properties.
**Acceptance:** Switch a report to a second language and see headers translate.

### HDOC-050 Update drawing from source `[ext]`
**Shall:** Seized Schematic shall synchronize a nailboard / cable drawing with its source.
**Details:**
- Command in document menu, with confirmation.
- Effects: handles removed source documents/harnesses; refreshes bundle/cable/topology; fully refreshes tables; refreshes inner/outer dimensions (dimensions created with the plain dimension command retained); spider and connectable object symbols; user control points; bundle/cable/wire colors; drawing header data; objects bound to control points; retains hatches, colors and display modes of special components, ties, labels, user points; does not touch fan-in/out choices; clears undo/redo; does not take library changes; component versions are not replaced; invalid cable units skipped.
**Acceptance:** Change a harness in the source, update, and see tables refresh while user hatches remain.

### HDOC-051 External report processing `[later]`
**Shall:** Seized Schematic shall export a report through a user-supplied external program.
**Details:**
- Mechanism: Seized Schematic writes the report data to a temporary XML file and runs the configured program with arguments for the source XML path and the user-chosen output path, followed by any user-configured extra arguments.
- Configuration (application settings, HDOC-067): per report type, a program path and an argument string.
- Export command: from an open report, choose directory, name and extension.
- Seized Schematic shall ship a sample processor that fills Excel templates (one template per report type). Template variables: project name, export date, export time, mandatory START and END markers delimiting the first and last data columns. Field placeholders use report keywords wrapped in dollar signs.
- Free properties are available with prefix "userdef_" and spaces replaced by an escape sequence; properties of the electrical module's master data via a property-ID prefix (Seized Schematic shall use the prefix "master_").
- Source code of the sample processor is delivered for developers.
**Acceptance:** Configure the sample processor, export a BOM and open the resulting .xlsx with project name and rows.

### HDOC-052 Report keyword sets `[later]`
**Shall:** Seized Schematic shall expose a documented keyword set for each report type for external processing.
**Details:**
- Eleven sets: accessory, assembly/device, BOM aggregated, BOM single-line, cable, cable units, connectable object, special components, surface protection, wire harnesses, wire list.
- Common keywords (most types): project, document, harness name/description/ERP number/part number, cable unit name/description/ERP/part number, part number, ERP number, internal number, manufacturer and number, supplier and number, description, designations 1-3, part variant, variant name, library version, part status, lead time, temperature range, quantity per package, product color, length, fixed length, cost per item/unit, total cost, raw total cost, weight per item/unit, total weight, order quantity, quantity/length, min bending radius factor, alternative parts, displayed/full device tag (with from/to variants where applicable), function text, electrical options, type, name.
- Assembly set adds composition, assembly name, part-of. Aggregated BOM adds object names, count. Cable units and wire harnesses sets: count, document description and revision.
- Cable report and wire list add: cable/wire name, wire strands, cross-section, outside diameter, insulation, imprint, display and stripe color, material code, twisted group/length/with/untwisted lengths, label name/text, exposed/residual/stripping lengths from/to, fixed extra lengths, and from/to groups for connectable object (with ERP, internal number, manufacturer, supplier, structureless names), pin (designation, level, plug, connection point designations, function text), terminal, wire terminal, cavity seal, crimp applicator (ID, force, tool options, variant), coating (material, length), contact/coil index, device position, parent bundles/cables. Wire list also has electric class, separation code.
- Connectable object and special component sets add: pin cavity size, plug, seal, terminator data (core size, material, outer diameter), parent assembly/cable, position X/Y/Z (and rotation for connectable objects), special components additionally capacity, rated current, resistance, max voltage, power consumption/dissipation, time to respond, name.
- Surface protection set adds: crossing, density, diameter and interval, fill ratio, max diameter, overlap length/ratio, shrink diameter, thickness, width, length correction.
**Acceptance:** A template referencing a cable-report keyword is filled for each wire row.

### HDOC-053 Report environment `[ext]`
**Shall:** Seized Schematic shall show reports as tables in a report workspace.
**Details:**
- Navigation panel: General info, Report properties, Report source, Text search. Working window: table; appearance follows report settings; column order settable; header context menu as in HDOC-005 (sort, customize, autofit). Search field as in HDOC-001.
- Special rows: yellow background (dark yellow in dark theme) = totals row (cost, weight, thresholds of lead time/temperature); green = main entity row followed by sub-entity rows (e.g. cable with its wires); empty row separates entities and is followed by a green row.
**Acceptance:** Open a cable report and see green cable rows followed by wires.

### HDOC-054 Report panels: info, source, text search `[ext]`
**Shall:** Seized Schematic shall provide report info, source and text search panels.
**Details:**
- General info as HDOC-002 without Scale.
- Report source: table of harnesses (name, source document, last update) with add (dialog switching between workspace and workdesk sources, which may be combined in one report) and remove (confirm) commands; plus report type, status (up to date / out of date; update via Report > Update), last report update, electrical configuration (or Not specified). Wire harnesses and cable units reports cannot change source; they cover all workspace/workdesk documents of the whole project variant.
- Text search: search text, case-sensitive, find all occurrences (otherwise first only), add to selection (manually selected rows remain selected after search).
**Acceptance:** Search with "find all" and see every matching row.

### HDOC-055 Create report and report template `[ext]`
**Shall:** Seized Schematic shall create reports by wizard and from report templates.
**Details:**
- Entry: Reports node in project structure, or Create command in an open workspace/workdesk. Requires an open project with a source document.
- Steps: name and open-after-creation; default settings or report template file; report type (skipped when template; types: accessory, assembly/device, BOM aggregated, BOM single-line, cable, cable units, connectable object, special components, surface protection, wire harnesses, wire list); harness selection with displayed project variant (skipped for cable units / wire harnesses reports); electrical configuration (skipped when started from an open document); Finish generates.
- Single-line BOM lists each placed part and each wire piece separately.
- Templates save report settings, column settings and translation settings; created via an empty report then Save as template, or from an existing report.
**Acceptance:** Create a template and make a new report from it with the same columns.

### HDOC-056 Report settings `[ext]`
**Shall:** Seized Schematic shall configure columns and type-specific options per report.
**Details:**
- Open via the report document configure command or header right-click; Defaults button reverts changes made in this dialog session.
- Aggregated BOM: show parts from different suppliers separately (otherwise merged rows show "-" for supplier).
- Cable report: show individual wires; show other content (insulation, shields, dielectrics ...).
- Connectable object report: show pins in separate rows. Special components: show pins.
- Wire harnesses / cable units: group by part number.
- Wire list: show cables; show cable content.
- Assembly/device: show sub-parts; show accessories.
- Header context menu as in HDOC-005.
**Acceptance:** Toggle show pins and see pin rows appear.

### HDOC-057 Length types `[ext]`
**Shall:** Seized Schematic shall compute and report length types for cables and wires.
**Details:**
- Each type reported as "from" and "to": the "from" side originates at a connectable object/special component, the "to" at the connected end.
- Types: residual length (from reference point 1 to the end of the component), stripping length (from reference point 2 back to the component start), exposed length (visible length between neighboring components; for twisted wires the sum of exposed twisted and untwisted length), untwisted length, exposed twisted length, residual twisted length, residual length of insulation/cable.
- Extra length (defined in the library for ribbon connectors / special component pins), global extra length (document length settings), embedded length (overlapping splice) are all added to Length. Raw length excludes them. Manufactured length shown for fixed-length cables.
**Acceptance:** Verify Length = raw + global extra + extra + embedded.

### HDOC-058 Export reports `[ext]`
**Shall:** Seized Schematic shall export reports to text, spreadsheet, XML and CSV files.
**Details:**
- Formats: txt, xls, xml, csv via export command and save dialog. XML export can use style sheets per report type, copied beside the export; custom ones allowed. XML free property headers carry the prefix "userdef_". Header row export is a setting (HDOC-067; not for XML).
**Acceptance:** Export a BOM to XML with a style sheet and open it formatted.

### HDOC-059 Attached documents `[later]`
**Shall:** Seized Schematic shall attach external files to a project or project variant.
**Details:**
- Under the Attached documents node; any file type; file is copied into the project folder, original kept.
**Acceptance:** Attach a PDF and see the copy in the project folder.

### HDOC-060 Settings hierarchy `[ext]`
**Shall:** Seized Schematic shall organize settings in application, project and document levels with filtering.
**Details:**
- Dialog from File menu or from ribbon buttons opening the relevant section. Project node appears only with an open project; document node only with an open document, named by type and document name. Filter field searches node names, setting names and values. Some settings only affect new objects/documents.
**Acceptance:** Filter for "grid" and see matching nodes.

### HDOC-061 Application settings: general, separators, paths `[ext]`
**Shall:** Seized Schematic shall provide common application settings.
**Details:**
- General: language (next launch; fallback to install default if unlicensed), override identity (used for creator/last editor; otherwise OS login), UI color scheme (light/dark), panel tab appearance (names/icons/both), handler size, undo steps, key point radius and display time, 3D width-handle name for imported master-data parts, check for new version, do not expand tree after selection, suppress tree hover highlighting, invert mouse zoom, ignore multi-language strings (language-neutral library mode vs per-language), preferred language for multi-language strings, integrated synchronization with master data.
- Separators: name/index, device-pin, full pin name, connection point designation, file index (forbidden characters replaced by underscore), multiple values delimiter, parent-accessory name.
- Paths: default paths for projects, display configurations, templates, libraries, library connections, HTML export; electrical module system configuration name; paths to electrical module data, documents and macros; load-from-installation button.
**Acceptance:** Change file index separator to "-" and see new names use it.

### HDOC-062 Category tree setting `[later]`
**Shall:** Seized Schematic shall configure the component category hierarchy.
**Details:** Two lists (unused/in use); add/remove; Type is mandatory and cannot be removed; default in use: Type and Manufacturer; order = tree level, with move up/down/first/last.
**Acceptance:** Move Manufacturer above Type, confirm the tree reorders and that Type cannot be removed.

### HDOC-063 Application settings: harness workspace core `[ext]`
**Shall:** Seized Schematic shall provide core application behavior settings.
**Details:** Suppress warning when reloading project after another user changes structure; auto backup (off / simple: backups at open and save of unsaved documents / advanced: at interval) with Restore command (disabled if none); recent project count; translation dictionary file; part status availability in the part navigator (Obsolete off by default).
**Acceptance:** Select advanced backup with 5 minutes and see restore points.

### HDOC-064 Application settings: 3D documents `[ext]`
**Shall:** Seized Schematic shall configure 3D document environment and graphics.
**Details:** Colors (selected, highlighted, permanently highlighted, default object), reference planes visible and size, axis triad, enlarge pins on highlight, rotation center guides for mouse and 3D mouse, navigation cube (visible, size, home view; not in workdesk), up axis. Graphics: driver (OpenGL / Direct3D default; OpenGL may misbehave over remote desktop), preset (best performance, balanced, best quality, user-defined enabling antialiasing, shading model flat/Gouraud/Phong/Gooch, pixel culling threshold, backface culling, alternate transparency), constant frame rate with threshold, geometry quality. Measuring font.
**Acceptance:** Select user-defined preset and verify the dependent controls enable.

### HDOC-065 Application settings: workspace and workdesk backgrounds `[later]`
**Shall:** Seized Schematic shall configure 3D background colors.
**Details:** Two background colors forming a gradient (equal = solid), separately per light and dark theme; workdesk grid color layers above the background.
**Acceptance:** Set differing colors and see a gradient.

### HDOC-066 Application settings: 2D documents `[ext]`
**Shall:** Seized Schematic shall configure 2D document behavior.
**Details:** Environment: selected/highlighted/permanent highlight colors, grip size, drawing notes file and separator. Graphics: driver (OpenGL, Direct3D default, GDI), antialiasing, text greeking limit (text smaller than this drawn as a block). Measuring font. Print: default plot frame margins, size and orientation. Nailboard: background color. Cable drawing: background color and dimension point color.
**Acceptance:** Set greeking limit high and see small text as blocks.

### HDOC-067 Application settings: reports and data exchange `[later]`
**Shall:** Seized Schematic shall configure report export and exchange.
**Details:**
- Reports: export report header toggle (not for XML); external processor path + arguments per report type.
- Import: tessellation quality, VRML unit, preserve original model (exportable), default names for products/solids/surfaces, recognize multi-body solids, import surfaces, import coordinate systems (from common mechanical CAD formats) with size/unit, import planes.
- Export: convert rich-text colors to indexed colors for older DXF readers, export paths as solids, reference repeated geometry once, 2D file name prefix/suffix, JT and STEP file format variants, HTML export rendering engine.
**Acceptance:** Enable header export and see header row in CSV.

### HDOC-068 Project settings: general, templates, units `[ext]`
**Shall:** Seized Schematic shall configure project-wide behavior.
**Details:** General: length rounding to next multiple (suggested steps from 0.01 up to 100, e.g. 0.01, 0.05, 0.1, 0.5, 1, 5, 10), group variants (aggregated BOM merges variants of one part; if properties differ only one variant's are shown). Template: save with free properties. Units: length, area, angle, mass, weight/length, voltage, current, resistance, temperature, currency, time, capacity, power, resistivity, and significant figures (applies to decimals only: 1252.9875 at 3 gives 1252.988). Unit changes affect only new objects; significant figures applies globally.
**Acceptance:** Set rounding 5 and see a 123 mm wire reported as 125.

### HDOC-069 Project settings: 3D documents `[later]`
**Shall:** Seized Schematic shall configure 3D document project options.
**Details:** Additional permanent highlight colors (max 15, named, tooltip shown in context menu; removed colors fall back to default). Rapid prototyping defaults: shared general properties, connectable object, splice, light, fuse, resistor, capacitor, wire, cable, ribbon cable (sizes, colors, pin counts, prefixes, show before placing). Electrical class routing: default classes entered as tags. Length calculation: fixed lengths (snap to required length incl. tolerance; default absolute/relative tolerance) and length annotations (visibility always / fixed lengths only / never; font).
**Acceptance:** Add 16 highlight colors and verify the sixteenth is refused.

### HDOC-070 Project settings: workspace and workdesk `[later]`
**Shall:** Seized Schematic shall configure workspace/workdesk project options.
**Details:** Tree item name templates via formula editor. Workdesk: active dimension font/color/displayed value (length in brackets vs distance between control points); global grid color, line color, cell size; local radial grid colors, number of segments, stepping option (fixed distance vs relative to initial distance), number of circles / fixed distance.
**Acceptance:** Switch stepping option and see the dependent field change.

### HDOC-071 Project settings: integration hub `[later]`
**Shall:** Seized Schematic shall configure the integration hub (import from electrical project).
**Details:** General: auto place connections (wires/cables placed automatically; shielded cables manual), export unconnected pins, show only pins with accessories, prefer grouped pin for cable ends. Property tag schemes: create, duplicate, rename, set default, delete, description tooltip, max text length, criteria per object group (any supported part, any connection, any connectable component, any connectable object, any special component); each criterion built with formula editor, colored tags, separators (hideable when other values empty), reorder by drag. Filters manageable; schemes and filters exportable. Name templates.
**Acceptance:** Create a tag with separator that hides when empty.

### HDOC-072 Project settings: 2D documents, nailboard, cable drawing, reports `[ext]`
**Shall:** Seized Schematic shall configure 2D project options.
**Details:** Environment extra highlight colors (max 15). Grids: default global grid cell width/height. Texts font. Dimensions: user-defined dimension color, font, line pattern, thickness. Nailboard: tree name templates; rotate segment grid angle; gaps grid max lengthening coefficient (1 = no lengthening, 2 = up to +100%), circle distance percent (10% = 10 steps), segment angle. Cable drawing: tree name templates. Reports: style sheet per type.
**Acceptance:** Coefficient 2 permits 100% lengthening.

### HDOC-073 Document settings: organizers, preview, active dimensions `[ext]`
**Shall:** Seized Schematic shall configure per-document options.
**Details:** Organizers: diameter calculation (table-based fast default vs virtual wire placing slow), default colors for bundle, duct, tray, twist, twist factor, true bundle content by default, tray/duct height change pinning; path diameter and bending radius defaults changeable while placing. Preview: current view / fit to background / fit to all objects on save. Active dimensions: show after creation for wires, bundles, cables, ribbon cables.
**Acceptance:** Select virtual placing and observe the diameter result differs/slower.

### HDOC-074 Document settings: automatisms, length, control points `[ext]`
**Shall:** Seized Schematic shall configure automation and length options per document.
**Details:** Auto propagate electrical options through bundle; auto propagate harness assignment; auto routing connection threshold (0 = no gap bridging); auto route only visible; use branching points; multiple wire terminal required (one shared terminal with qty 1 vs one per wire end summed). Length: global extra length by length ranges and percentages (off by default). Control points: size ratio %, auxiliary pin color and min radius, shared point color, apply parent color, cable end point offset.
**Acceptance:** Set 1% up to 1 m, 2% at 5 m and verify lengths.

### HDOC-075 Document settings: templates, names, exchange, annotation, objects, texts `[ext]`
**Shall:** Seized Schematic shall configure document-level template, naming and text options.
**Details:** Templates: save with free properties, drawing border, drawing header, 2D objects, tables (options shown depend on document type). Name templates per object type: pattern of fixed characters and ? digits/letters, start value (e.g. sp_???A?? starting sp_000AA3 gives ..AA4, last letter rolls A to B); reset button restores start. Data exchange: objects to export (3D only). Annotation font. Objects: default nail size and symbol. Texts: user-defined translation enable and language, apply type prefix to user-defined properties with prefix delimiter.
**Acceptance:** Place connectors with cn_00000 and confirm reset returns the counter.
