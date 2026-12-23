# Enclosure Machining, Copper Busbars, Drilling Patterns, Thermal Design, Weight, Design Space and Pipings

## Overview
This area turns a 3D panel layout (enclosures, mounting panels, rails, wire ducts, devices, busbars, pipes) into manufacturing output and engineering checks. It covers NC and DXF export for drilling/milling machines, printable 1:1 drilling templates, 2D drilling views with cut-out legends, bent copper busbar design with unfolds and bending tables, creation of drilling patterns from machine and CAD data, bulk import of devices and routing connections from lists, exchange of enclosure geometry with external 3D CAD (design space), thermal design (power dissipation, hot-spot checks, climate-control hand-off), total enclosure weight, and free routing and export of fluid pipings for tube-bending machines. It builds on the 3D mounting layout ("layout space"), the parts database, schemes (named, importable/exportable setting sets), the reporting/forms system, the check-run system and the outline editor of the wider Seized Schematic application. Most of it is an extension module; the common export framework and the pieces needed by several exports are marked as such.

## Concepts and data model

**Scheme / machine definition.** Every export (NC per machine type, drilling template, DXF, copper NC, copper DXF, pipe bending, AutomationML, design space) is parameterised by a named *scheme* (for NC exports called a *machine*). A scheme has a name, a description, and tabs of settings. A scheme called "Default" (pipe bending: "Standard") ships with the product. Schemes can be created, saved, copied, deleted, imported and exported. Settings are edited either in the company-wide settings or via the "[...]" button beside the scheme selector in the export dialog; both edit the same stored scheme. Design space import/export settings are per-user; zero-position settings are per-project; copper-bending drill inheritance flags are per-user.

**Common export parameters** (shared by all file-producing exports; each export lists which it supports):
| Parameter | Meaning |
|---|---|
| Output directory | Folder for result files; may contain path variables; must be reachable from the shop-floor machine workstation. |
| Generate file names | Naming strategy: *consecutive number* (`<n>.<ext>`, continues after the highest number already present), *item designation* (`<designation>.<ext>`), or *from properties* (property-format builder mixing layout-space, project, device or connection properties and free separators). Not every export offers every strategy. |
| Generate subdirectories | *None*, *from project structure* (mirrors the structure identifiers of the project) or *from properties* (property-format builder; a "directory separator" element produces nested folders). |
| Target file | Editable only when the selection yields exactly one file; otherwise disabled and the scheme's naming/subdirectory rules apply. Existing file: ask whether to overwrite. |

**Item machining properties.** Each 3D part placement has a boolean *Machining* property (NC-relevant). It defaults to on for placements whose function definition is one of: floor sheet, flange plate, side panel for top module, cover, mounting panel, cable patching space side panel, socket orifice, door, module panel, partition, panel, busbar (general), body; off for all others. Users may override it. A *mounting surface* of a 3D macro that is NC-relevant must also carry a *field size* (normally the bounding rectangle of the surface).

**Field.** An NC-relevant item (or part surface) that a machine processes, together with the drilling patterns, cut-outs and outlines of the items placed on it. Items placed on non-NC surfaces (e.g. a chassis) generate no machining.

**Drill types.** Undefined, drill hole, thread, rectangle (subtypes square, chamfered, rounded), slotted hole, hexagon, octagon, user-defined outline. Dimensions per type: drill/thread = diameter; rectangle = height, width (+ chamfer width or fillet radius); slotted hole = height, width; hexagon/octagon = edge length; outline = outline file name.

**Drill exception.** A rule on a machine scheme: original drill type + dimensions (or outline name) is replaced by a replacement drill type + dimensions, or by a call to a named machine sub-program.

**Drilling pattern.** Master-data object attached to a part: set of cut-outs (drill type, dimensions, position) relative to an origin, possibly referencing user-defined outlines (with attached NC record).

**Copper entities.** *Form* (open polyline path, file type "copper form"), *copper part* (rail part with width, depth, optional delivery length), *busbar (bending)* placement (part + form + bending radius + bending orientation), *copper bundle* (named group of placed bent busbars in the layout space), *bending position* (angle, radius, direction), *bending table* (per material thickness: matrix bending angle x bending radius -> length adjustment in mm), *unfold* (2D pre-bend view of one copper item).

**Thermal entities.** *Air-conditioning field* (zone; numeric id on the enclosure or mounting panel), project-level conditions (voltage, frequency, simultaneity factor), per-field conditions (min/max internal and external temperature, installation situation), per-part data (max. power dissipation in W, rail cross-section, rail material, conductivity at 20 degC, temperature coefficient), per-placement data (device power dissipation result, simultaneity factor override, operating current for busbars).

**Units.** Power values are entered as number plus unit "W" (a space between is allowed; the unit is mandatory).

**Result summary (all machining exports).** After any machining export a summary dialog is shown: export format name, scheme name and output path, number of exported components, alternative exports performed (via drill exceptions/tool substitution), list of components not exported with the reason for each, and a pointer to related system messages.

## Requirements

### MFG-001 Common machining-export framework and result summary `[ext]`
**Shall:** Seized Schematic shall provide one consistent export framework for all machining exports (NC for several machine families, drilling template, NC-DXF, copper NC, copper DXF, pipe bending) based on selectable machine schemes, common output/naming parameters and a final result summary.
**Details:**
- Each export is started from the export menu of the project (group "manufacturing data / machining") with the current selection in the layout space or layout space navigator as input. The export dialog shows: Machine (scheme selector with "[...]" to open that scheme's settings), Output directory (pre-filled from the company-level setting for that export, supports path variables via an "insert path variable" context action), Target file (see common parameters), plus export-specific fields (e.g. Material).
- Preconditions: project open; layout space with a 3D mounting layout; an NC-relevant selection; a machine scheme of the required type exists (the default one is always present).
- Scheme toolbar: new, save, copy, delete, import, export. A description entered when creating the scheme is shown read-only in the settings dialog.
- The same scheme settings dialog is reachable from the company settings (machining section) and from the export dialog.
- Selection semantics: see MFG-002. After the run the summary described under "Result summary" is shown; it must list unexported components with reasons.
- Machine-specific output: several files may be produced per run (names and subdirectories from the scheme rules); the output contains the names of exported items and the coordinates of drill holes and milling cuts.
**UI:** Export dialog (Machine, Output directory, Target file, Material where applicable, OK/Cancel); Settings dialog (Machine selector + toolbar, Description, tab strip); Summary dialog.
**Acceptance:** Export a mounting panel with a "Default" scheme, then with a copied scheme with a different naming rule; both runs show a summary with correct counts and the file names differ per the rule.

### MFG-002 NC export selection, NC relevance, fields and mounting check `[ext]`
**Shall:** Seized Schematic shall determine what is machined from the selection, the per-placement Machining property, defined field sizes, and shall check that every placement on an NC surface has a drilling pattern.
**Details:**
- Selecting an object implicitly selects everything below it in the hierarchy. Only NC-relevant items are exported. If only mounting surfaces are selected, the item owning them is exported. The selection can be widened to the whole project (export option).
- Machining property defaults as listed in the data model; user-editable per placement. Whether a hole is made depends on the receiving surface, not on the mounted item.
- Every NC-relevant item that is in the selection and actually has something placed on it forms one field of the export or one template.
- When authoring 3D macros with NC-relevant surfaces, both the mounting surface and a field size are required; surfaces without field size are not exported. A check run verifies that all NC-relevant mounting surfaces have a field size.
- A second check run (mounting check) reports each part placement on an NC-relevant mounting surface that has no valid drilling pattern.
- Restricted cut-out areas are exported only to machine types that support them (the processing centers of the first Perforex family).
- Machines processing length-variable items (rails, ducts) use the zero-position rule (MFG-003).
**Acceptance:** Place a wire duct with a drilling pattern on a mounting panel and on a chassis; export; only the panel yields holes. Remove the pattern from a placed device; the mounting check flags it.

### MFG-003 Zero position for length-variable items `[ext]`
**Shall:** Seized Schematic shall let a project define the side of a length-variable item from which its drilling pattern is calculated.
**Details:**
- Project setting (machining section). Horizontal placement: Left (default) or Right. Vertical placement: Top (default) or Bottom. Applies only to exactly horizontal or vertical placements; other angles ignore it.
- Applied during NC export; allows adaptation to machines expecting a different reference side.
**UI:** Settings dialog "Zero position" with two option groups.
**Acceptance:** Export a 300 mm rail with holes at 10 mm pitch with zero position Left and then Right; hole coordinates are mirrored along the rail.

### MFG-004 Drill exceptions (replacement rules) `[ext]`
**Shall:** Seized Schematic shall let each machine scheme replace cut-out types the machine cannot make by alternative types or machine sub-programs.
**Details:**
- Needed because the target machine is not known when parts data is created (e.g. a laser can cut hexagons, a milling cutter cannot). Applies to NC exports, DXF output and drilling templates.
- Table columns: Drill type, Subtype (only for rectangle: square, chamfered, rounded), 1st/2nd/3rd dimension (meaning per type as in the data model), Outline name (for user outlines); then the same set for the replacement: Drill type replacement (includes an extra value "NC program replacement"), Subtype replacement, 1st-3rd dimension replacement, Outline name replacement, and NC program replacement (name/number of a sub-program on the machine, e.g. circular-milling of a thread; the core hole is made inside that program).
- On export, matching original cut-outs are replaced by the alternatives. Further substitution because of missing tools follows MFG-009.
- The system cannot verify that the named machine program exists or can produce the shape; the UI should warn the user that this option requires machine know-how. Any cut-out type, not just threads, may be replaced by a program.
- Example: Steinhauer-style thread of 20 mm diameter -> replacement type "NC program replacement" with program name of the machine's circular-milling routine.
**UI:** Tab "Drill exceptions" (editable table) in every NC machine scheme except where noted (drilling templates and DXF included; not in copper and pipe bending).
**Acceptance:** Define hexagon 10 mm edge -> rectangle replacement; export; the file contains the rectangle and the summary reports an alternative export.

### MFG-005 Protection rules for small milled outlines `[ext]`
**Shall:** Seized Schematic shall skip or simplify milled outlines that are too small for the configured milling cutter when exporting for the Perforex BC/Secarex and Steinhauer machine families.
**Details:**
- Slotted hole exported only if its height exceeds the larger of milling-cutter/pilot-drill diameters by at least 0.2 mm.
- Rectangle only if its height exceeds the cutter/pilot diameter by at least 2 mm.
- Hexagon/octagon only if edge length exceeds cutter/pilot diameter by at least 2 mm.
- Rounding or chamfer of a rectangle is dropped (plain corner exported) if the milling radius is larger than the fillet radius or chamfer width. (This rounding rule is stated for the Perforex/Secarex exports.)
- For the BC machine with the default scheme, when defining the starting point of an outline, the distance to the next corner must exceed the cutter distance setting.
- Rejected outlines appear in the result summary as not exported with reason.
**Acceptance:** A slotted hole of 6.1 mm height with a 6 mm cutter is rejected; 6.2 mm is exported.

### MFG-006 NC outline record (milling program for user outlines) `[ext]`
**Shall:** Seized Schematic shall let users attach machine-specific milling information (NC record) to a user-defined outline in the outline editor.
**Details:**
- An NC record is a milling/drilling program for one outline. The outline is drawn graphically; generating the record sets a start point on a straight segment and draws the tool path over the outline. The start point cannot be set near arcs, roundings or rectangle corners; such input is ignored and the status bar reports the bad location and asks for another.
- Path visualisation: every program step end point is a circle; tool path as parallel lines/arcs. Colour code for drill/position markers: blue = pilot hole position; green = cutter above the workpiece; red = cutter inside the workpiece. Plunge in and retract occur at the same XY: plunge shown as a large green circle with small red inner circle; retract as a large red circle with small green inner circle.
- Additional drill holes can be added to the outline, freely or at snap points of the outline; the chosen drill is placed there.
- Fins (bridges in the cut path of given width on straight segments, leaving material; the required pilot hole is generated automatically). Colour code: red = cutter in material; green = cutter above material; blue = pilot hole.
- Generated records are stored in the outline file when the outline is closed; at export the outline plus record is converted to machine output. In the outline editor, "Next" / "Previous" view commands cycle through the NC records saved in an open outline.
- No feasibility check is made that the machine can mill the outline; all values are passed on. Users should visually verify (cutter diameter vs. roundings/corners). Standard outlines (circle, chamfered/rounded rectangle, slotted hole, hexagon, octagon) are preferred.
**UI:** NC outline record dialog; outline editor view commands.
**Acceptance:** Attempt to place a start point 0.5 mm from a corner; it is rejected with a status message.

### MFG-007 Perforex BC / Secarex machine scheme: general settings `[ext]`
**Shall:** Seized Schematic shall provide an NC export for the Rittal Perforex BC processing center and Secarex AC 18 cutting center driven by a machine scheme.
**Details:**
- Scheme tabs: General, Field description, Tools, Tool selection, Fins, Drill exceptions.
- Export dialog fields: Machine, Material (choose one of the material numbers defined in the scheme), Output directory, Target file.
- General tab: *Format* (DOS; Windows up to machine software 1.9x; Windows from 1.9x — version refers to the machine software, not the OS); *Prefix* for outline names in the file, default "BC_" (also used for the part name field when that field is generated automatically); *Extent*: only Perforex (housing and flat parts), only Secarex (cutting of wire ducts, mounting rails, C horizontal rails; no hole coordinates for length-variable items), or both; *Output directory*; *Generate file names* (from properties only; layout-space and project properties, separators); *Generate subdirectories* (none / from properties); *Material number table*.
- Material numbers: up to 10 for the "from 1.9x" format (each assignable per milling cutter on the Tools tab), 3 for DOS and older Windows format (not assignable to tools). Defaults: 1 steel, 2 stainless steel, 3 aluminum. The numbers must match the machine configuration.
**Acceptance:** With format "from 1.9x", define a fourth material and see it offered in the export dialog; with DOS format only three rows are allowed.

### MFG-008 NC machine tool table `[ext]`
**Shall:** Seized Schematic shall model the tool set of each NC machine scheme.
**Details:**
- Columns (BC and Steinhauer): Active (milling cutters only: several may be defined, the active ones are used), Number (positive integer = tool slot on machine), Drill type (drill / thread cutter / milling cutter), Diameter (positive whole number, no decimals), Z high (positive; lift height above workpiece for non-cutting moves, e.g. across a fin), Z low 1 and Z low 2 (negative; cutting depths below the top surface — the cutter alternates between them for even wear; manufacturer recommends -4 and -7), Tool number of the pilot drill (positive integer; in the default scheme a milling cutter plays that role), Materials (material designation per material number, for milling cutters only).
- Perforex LC variant: only Number, Drill type (undefined / thread cutter) and Diameter (positive whole number) for thread cutters.
- Small-outline rules of MFG-005 apply to the BC and Steinhauer tables.
**Acceptance:** Entering "3.5" as diameter or a positive Z low is rejected.

### MFG-009 Tool selection and fallback behavior `[ext]`
**Shall:** Seized Schematic shall define what is exported when the machine lacks the exact tool.
**Details:**
- Group "Drill holes" (not for Perforex LC): "Use a different drill" with choice next smaller or next larger; "Mill larger drill holes" with a diameter limit above which holes become milled round cut-outs.
- Group "Thread": "Drill only core hole" (thread finished manually later) or "Use different thread cutter" with choice next smaller / next larger.
- Applies to all NC machines; substitutions are counted as alternative exports in the summary.
**Acceptance:** Missing 7 mm drill with "next larger" set and 8 mm present exports an 8 mm hole.

### MFG-010 Fin (bridge) settings for milled rectangles `[ext]`
**Shall:** Seized Schematic shall automatically subdivide long milled rectangular cut-outs with fins so that cut-out pieces stay held.
**Details:**
- Settings for default outlines (BC): fin width (default 1 mm); one fin when edge length exceeds 100 mm; two fins above 250 mm; three above 500 mm (all defaults, editable).
- Fins are produced on rectangles only if the shorter side is at least 20 mm. For chamfered/rounded rectangles, if the straight length (side minus chamfer or fillet) is less than fin width plus twice the cutter/pilot diameter, the number of fins on that side drops (3 -> 2, 2 -> 1). If fins are requested on both parallel sides only (one per side) and none on the other sides, two fins are in fact made per the correction rule to prevent the piece from dropping out.
- *Rework fins* (BC, rectangular outlines only, not user outlines): the export emits two drilling patterns per field — the first mills with fins on an outline reduced by the *reworking thickness* (default 0.00 mm), the second traces the exact outline only at the places where fins remain (cutter leaves the material between fins in rapid traverse). Also usable for finish-grinding the breakpoints. *Suffix for rework programs* (default "_NA") is appended to rework program and contour names and must agree with the machine software if set there too.
- For the "from 1.9x" format with rework active and thickness 0: option *M50 function* (machine automatically finishes fin remnants at the middle of each edge by approaching diagonally outside the outline in rapid traverse; requires Z high of at least 6 mm) and option *Do not generate rework program* (rework integrated into milling program; unnecessary with machine programming software from version 1.9.2.74).
- Steinhauer fins tab: same width/count thresholds and the same chamfer/rounding rules, shown as "settings for chamfered and non-orthogonal rectangles".
- Perforex LC fins tab: fin width default 0.1 mm, fin height default 2 mm, same count thresholds (100/250/500 mm).
**Acceptance:** A 300 mm side with default thresholds gets two fins; with 120 mm it gets one.

### MFG-011 Perforex field-description mapping `[ext]`
**Shall:** Seized Schematic shall let the user map machine-software data fields to Seized Schematic properties for BC and LC exports.
**Details:**
- Table columns: Field (machine-software field), Generate from (Automatic = legacy behavior; Properties = from a property format), Formatting (property format elements chosen in a format dialog).
- Fields and maximum character counts (machine software "from 1.9x" / "up to 1.9x" / DOS): Order name 255/32/25; Order customer 255/32/-; Order comment 64/64/50; Main program name 255/32/25; Main program customer 255/32/25; Main program comment 1 64/64/35; Main program comment 2 64/64/35; Raw panel name 255/32/25; Raw panel manufacturer 255/32/-; Raw panel comment 64/64/35; Part/variable part name 255/32/25; Part manufacturer 255/32/-; Part comment 64/64/30. ("-" = field not available.) Values longer than the limit must be truncated or reported.
- Example mapping: project name -> main program name.
- Outline prefix applies to automatically generated part names.
**Acceptance:** Map project name to main program name in the DOS format; a 40-character name is limited to 25.

### MFG-012 Perforex LC / Secarex (laser) scheme `[ext]`
**Shall:** Seized Schematic shall provide an NC export for the Rittal Perforex LC laser center and Secarex AC 18.
**Details:**
- Tabs: General, Tools, Tool selection, Fins, Field designation (Drill exceptions as in other NC exports).
- General: *Distance start hole* (laser pierce point offset inwards from the cut edge; the laser pierces there, runs the outline, returns to close; default 1.5 mm); *Prefix* default "LC_"; *Extent* (Perforex / Secarex / both, as MFG-007); output directory; file names from properties; subdirectories (none / from properties); material number table with up to 10 numbers (defaults steel, stainless steel, aluminum).
- Tools tab limited to thread cutters (MFG-008); tool selection without the drill-holes group (MFG-009); fins per MFG-010; field description per MFG-011.
- Export dialog identical in structure to MFG-007.
**Acceptance:** Export with start-hole distance 3 mm; the pierce points are offset 3 mm from the contour.

### MFG-013 Steinhauer machine scheme `[ext]`
**Shall:** Seized Schematic shall provide an NC export for Steinhauer ModCenter machines.
**Details:**
- Tabs: General, Tools, Tool selection, Fins, Drill exceptions.
- General: *Format*: CNC with decimal point or with decimal comma; output directory (must be reachable from the machine workstation); file names (consecutive number `<n>.CNC`, item designation `<designation>.CNC`, from properties); subdirectories (none / project structure / properties).
- Tools per MFG-008; fins per MFG-010; small-outline rules per MFG-005; drill exceptions supporting program replacement (e.g. circular-milled threads, see MFG-004).
- Export dialog: Machine, Output directory, Target file (CNC).
**Acceptance:** Format "decimal comma" writes 12,5 rather than 12.5.

### MFG-014 NC-DXF export (and DXF output scheme shared with copper) `[ext]`
**Shall:** Seized Schematic shall export machining data as DXF with configurable layers, colors and element representations.
**Details:**
- Content: geometry of items and coordinates for drill holes, threads, outlines. The same scheme dialog and tabs serve the copper DXF export (MFG-033); the NC variant additionally has a Drill exceptions tab.
- DXF general tab: AutoCAD version of the output; code page (default Windows ANSI 1252); output directory; file names (consecutive number, item designation, from properties); subdirectories (none, project structure, properties).
- Items tab: *Display field* (field drawn as rectangle; off = field not drawn but content still exported), layer name and color; *Generate item silhouettes* (spatial outline of 3D items in addition to base outline/extrusion path; off reduces data), layer and color; copper only: *Export bending lines*, *bending extents*, *bending notes* each with own layer and color.
- Drill holes tab: *Export as circle* (circle with center), layer, color; *Export as text* (diameter text, optional prefix), layer, color, prefix; *Export mode*: always as hole (position by circle center, diameter in the text at the center), always as outline, or small holes as holes and large as outline with a *diameter limit value*.
- Thread tab: export as circle / as text with layers, colors, prefix; *Export with*: core hole diameter or nominal diameter (core hole values per the DIN 13-1 standard).
- Outlines tab: *Export outlines* (milling outlines on own layer), layer, color.
- The layer names defined here are reused when importing DXF for drilling-pattern creation (MFG-039).
- Export dialog: Machine, Output directory, Target file (DXF).
**Acceptance:** With "small as hole, large as outline" and limit 20 mm, a 25 mm hole appears as an outline and a 10 mm hole as circle plus text.

### MFG-015 Drilling template (1:1 PDF) export `[ext]`
**Shall:** Seized Schematic shall export item-specific drilling patterns at 1:1 scale as PDF for printing and manual drilling.
**Details:**
- PDF contains positions of drill holes, threads and outlines; printed on plotter/large-format printer and laid on the panel.
- Export dialog: Machine (default "Default"), Output directory, Target file (PDF).
- General tab: *Edges* — minimum distance of the pattern geometry from the template edge (Top/Left/Right/Bottom); output directory; file names (consecutive number `<n>.PDF`, item designation, from properties); subdirectories (none, project structure, properties).
- Labeling tab: dimension text prefixes (editable, language dependent defaults): drill diameter "D", thread diameter "M", width "W", height "H", chamfer "X", fillet radius "R", hexagon edge "a", octagon edge "a".
- Drill exceptions tab as MFG-004.
**Acceptance:** Printing the PDF at 100% overlays hole positions within 0.5 mm on the panel.

### MFG-016 Machining export procedure `[ext]`
**Shall:** Seized Schematic shall guide configuration and execution of an NC export in the same way for all machines.
**Details:**
- Configure: open the company machining settings for the machine type, choose or create a machine, edit tabs, OK; the machine then appears by name in the export dialog.
- Export: select panel/items in the navigator or layout space, choose the export, select machine, material (where applicable) and output directory, OK; result files appear in the output directory.
- Differences between machine types are only the settings and file formats.
**Acceptance:** Machine created in settings is selectable in the export dialog immediately without restart.

### MFG-017 2D drilling view (model view for NC data) `[ext]`
**Shall:** Seized Schematic shall provide a 2D drilling view placeable on a graphics page that shows NC relevant data of base items and can be dimensioned and kept up to date.
**Details:**
- Content: drill holes, threads, cut-outs, drilling patterns and outlines of base items (mounting panels, doors, sheets, profiles) and mounted parts. Project-internal document available throughout editing; used to compare released manufacturing data with the current layout before production.
- Insert: pick two corners of the area on a page, then fill the dialog. Preconditions: layout space containing NC-relevant base items with patterns/cut-outs/outlines.
- View tab: unique *View name* (no duplicates), *Description* (multilingual), *Layout space* (one per view; defaults to first main layout space), *Basic items* (object selection; may be lower hierarchy items such as mounting surfaces; if the selection has no NC surface, the next higher item with one is added), *Scale setting* (Automatic = standard scale series fitting the area; Fit = any whole-number scale 1:x fitting the area; Manually defined with scale "1:x"), *Item labeling* scheme, *Rotation* (0/90/180/270 degrees counterclockwise; border not rotated; texts rotate with content except right-reading property texts which turn -90 degrees), *Automatic dimensioning* scheme, *Apply viewpoint to mounting surface* (oblique items drawn orthogonally relative to their mounting surface so dimensions are real), *Display item silhouettes* (off = faster, poorer item depiction), *Legend form*, *Suppress generation of the cut-out legend*, *Frozen*.
- Other tabs: Display (font size, alignment, text-box width/height); Rectangle (border start/end points, width); Format (border format).
- Manager dialog (reports tab): tree Drilling views > layout spaces > views > pages; context actions Update (re-sync with layout), Delete drilling view (all below the node), Open page (only on view nodes; closes dialog); property grid with *Frozen* (blocks updates so versions can be documented) and *Edge width* (fixed physical line width, e.g. 0.5 mm, scaled with zoom and respected in PDF export); Update button. Views do not update automatically.
- Items and holes can be dimensioned.
**Acceptance:** Move a device after inserting a view; the view is unchanged until Update; a frozen view stays unchanged after Update.

### MFG-018 Cut-out legend report `[ext]`
**Shall:** Seized Schematic shall generate a table report of the cut-outs shown in 2D drilling views.
**Details:**
- New report type "Cut-out legend", output as new report page or manual placement as embedded report in an existing page (analogous to the enclosure legend). Needs a form for this report type configured in the output-to-pages settings; the view's "suppress legend generation" must be off.
- Columns include cut-out type (drill hole, rectangle, slotted hole, ...), X/Y coordinates of handles, size and other main data. Covers manually inserted cut-outs and those from drilling patterns.
- Filter settings dialog before placement; the legend hangs on the cursor for placement.
**Acceptance:** A view with 3 drill holes and a rectangle produces a 4-row legend.

### MFG-019 Enclosure-machining export via AutomationML `[later]`
**Shall:** Seized Schematic shall export manufacturing data for enclosure machining as an AutomationML file for an external production-planning program.
**Details:**
- Target: Rittal RiPanel Processing Center. Preconditions: open project with at least one layout space with 3D mounting layout; project selected in page navigator.
- Parts whose generic product group is "Undefined" or "Process engineering" are never exported.
- Dialog: Scheme (with "[...]" settings), Output directory, Target file (overwrite query).
- Scheme (General): output directory (default is the data/export folder), file names (from properties only), subdirectories (none / from properties with directory separator).
**Acceptance:** Export of a project with a process-engineering part omits that part.

### MFG-020 Production-assistance package export `[later]`
**Shall:** Seized Schematic shall export layout-space data into a package for a web application that guides rail, duct and wiring assembly.
**Details:**
- Package (compressed archive) holds the properties of the chosen layout spaces and schematic pages (all or a selection), all routed-connection information, and per layout space an AutomationML file of all part placements and a 3D graphics file.
- Preconditions: layout space navigator open, rails/ducts/devices placed, routing connections created.
- Dialog: Source (project name, read-only), package file name, output directory (folder chooser), checkbox "apply to entire project" (otherwise only layout spaces selected in the navigator).
**Acceptance:** With one layout space selected and the checkbox off the archive contains one layout space.

### MFG-021 Copper engineering: overview and workflow `[ext]`
**Shall:** Seized Schematic shall support design of bent copper rails inside the enclosure model.
**Details:**
- Capabilities: individually shaped forms; flat and edgewise bending; length and angle changes with automatic bending-position insertion/shifting by direct manipulation; manufacturing data to NC machines; standardized rails flagged *Prefabricated* to lock modification.
- Workflow: draw a form in the outline editor; place "busbar (bending)" with part, form, bending radius, bending style; modify length/angle/bending positions to suit the enclosure (unfolded total length continuously recomputed); copy/rotate/move; place further rails (forms bundles); copper mounting list; unfold (accounting for bend radii and material stretch/compression); export to machines.
**Acceptance:** End-to-end: form -> placed rail -> edit -> unfold -> export succeeds.

### MFG-022 Form for bent copper rails `[ext]`
**Shall:** Seized Schematic shall let users draw forms (paths) that define bent rail shapes.
**Details:**
- A form is the path along which a rectangular cross-section is swept; only rectangular cross-sections are supported. Created in the outline editor as a separate file type; only lines and polylines allowed; must form a continuous chain without branches or double junctions; a check command verifies this and is run automatically when closing.
- Creation: new form -> choose folder and name (file type fixed); properties dialog opens with grid preset to 4 mm; origin shown as red circle at bottom left of the drawing; the first line should start at the origin because the origin becomes the handle (insertion point) of the placed rail.
**Acceptance:** A forked polyline fails the check.

### MFG-023 Copper rail parts and prefabricated flag `[ext]`
**Shall:** Seized Schematic shall define rails for bending in the parts database and allow locking placed copper items.
**Details:**
- Location: mechanics > component > busbars > rail. Required: part number, designation; cross-section from *Width* and *Depth* (mounting data > dimensions) or from an assigned 3D macro; function definition "busbar", item designation "busbars - general".
- A part with a user-defined extruded outline instead of width/depth cannot be used for bending (error at placement).
- *Delivery length* (technical data): the form cannot extend past it; a message tells the user to connect another rail. Length-extension also stops at it.
- Per-placement boolean *Prefabricated* (settable in a macro): when on, length, angle and bending positions cannot be changed; off re-enables editing.
**Acceptance:** A prefabricated rail rejects "change length".

### MFG-024 Place busbar (bending) `[ext]`
**Shall:** Seized Schematic shall place bent busbars with part, form, radius and bending style.
**Details:**
- Dialog fields (all three required): Part number (filtered part selection of busbar rails; with an assigned 3D mounting macro the macro supplies dimensions, form and radius; otherwise width/depth), Form (file selection, only needed if no macro), Bending radius (editable drop-down with history). Option Flat bending (bends around the width edge) or Edgewise bending (bends around the depth edge; needs a much larger radius).
- Bending radius also drives the bending-table lookup and machine tooling.
- Placement: item hangs on the cursor at the form's origin handle; moves over mounting surfaces with 3D snap points; the surface under the cursor activates and the rail aligns parallel to it. Context actions: placement options (offset), turn around mounting position by 180 degrees (to place on rear sides). Key N forces a new bundle. Each straight segment surface of a placed busbar is a mounting surface for further rails.
**Acceptance:** Place a rail near a vertical surface; it rotates parallel to it.

### MFG-025 Copper bundles `[ext]`
**Shall:** Seized Schematic shall group placed copper items into copper bundles.
**Details:**
- Every copper item belongs to exactly one bundle, shown in the layout space navigator under "Copper bundles" (name + number) with member busbars beneath. First bundle is auto-activated; subsequent placements join the active bundle; existing bundles can be activated by hovering or explicitly; with no active bundle a new one is created.
- Property "Copper bundle" on the item (object-selection dialog, "New" creates and activates a bundle).
- Show/hide separately via navigator (Show > Copper).
- Click selects the bundle; Shift+click selects a single rail. Delete removes the selected bundle; Shift+select + Delete removes one rail.
- Bundle tab: Name (shown in navigator), full device tag (structure identifiers editable), Description (usable in reports), further properties group. Busbar tab: displayed DT (auto-numbered if enabled), full DT, Item (from function definition), Function definition (changeable), Copper bundle, properties.
- Behavior on edit: Move: item joins the active bundle; items from several bundles moved together form one bundle; a whole bundle stays intact. Copy/cut/paste: always new bundles. Duplicate: same activation rules as placement; whole bundles give new bundles. Unite: converts to ordinary part placement removed from bundle.
**Acceptance:** Copy a bundle of two rails; the pasted rails form a new bundle.

### MFG-026 Editing placed copper rails `[ext]`
**Shall:** Seized Schematic shall let users reshape placed copper rails directly in the 3D view.
**Details:**
- Special functions: change length, change angle, change bending positions, new bending position; ordinary functions also apply (delete, copy/paste, cut, move, duplicate, properties, unite, rotation about an axis); all work for flat and edgewise bending; design mode can select a handle.
- Change length: green arrows at modifiable leg ends; drag or type a positive/negative length; limited by delivery length when extending.
- Change angle: green dots at bends; rotate leg end or type angle.
- Change bending positions: arrows on both sides of every corner and on every segment; picking a corner moves it toward the clicked leg; picking a segment moves the whole segment along the arrow; start and end points stay fixed; several elements may change at once.
- New bending position: a cuboid cursor snaps to surfaces of straight segments (blue line when touching). Flat bends are inserted via top/bottom surfaces in isometric view; upright (edgewise) bends via side surfaces; both on one rail allowed (multi-axis). Click the fixed end, click the position, type bending angle, type radius and press Enter; tool stays active for more.
- Prefabricated items are not editable.
**Acceptance:** Insert a 90 degree bend at 200 mm; the unfolded length updates.

### MFG-027 Drilling-pattern inheritance between copper items `[ext]`
**Shall:** Seized Schematic shall propagate cut-outs between overlapping copper items automatically or on demand.
**Details:**
- Automatic: with user setting *Automatic multiple cut-out* on, a rail placed on another rail's mounting surface receives cut-outs lying in the overlap (sets the placement's "multiple cut-out possible" property). Items must be parallel and the holes fully covered. Inheritance ends when items are separated by move/delete.
- Manual: edit command "Update multiple cut-outs" with source selection (copper items only) and target mounting surface (highlighted with snap points and coordinate system); intermediate items in the same bundle also receive the pattern if all are parallel; target selection stays active for more surfaces.
- Update: user setting *Automatically update multiple cut-outs* recalculates after each modification (can slow large projects; then disable and use the manual command, which recalculates the whole layout space).
**UI:** User settings page "Copper bending" with the two checkboxes.
**Acceptance:** Drill a hole in rail A, place B on top; B shows the hole; delete A and the hole is gone from B.

### MFG-028 Bending tables `[ext]`
**Shall:** Seized Schematic shall maintain bending tables that give length corrections per material thickness, bending radius and angle.
**Details:**
- Company scheme setting. Material thickness selector (initial only 10.00 mm with minimal table: radius 1.00 mm, one angle row, correction 0.00 mm); add/edit/delete thicknesses (positive values > 0; deleting removes its table). A new thickness gets a new empty table.
- Table: columns = bending radii, rows = bending angles, cells = adjustment in mm (default 0.00). Menu: new/change/delete bending radius (> 0); new/change/delete bending angle (> 0; new angle fills cells with 0.00). Deleting removes the entire row/column.
- Lookup: for an angle between table angles the next-higher one is used.
- After table changes, unfold data is recomputed on export but views do not refresh automatically; the user must update part placements, model views and copper unfolds.
- Tip: missing angle/radius combinations are shown in the Bending positions tab and can be added.
**Acceptance:** With rows at 90 and 120, a 100 degree bend uses the 120 correction.

### MFG-029 Unfolded length and bending positions `[ext]`
**Shall:** Seized Schematic shall compute and display the unfolded total length of each copper item and allow per-bend radii.
**Details:**
- Total length is computed on placement and after each change from geometry plus bending-table corrections, stored in the part reference data (like a duct length).
- If the table lacks the material thickness/radius/angle, no length can be computed; the Status field on the Bending positions tab says so; after fixing, run "update part placement".
- Bending positions tab: list of bends; Bending angle (read-only); Bending radius (editable); Status text (in table or not; angle matched upward counts as in table).
**Acceptance:** Radius with no table entry shows a status and no length; adding the entry and updating yields a length.

### MFG-030 Copper unfold view `[ext]`
**Shall:** Seized Schematic shall create 2D unfold views of single copper items as the manufacturing basis for bending.
**Details:**
- Unfold: top view of the item before bending, outer outline a rectangle (width x unfolded length), bending lines (solid), bending extents (dotted), bending notes (direction, angle, radius as text on lines), an arrow at lines of edgewise bends marking the bend side. Dimensionable and labelable; supports move content, center content, update, freeze.
- Create: page open, bending table available; Insert > Copper unfold; two corner clicks; dialog tabs View, Display, Format as for drilling views.
- View tab: View name (unique), Description, Layout space, Basic item (a copper bundle or busbar only; lower hierarchy objects not permitted), Scale (Automatic / Fit / manual 1:x with drop-down), Item labeling, Rotation (as MFG-017), Automatic dimensioning, Show drilling pattern, Show bending lines, Show bending extents, Show bending note, Edge width.
- Managed in the same manager as drilling views (copper unfolds list).
**Acceptance:** Unfold of a two-bend rail shows two lines, two notes, and one rectangle.

### MFG-031 Copper in mounting lists `[ext]`
**Shall:** Seized Schematic shall include copper bundles and items in mounting-list reports.
**Details:**
- A bundle with property *Create mounting list* on (available for all 3D objects except mounting surfaces) is evaluated; the list shows all contained copper items, sorted by legend item by default.
- Form: from the output-to-pages settings for the mounting-list form type; placeholder texts shared by header and data area.
- Layout space navigator filters can use the property to find devices flagged for mounting lists.
**Acceptance:** A flagged bundle of three rails yields three list lines.

### MFG-032 Copper NC export (XML) `[ext]`
**Shall:** Seized Schematic shall export unfolded copper items as XML for bending/punching machines.
**Details:**
- Content: software version notes, project information, material, rail dimensions, bendings, punched holes.
- Preconditions: current bending table; unfolds exist for selected items; unbent rails with busbar function are also exported for sawing.
- Dialog: Machine, Output directory, Target file (XML; disabled for multiple files), Material (free short text, may be empty, default "Cu").
- Scheme tabs: General (output directory, file names from consecutive number / designation / project properties, subdirectories none / project structure / properties); Item (Material default "Cu"; *Generate item name for export* — name under which steps are stored on the machine, by consecutive number / designation / properties; *Tool list*: XML file from the machine maker listing available stamping tools; any machining without a suitable tool is not exported).
**Acceptance:** A hole with no matching stamping tool is missing from the XML and reported.

### MFG-033 Copper DXF export `[ext]`
**Shall:** Seized Schematic shall export the copper unfold graphically as DXF.
**Details:**
- Content: rectangle (width x unfolded total length), bending lines, extents, notes, all mechanical cut-outs.
- Dialog: Machine, Output directory, Target file (DXF; active only when an unfold exists for the selection).
- Scheme uses the DXF tabs of MFG-014 (general, items incl. bending groups, drill holes, thread, outlines; no drill exceptions).
**Acceptance:** Disabling "export bending notes" removes text from the output.

### MFG-034 Device and routing-connection import: principle and field assignment `[ext]`
**Shall:** Seized Schematic shall import device lists and wiring lists from external sources to build a panel layout and unrouted routing connections.
**Details:**
- Sources: delimited text (txt, csv Unicode, asc) and spreadsheet (xlsx, xlsm). Two independent imports: devices (creates devices with unplaced functions, listed in device/3D navigators and draggable into the layout if a mechanical part or a part with dimensions/macro is assigned) and routing connections (creates unrouted routing connections when source and target both exist; routed later from the connection navigator).
- Field assignment scheme (project settings; "Default" predefined) maps source columns to properties. Required mappings: full device tag (so main functions are created); part number (index) to give the function definition (first function template of the part, or the part's macro when the project option "consider macro when generating devices" is on); alternatively a direct function definition. Terminals/plugs with equal tag are distinguished by terminal/pin designation; with parts they become main terminals; multi-level terminals via a level property (even without parts); auxiliary terminals created where level but no part exists. Connections require source and target (and optionally full tag, which creates a cable connection); default function definition for created connections is "conductor/wire", overridable by mapping.
- Alternative part matching when part numbers are unknown: devices — order number and/or type designation; connections — connection color/number and/or cross-section/diameter.
- Connection point designations (all) in source use a paragraph-sign separator between values (e.g. a¶b¶c¶b).
- Part assignment order: identical part number found -> auto; unknown number shown bold, then "Assign part" tries other properties; otherwise manual selection via "[...]".
- Field assignment dialog table: Status (scheme-only row ignored at import and deletable / found in source), Column number, External data field name (absent when no header row), Property (selectable). Toolbar: new row (activates an unassigned source field) and delete. Scheme selector with toolbar. Not all columns exist for IFC property import (no status/field name; properties fixed).
**Acceptance:** Import a csv with tag and part number only; unplaced devices appear.

### MFG-035 Import and synchronization procedure `[ext]`
**Shall:** Seized Schematic shall compare imported data with the project and apply user-selected actions.
**Details:**
- Dialog "Import device data" / "Import connection data": Type of data source (text / Excel), Data source, Field assignment scheme; connections also: Designation for 'internal' (default "Internal") and 'external' (default "External") — text written to terminal properties to say which side of a terminal the wire attaches to.
- Select data source dialog: File, Table (Excel only), Number of headers (rows skipped), Data field name in row, Separator (text only: blank, tab, other string).
- Synchronize dialog: two table areas (source: row, part number, further columns; project: status, action, full tag, part number, further columns; column set configurable). Filter by properties and by status (All default, Changed, Identical, New, Additional).
- Status/action: New -> Import or None; Identical -> None; Additional (only in project) -> Delete or None; Changed -> Apply change or None; Invalid (connections only) -> None, not imported. Changed cells have dark-gray background with a tooltip of project value. Identical but grayed rows with no action: source cell contains stray blanks/tabs.
- "Assign parts" context action fills part numbers automatically using order number / type designation etc.
- Execution applies chosen actions on OK. IFC-property import shares the data-source and field-assignment dialogs.
**Acceptance:** Delete action on an "Additional" device removes it from the project.

### MFG-036 Drilling patterns from machine NC files `[ext]`
**Shall:** Seized Schematic shall create drilling patterns and user outlines from Perforex/Secarex files.
**Details:**
- Accepted: item files, variable-item files (each produces a drilling pattern for one item — not whole panels), outline files (each produces a user-defined outline with an NC record already attached).
- Dialog "Generate drilling patterns/outlines": Machine (Perforex/Secarex scheme supplying drill type and diameter), Directory for outlines (NC data) (default macros folder); runs in a macro project.
- Outline caveats: check in outline editor (closed outline, pilot hole position at rectangular cuts, NC record, rounding count); outlines that equal standard types should be replaced by the standard drill type; round milled outlines get no automatic NC record (start points only on straight segments) so they should be modeled as drill/thread holes.
- After import, add a drilling pattern in the parts database whose cut-out type is a user-defined outline pointing to the generated outline.
**Acceptance:** Importing an outline file creates a file in the macro folder.

### MFG-037 Drilling pattern frames `[ext]`
**Shall:** Seized Schematic shall provide frames that delimit which graphics belong to one generated drilling pattern.
**Details:**
- Only insertable in a macro project; drawn as rectangle or polyline (like a macro box). All objects whose bounding rectangle lies inside belong to it. Origin default bottom-left; all positions in the generated pattern are relative to it; a "move origin" action changes it.
- Tab: Name (editable only in macro project; used as pattern file name, required), Description (becomes pattern description), Subdirectory for outline (NC data) (where outline NC files are written, default macro folder, path variables), Manual object assignment (checkbox; then select objects and use "assign objects" action; unticking restores automatic membership), Point of origin group (Active toggles custom origin; X/Y position editable when active; special symbol shown). In a schematic project these fields are mostly read-only.
**Acceptance:** Moving the origin shifts all generated coordinates.

### MFG-038 Drilling patterns from DXF/DWG and graphics `[ext]`
**Shall:** Seized Schematic shall create drilling patterns from CAD drawings or from drawings made in a macro project.
**Details:**
- Steinhauer CNC files cannot be read directly; export from the machine software to DXF/DWG, import, then frame. Any CAD source can be used.
- Needs an import scheme mapping CAD layer names to four reserved drilling-pattern layers: items, drill holes, threaded holes, outlines (layer names configured in the NC-DXF settings). Import scale factor must be 1.
- Steps: import file as page or insert as graphic; break up blocks; confirm outlines closed; insert frame; fill name/description/directory; run "generate from macro project" for whole project or selected frame.
- Graphical definition without import: 1:1 page; draw item outline and holes; assign layers (item outline -> items layer; all drill holes -> drill-holes layer; threaded -> thread layer; user outlines -> outlines layer); frame; generate. Result shown in top view in parts management.
**Acceptance:** A circle on the thread layer becomes a thread cut-out.

### MFG-039 Design space exchange: import `[later]`
**Shall:** Seized Schematic shall import enclosure geometry from external 3D CAD as a protected design space.
**Details:**
- Input: STEP files (protocols AP203 and AP214 only). Dialogs: Design space import (Source read-only, Scheme with settings button); Define items (per imported 3D object: preview, item description from CAD, function definition, item, placement area for the enclosure).
- User settings Import tab: Degree of detailing (five-step slider low-medium-high; low = faster/rougher roundings). Function-definitions tab: table CAD designation -> function definition -> item; defaults used in the define-items dialog and overridable.
- The geometry becomes a separate layout space with an enclosure node and un-nested items; enclosure gets function "enclosure" automatically. Mounting surfaces and field sizes are generated automatically (field = bounding dimensions); the enclosure must stand upright with doors facing front or surfaces may not be generated. Imported geometry is partially protected: properties editable, items not movable/deletable.
**Acceptance:** A STEP AP214 enclosure imports with mounting surfaces on its panels.

### MFG-040 Design space exchange: export `[later]`
**Shall:** Seized Schematic shall export a designed layout space back to external CAD.
**Details:**
- One STEP file per placed part and one XML file per layout space containing all objects (imported, added, auto and manual cut-outs), each placement referencing its STEP file. CAD-side add-ins (not part of Seized Schematic) read it.
- Settings (user, Export tab): output directory (default mechanical models folder); XML: file names (consecutive number / layout space name / properties), *3D mounting data* on/off, *NC data* on/off; STEP: file names, format version (AP203; AP214 CD, DIS or IS), *Auxiliary elements* (routing paths, ranges, wiring cut-outs, restricted cut-out/placing areas, cut-outs exported only when ticked), *Routing connections* export, simplified representation (terminal strips as blocks; 3D macros/rails/ducts as cuboids).
- Dialog: Source (read-only), Scheme, Output directory. Exports the design space selected in the navigator.
**Acceptance:** Each placed part gives one STEP file referenced in the XML.

### MFG-041 Thermal design views `[ext]`
**Shall:** Seized Schematic shall provide visual thermal-design aids on 3D placements.
**Details:**
- Four views, each toggled in a "thermal design" group: airflow directions; optimally air-conditioned areas; reserved areas that depend on airflow; power dissipation density. First three need extended parts data from the climate-component maker (via the parts catalog portal) and show only on those components; density works for any device or terminal with a max. power dissipation value.
- Airflow arrows: cold blue, warm red, at inlet/outlet openings; moved to air-guidance accessories (duct, cover plugs) placed in the flow channel.
- Optimally air-conditioned area: reach of the cold air; heat-producing parts should lie inside.
- Reserved areas: per airflow direction, to be kept free; shape changes with accessories.
- Density: max power dissipation divided by placement surface, shown as five color classes. Power entries need unit.
**Acceptance:** A 100 W device on a small footprint is colored in a higher class than on a large footprint.

### MFG-042 Total power dissipation calculation `[ext]`
**Shall:** Seized Schematic shall compute per air-conditioning field the total power loss of devices and busbars.
**Details:**
- Inputs, project: voltage, frequency, simultaneity factor (default 0). Enclosure/mounting panel: air-conditioning field number, max/min external and internal temperatures, installation situation (e.g. single housing free-standing). Part: max power dissipation (W). Placement: optional simultaneity override. Busbar part: delivery length, cross-section, material, conductivity at 20 degC (e.g. 57 MS/m copper), temperature coefficient (e.g. 0.004 1/K; some filled from the material). Busbar placement: operating current.
- Device: actual loss = max power dissipation x simultaneity factor; stored in the device power dissipation property of the placement.
- Busbar: resistance per meter at 65 degC mean temperature R = (1/(sigma x A)) x (1 + alpha x 45 K) with A in mm2, sigma in MS/m; loss P = I squared x R x length in m, with the length from the placement's length property; result stored in same property as devices.
- Total per field = sum of devices and busbars; written to the project property "total power dissipation for air-conditioning field n".
- Command: choose layout space, "calculate total power dissipation"; dialog lists fields of the opened layout space (checkbox "display all fields in the project" adds other layout spaces); unchecked fields are excluded. Available when an enclosure or mounting panel has a field number.
- Disclaimer: results are orientation values; the assembly manufacturer must verify the cooling solution; data correctness is the user's responsibility.
**Acceptance:** 800 A through 1 m of 40 mm2 copper at 65 degC gives the formula result and a project total.

### MFG-043 Power-dissipation distribution check `[ext]`
**Shall:** Seized Schematic shall flag uneven heat distribution inside an air-conditioning field.
**Details:**
- Check run (scheme for panel engineering) on a selected field: split virtually into upper and lower half; if one half carries at least 25 percent more loss than the other, report message "unequal power dissipation layout in air-conditioning field <x> (power dissipation center: <y>)". Preconditions: simultaneity factor set, device power dissipation present, placements assigned to the field.
- Remedies: move placements or add air-guiding accessories.
**Acceptance:** Put all loads in the top half; the message appears with the center named.

### MFG-044 Climate-control solution hand-off `[later]`
**Shall:** Seized Schematic shall hand the enclosure over to an external climate-sizing tool for suitable enclosure types.
**Details:**
- Interface to Rittal RiTherm for VX, TS, CS enclosures: requires a layout space with at least one enclosure; the tool verifies prerequisites, user starts calculation; result cooling/heating devices are downloaded from the parts catalog portal, placed in the layout space, and documentation for machinery compliance can be fetched.
- Only voltage and frequency come from the project; temperatures are entered there; the tool's zones correspond to air-conditioning fields (defined by physical/virtual partitions). By default the tool computes loss from per-component power and simultaneity data; alternatives: derive from target internal/ambient temperature, or type in the total computed by Seized Schematic (not auto-transferred).
- Thermal design supports IEC 61439 oriented planning.
**Acceptance:** Command disabled without an enclosure.

### MFG-045 Total enclosure weight `[ext]`
**Shall:** Seized Schematic shall calculate the actual total weight of each enclosure.
**Details:**
- Total = enclosure weight + all parts placed in it (any trade) + length-variable items (weight from actual length) + routed connections (weight per length x actual length). Part data: "weight (full)" (filled from the "weight" input on saving the parts database), "weight/length" for connection parts.
- Command "calculate total enclosure weight" processes all enclosures in the project; result in the enclosure's placement property "total weight" (usable in reports/exports). Connections must be routed first.
- Procedure: verify weights in parts management, fill missing, close and confirm parts-data synchronisation.
- Two check runs: parts in an enclosure without weight; weight not yet calculated or changed since last calculation.
**Acceptance:** Enclosure 40 kg + two 2 kg parts + 3 m cable at 0.1 kg/m = 44.3 kg.

### MFG-046 Free routing and editing of pipings `[ext]`
**Shall:** Seized Schematic shall route fluid pipings freely in the layout space and let users reshape them.
**Details:**
- Chain: fluid items and screw connections on multi-line fluid schematic, pipings defined (as a pipe function with a connection definition point, or as piping definition function, each with own device tag), items placed in layout space with screw connections, free routing, manual adaptation, model view, XML export, bending at the machine.
- Free routing: Edit > Route > Free routing, or connection-navigator action; pick two corners of a rectangle; the shortest route is computed, elbows are 90 degrees; collisions with other items are not avoided; results appear as 3D pipes with routing connection properties.
- Editing (change bending positions / new bending position / delete bending position, with design mode and snap): select segment (highlight, four orthogonal arrows); move along X, Y or Z by click or typed distance, neighbors adapt; elbows: move along either adjacent axis or type an angle; radius via inward arrow (drag or type), elbows with radius below the part's minimum bending radius displayed bright blue; insert elbow: segment split into thirds, middle third moves, four new elbows are created; delete elbow: replaced by straight segment.
**Acceptance:** Insert bend on a 300 mm segment; four elbows appear.

### MFG-047 Pipe-bending export `[ext]`
**Shall:** Seized Schematic shall export freely routed pipings as XML for pipe-bending machine software.
**Details:**
- Selection from layout space or connection navigator. Sawing length and bend data are calculated by the machine's software, not Seized Schematic.
- Dialog: Machine (default "Standard"), Output directory (default data/export/XML), Target file (disabled as several files result).
- Settings: output directory, file names (consecutive number, item designation, properties of layout space, connection or project), no subdirectory option.
**Acceptance:** Two selected pipes produce two XML files.
