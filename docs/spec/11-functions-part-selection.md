# Functions, Device Navigator, Devices, Part Selection and Spare Items

## Overview
This area covers the logical core of an engineering CAD project: functions (the smallest logical object, tied to a function definition), the devices that group functions under one device tag, the navigators and lists used to create, place, assign and delete them, and the machinery that attaches commercial parts to devices (part selection, device selection, synchronization with the parts database). It also defines "spare" (unplaced) items: functions and pools that exist in project data without any graphical placement. Logic and graphics are kept strictly separate: the function definition carries behavior, the symbol carries only drawing. Everything else in Seized Schematic (reports, numbering, cabling, terminal strips, PLC, panel layout) consumes the objects defined here.

## Concepts and data model

### Core entities
| Entity | Description |
|---|---|
| Device | Logical electrical or fluid-power (hydraulic/pneumatic) unit identified by a device tag (DT) such as M1, K1, X1, XS1, W1. All functions with the same DT belong to one device. |
| Item | Physically indivisible part of a device (motor, terminal, male-pin plug, auxiliary block, cable). An item normally corresponds to one part number and may be drawn on the mounting panel. Items only matter for parts management and defined devices, never for logical behavior such as copy, delete or "use existing". |
| Function | Smallest logical unit in the data model. Belongs to exactly one item/device, has exactly one function definition and an embedded set of connection points. Is either a main function (represents the main item; parts are entered here) or an auxiliary function. |
| Component | A function that is represented by a symbol on a page. One component carries exactly one function. Placed function = component. |
| Unplaced function | A function without any symbol; stores no graphical data (no symbol, line data, property positions). Can be edited, connected and wired. |
| Function definition | Library entry giving a function its default behavior: name, description, number of connection points (fixed, zero, or variable "n"), report behavior, attributes, per-connection-point logic, up to 10 connection-point designation recommendations and 10 description recommendations. |
| Function template | Row stored in a part that defines a minimal identifying set of properties of one function of the device (function definition, connection point designation, terminal designation, index 1, index 2, technical characteristics, plus others). No graphics. Belongs to the part, not the project. |
| Device definition | The set of function templates of a part; "type" of the device. Stored with the main function; its lifetime follows the main function. |
| Function pool | The complete set of functions a device may have, placed or not; made verifiable by assigning a device definition. |
| Module | A part that bundles parts belonging to several devices (with different DTs); has its own part number and may contain parts, assemblies and other modules. |
| Device group | Several functions (possibly of different trades and DTs) joined graphically and logically into one device, normally stored as a macro. |
| Part definition point | Graphic object that stores up to 50 parts at a drawing location without being a device. |
| Device list | Per-project planning list of part numbers with allowed quantities, independent of the schematic and not part of the bill of materials. |
| Stored part | Copy of a part (and its function templates) saved inside the project, independent of later changes in the parts database. |
| Scheme | Named, reusable configuration (part preselection list, data source, tree layout, deletion list, property list). |

### Function-definition library hierarchy
Trade > Area > Category > Group > Function definition. Trade = technical purpose (electrical engineering, hydraulics, mechanics ...); Area = domain within trade (coils and contacts, motors ...); Category = system behavior class and determines which extra properties exist (PLC address only for PLC functions, coil voltage only for coils); Group = basic function family (e.g. "NO contact, 2 connection points"); Function definition = specific type (e.g. power NO contact). The library is shipped with the product and is not user-extensible. Within one group all definitions are mutually exchangeable.

### Shared rules
- Function definition data are defaults only; every component may override them, and users may add further properties.
- Overlay (template matching): a non-empty template property requires the function to have exactly that value; an empty function property only matches templates whose property is also empty; an empty template property matches any function value.
- Overwrite (when a template is applied): a non-empty template property is copied onto the function; an empty template property leaves the function value unchanged.
- Cable/connection exception: if template or function potential type is a protective type (PE, PEN, shield), the other side must carry exactly the same; otherwise potential types never prevent a match.
- Placing never creates new logic when matching functions exist; inserting creates new functions.
- Deleting a function removes all its data; deleting only the placement keeps an unplaced function.
- Devices without a main function are error-flagged but handled like any other device.
- Limits: 1,000 project-level parts; 50 part numbers per main function; 50 parts per part definition point; part number identity uses the first 96 UTF-8 characters.

## Requirements

### FUN-001 Device, item, function and component structure `[core]`
**Shall:** Seized Schematic shall model devices as groups of functions sharing a device tag, with items, main/auxiliary functions and components as defined here.
**Details:**
- All functions with equal DT form one device; exactly one is the main function; parts can be entered only at the main function. Exceptions where parts cannot go on a function directly: pins, busbar connection points, connections; for terminals only main terminals may carry parts.
- A device may consist of one or several items; an item may hold one or many functions; a function belongs to one item only (e.g. an auxiliary block with two NO and one NC contacts has three functions).
- Users always place functions, never items. A placed function is a component; only one function per component.
- Function templates attached via parts appear in the device navigator under the device; templates with no matching project function are shown as free templates and can be placed, which creates the component and function.
- A project function that matches no template of the device's parts is reported by a check run (device uses more functions than its parts provide).
- Unplaced functions are first-class and listed in navigators.
**Acceptance:** Create contactor K1 with a coil, two placed contacts, one unplaced contact and one contact outside any template; navigator shows all with correct status and the check run flags the non-matching one.

### FUN-002 Function as logical unit; property inheritance `[core]`
**Shall:** Seized Schematic shall store each function as an object with a function definition, embedded connection points and per-function overrides of definition defaults.
**Details:**
- Connection points exist only inside their function; connection-point logic (potential interruption, PLC target tracking, etc.) is managed per function.
- Object becomes a function once a definition is assigned; it becomes a component once a symbol represents it.
- Definition values are defaults; any property (including connection-point logic, e.g. a terminal that does not pass signals, a change-over contact whose tracking goes to the open side) may be overridden on a single function; extra properties may be added.
- Each component can be flagged to isolate signals and thus act as a boundary for connection numbering.
- When the function definition is swapped, user-entered data (function text, DT, ...) stays; connection-point logic is replaced by the new definition's. Properties not applicable to the new definition are hidden but retained and reappear if a definition supporting them is chosen again; project compression removes them.
**Acceptance:** Swap a definition from one with a special property to one without and back; the property value reappears.

### FUN-003 Use existing function `[core]`
**Shall:** Seized Schematic shall let a user reuse an already existing function through the displayed-DT chooser in component-specific property tabs.
**Details:**
- The chooser lists DTs in the project matching the function type.
- If only the device name is selected, only the DT is adopted; all other data (function text, mounting site, ...) is ignored.
- If one specific function is selected, symbol/function data and display tabs are unchanged, but all editable properties of the chosen function are adopted except representation-specific settings.
**Acceptance:** Using an existing function with a device node adopts only the DT; with a function node adopts its editable properties but not display settings.

### FUN-004 Function definition properties and general definitions `[core]`
**Shall:** Seized Schematic shall provide a shipped function-definition library with the properties, hierarchy and general-definition behavior described.
**Details:**
- Properties: name, description, connection-point count (>=1 normally; 0 for special items such as device boxes; "n" variable, in which case only common ("n") and last-point ("z") logic can be given), up to 10 designation recommendations and 10 description recommendations.
- Definitions determine report treatment (contacts in contact image, terminals in terminal diagram, etc.) and logical flags such as signal isolation.
- Users can place definitions into parts (function templates) so that device selection later offers matching symbols.
- General definitions (e.g. "terminal, general, 2 connection points") exist in many groups, can be swapped for any exact definition in the same group, and suit a project whose parts are not yet known. In device selection a general definition matches every exact definition of its group.
- Only exact definitions should be stored in function templates.
- Replacing a definition by a different one always deletes local connection-point logic and substitutes the new definition's; local logic is kept only if the definition is unchanged (optionally kept via the "keep logic" checkbox, see dialog requirement). Editing logic on functions with a general definition is discouraged because it is wiped by later selection.
**Acceptance:** Swap "terminal, general" to a PE terminal definition; local logic edits are replaced by the PE definition's logic.

### FUN-005 Inserting functions `[core]`
**Shall:** Seized Schematic shall support four ways of adding functions to a project.
**Details:**
- Symbol-oriented: place a symbol from the insert center on an open schematic page; the symbol carries a default function definition, symbol + function form a component; properties then editable in the properties dialog.
- Macro: inserting a macro adds its components, each with an assigned definition or special logic.
- Device-oriented: choose a device (part) with function data, pick one function, pick a suitable symbol, place; the full device with all functions is created from part data.
- Navigator: pick a function (or a bare definition) in a project data navigator and add it, either placed or as an unplaced entry.
- In symbol workflows the user needs no knowledge of definitions; standard libraries already bind definitions to symbols.
**Acceptance:** Placing a library symbol creates a component whose function definition equals the symbol's default.

### FUN-006 Changing function properties and connection-point texts `[core]`
**Shall:** Seized Schematic shall allow editing the properties of a placed or navigator-created function and choosing connection-point designations/descriptions from the definition's recommendation sets.
**Details:**
- Available via Properties on any selected function; extra properties beyond the definition may be added; changes appear on the component for any property selected for display.
- A definition holds ten sets of designations and descriptions; the first designation set is the default for a new function.
- In the function category tab the connection point designation and description fields each offer a dropdown of the recommendations or free manual entry.
**Acceptance:** Pick the third recommended designation set; the function stores it.

### FUN-007 Connection point logic dialog `[core]`
**Shall:** Seized Schematic shall provide a dialog with one column per connection point to edit the function's logic model.
**Details:**
- Cells that differ from the function definition default get a highlighted (yellow) background; a context action restores the default for selected cells.
- Fields (rows of the table): symbol connection point; source/target; connection point type; cable connection point flag (used by automatic cable generation); potential type; transfer potential to; consumer/source to; target tracking (PLC) to; type of signal; pressure/control port; number of targets; saddle jumper count (terminals); internal/external (affects device connection diagrams); intrinsic safety possible; allow same connection point designations.
- Connection point types: undefined (any number of links), conductor/wire (single wire or core of a cable; cable checkbox applies), jumper (e.g. bus power jumpers, terminal jumpers; a wire may also act as jumper via a connection definition point), direct connection point (item to item: plug-in card, fuse on rail, male/female pin), optical fiber (hybrid cable member, report filter), wireless, non-electrical general (pipes, tubes, fibers), functional/software connection point (PLC configuration logic, never in reports), fluid power (tube or pipe per project setting), internal (inside item), process engineering, saddle jumper, mechanical feedthrough (pair routes a conductor through current transformer).
- Pressure/control port values: undefined; pressure, control, drain, reservoir and working lines; process medium; heating/cooling medium.
- Potential types: undefined, L, N, PE, PEN, +, M, -, SH.
- Signal types: undefined; sensor; actuator; supply kinds (power supply, device power supply, generic source); I/O kinds (digital in/out, analog in/out); bus roles (source, input, output); fluid kinds (pressure connection point, suction port).
- Transfer-potential, consumer/source and target-tracking columns name other connection points by number; PLC tracking order drives automatic symbolic-address assignment.
- Number of targets: how many connections the point may take.
- Allow same designations: when on, several functions of one device may reuse a designation at that point; when off designations within the device must be unique. Not recommended when functions are placed in several representation types (breaks global editing).
- Source/target: undefined means source and target are derived from DT or, if the project option for placement-based determination is on, from graphical order; this value also steers cable source/target when the cable-connection-based determination option is on.
- Symbol connection point: maps function points to symbol points (see FUN-009).
**UI:** Table dialog opened by a "Logic" button on the symbol/function data tab; standard table context menu plus "restore default".
**Acceptance:** Change potential type on point 2; cell is highlighted; restore default clears highlight.

### FUN-008 Connection point reference syntax `[core]`
**Shall:** Seized Schematic shall support references from one connection point to another connection point of a different function at the same DT for potential transfer, consumer/source and PLC tracking.
**Details:**
- Applicable to device connection points, PLC connection points and distributed terminals (for distributed terminals also within the same terminal function, and within the same level for multi-level terminals).
- Reference entry is the connection point designation of the target function: digits are quoted ("4"), letters unquoted (B); a target with a different plug designation is written with colon (e.g. "X2:2"); if the source has a plug designation and target has none, ":2".
- For starting functions with several connection points, a numeric internal point number precedes the reference, comma-separated (2,"4").
- Terminals have no plug designation; "X2:2" at a distributed terminal is treated as plain designation.
- A check run validates incorrect references.
**Acceptance:** Entering 2,"X2:2" resolves to designation 2 of the function with plug X2; malformed entries are flagged by the check.

### FUN-009 Symbol-to-function connection point assignment `[core]`
**Shall:** Seized Schematic shall map function connection points to symbol connection points automatically when counts agree and let the user map manually otherwise.
**Details:**
- Automatic for equal counts, including NO symbol used for a change-over function and NC symbol for change-over.
- If the function has more points than the symbol, the user must assign; default is 1->1, 2->2; changed through a dropdown in the logic dialog.
**Acceptance:** Place a 2-point symbol for a 3-point change-over function; assigning is required before confirming.

### FUN-010 Swapping function definitions `[core]`
**Shall:** Seized Schematic shall allow replacing a function's definition from a tree chooser.
**Details:**
- Only definitions with matching connection-point count are offered; the new count must be equal to or greater than the symbol's (e.g. change-over definition on an NO symbol is allowed). Fewer points than the symbol requires swapping the symbol, which brings its own function.
- Chooser shows the tree and, on the right, attributes and connection-point data of the highlighted definition; afterwards logic and symbol may be adjusted.
- Definitions can also be exchanged through global search and replace.
**Acceptance:** Definition choices exclude any with fewer points than the symbol.

### FUN-011 Swapping symbols `[core]`
**Shall:** Seized Schematic shall allow replacing the symbol of a function through a symbol chooser in the properties dialog.
**Details:**
- Chooser opened from the symbol number/name field; new symbol may bring its own function definition.
**Acceptance:** Swapping the symbol of a placed contact updates its drawing and keeps DT.

### FUN-012 Function definitions dialog `[core]`
**Shall:** Seized Schematic shall provide a function-definition chooser dialog.
**Details:**
- Opened from: definition field in function properties; function-template table in parts management; symbol properties in the symbol editor; the filter criterion of IFC-type export schemes (to select which objects, e.g. all enclosures of a layout space, are exported).
- Left: tree (Trade, Area, Category, Group, Definition) with a Find field filtering all names; clearing the field restores the tree.
- Checkbox "keep connection point logic of the function": when set, choosing another definition leaves the function's logic untouched.
- Right, tab Attributes (read-only): main function, safety function (function takes/triggers a safety signal, e.g. safety PLC input or safety contact), with signal isolation, net-connecting (connects nets vs. interrupts them), description, additional properties for special categories (terminal, PLC).
- Safety rule: a template marked safety suits both safety and non-safety project functions; a safety project function does not suit a non-safety template. If a safety function has no safety template at the part, the check run reports that the device uses more functions than its part supplies.
- Right, tab Connection point data (read-only table, one column per point): the same property set as the logic dialog (FUN-007) minus the symbol mapping and source/target rows. These are fixed in the definition; component-level changes occur in the logic dialog.
**Acceptance:** Searching "NO" narrows the tree; selecting a definition fills both tabs.

### FUN-013 Device navigator view `[core]`
**Shall:** Seized Schematic shall provide a device navigator showing project devices and functions logically, with filters, tree/list views and placement status.
**Details:**
- Opened from the devices tab or from the navigator list in any editor.
- Filter dropdown (entries: not activated, saved filters; manage/create/edit/delete/copy/export/import filters); context toggle deactivate / reactivate last filter; quick-input rows to alter criterion values of the active filter, one row per criterion.
- Tree: devices of all open projects sorted by structure identifiers. Without-structure-identifier level appears only in projects with identifier-structure (not in sequentially numbered projects); devices with no DT appear under a Without-DT level below it. Icons show placement status and representation type. Selecting a part-level node while graphical preview is open shows the stored product photo.
- Highlighting dependents: selecting a function bolds dependent functions; when global properties mode is off, all functions using the same DT; when on, all functions of the device.
- List: column set and sorting from the representation configuration.
- A refresh command updates the view.
**Acceptance:** Select a function; with global mode on, all functions of the device are bold.

### FUN-014 Device navigator context actions `[core]`
**Shall:** Seized Schematic shall offer the following actions in the device navigator.
**Details:**
- New: open the function-definition chooser to create a function (preselects the definition of the right-clicked function).
- New functions: multi-generation (FUN-017). New device: opens part selection; creates device with unplaced functions; may also select mechanics-group parts (not possible with New/New functions because mechanical functions without parts are meaningless).
- Delete: after confirmation deletes all selected functions or all beneath a selected tree node, placed and unplaced; deleting a placed function also removes its placement; warn that connections may be modified or created/removed.
- Rename (tree only): renames a DT, re-sorts the tree and dependent functions.
- Place; Place functional (finds the part macro in functional representation type and places it; Backspace opens symbol/macro choice); during Place, Shift starts "individual functions" mode and Backspace opens the Place device dialog.
- Assign (FUN-016); Number DT (offline numbering dialog: format, range, numbering); Edit/Delete revision marker (only for objects changed in a revision).
- Go to (cross-referenced), Go to (all representation types), Go to (graphic); Insert into search results list.
- List with preselection (tree only: list view restricted by an automatic filter of the current selection); Select in tree (list only); Edit in table; Properties (component properties) and Properties (global, device properties).
**Acceptance:** Rename a DT in the tree; all its functions are re-sorted under the new name.

### FUN-015 Mechanical devices in navigators `[ext]`
**Shall:** Seized Schematic shall treat devices built from "mechanics"-trade definitions as placeable 3D part placements shown also in project data navigators.
**Details:**
- Placed mechanical parts (enclosures, busbars, cable ducts ...) appear as devices in the data navigators next to the layout-space navigator; unplaced mechanical functions/3D placements show at the device in the device, derived and 3D layout navigators.
- Devices with unplaced mechanical functions act like a device group: deleting one unplaced function removes the whole device; placing places all functions together into an open layout space regardless of selection (also by drag and drop from the navigators).
**Acceptance:** Deleting one unplaced function of a mechanical device removes the device.

### FUN-016 Assign function data to components `[core]`
**Shall:** Seized Schematic shall let users attach navigator function data to a component in the schematic with one click per component.
**Details:**
- Source may be a DT (all its functions, one by one or block-wise), an unplaced function (replaces the component's original function), a placed function (copies its data to another component; original unchanged), or a function template (data copied; component's function overlays the template). For interruption points only the name is assigned.
- Assigned function must have at least as many connection points as the component. Check that function groups of source and target agree; otherwise warn.
- Works from device and other navigators (terminal strip, interruption points ...).
- Procedure: select one or more functions, choose Assign; the first function's description hangs on the cursor, hovering a component highlights it, clicking applies data, the component is re-sorted in the navigator and the next function hangs on the cursor.
- Multi-select by Ctrl/Shift; frame selection around components assigns in navigator order to target functions in graphic order.
- Alternate gesture: drag from navigator into editor and press Ctrl+Shift before release to start assign mode.
- Example: macro with multi-line PLC points receives overview-type PLC points created in a navigator.
**Acceptance:** Assign an unplaced 2-point function to a placed 2-point component; the component's function is replaced.

### FUN-017 Creating unplaced functions and numbering-pattern generation `[core]`
**Shall:** Seized Schematic shall create unplaced functions one by one or in bulk from a numbering pattern.
**Details:**
- Single: from a device, choose New, pick a definition; in the properties the displayed DT field shows the device's DT; keep to add to that device or enter a new DT to create a new device. Unplaced functions can be deleted only in project data navigators or on compression.
- Bulk: New functions on an existing DT (or typing a new full DT) opens Generate functions dialog with Full DT, Function definition (chooser), Number of connection points (filled from definition), Numbering pattern, Number of new functions (computed display).
- Applies to terminals, pins, contactor/relay contacts (NO, changeover, NC), device and PLC connections, busbars. The pattern yields count and terminal/plug/connection point designations; e.g. 1a,1b,2a-8b yields 16 functions 1a..8b. Also available in PLC, terminal strip and plug navigators.
**Acceptance:** Pattern 1a,1b,2a-8b shows 16 and creates them in the navigator.

### FUN-018 Graphical preview and navigation to placed functions `[core]`
**Shall:** Seized Schematic shall show where placed functions are and jump to them.
**Details:**
- Graphical preview with a device selected shows all its components; if on several pages, pages shown nested.
- Go to (graphic) opens the page and positions the cursor on the component.
**Acceptance:** Selecting a device with functions on two pages shows both pages in preview.

### FUN-019 Device-oriented versus symbol-oriented working `[core]`
**Shall:** Seized Schematic shall support a device-oriented approach (define devices first, then place), a symbol-oriented approach (place, then select devices) and any combination.
**Details:**
- Device-oriented: predefine devices, work with navigators, predefined/imported device lists, use-existing, synchronize project and predefined devices.
- Enables: drawing via part selection; collecting devices in a list then placing; verifying and locking devices; several symbols per device; device exchange; combining devices into modules; copying devices/modules across projects; parts existing without graphics or DT and reuse.
- Device management is part of parts management (commercial and technical data); part may be reached via part number, type number or order number.
- When selecting devices, types that match the function are offered, either afterwards in the schematic or as preselection.
**Acceptance:** A device can be chosen by type number and placed.

### FUN-020 Device definitions, function templates, modules `[core]`
**Shall:** Seized Schematic shall let parts carry a device definition made of function templates and optionally modules.
**Details:**
- Templates have no graphics; they can be overlaid by placed or unplaced functions when identifying properties are equal; additional data cannot be stored on a template, only on the function.
- A part's device definition lives in its main function (contactor coil, plug definition text, ...): deleting main function/part deletes the definition; copying the main function copies it.
- Alternatively a part may reference a symbol or macro placed when inserted.
- Module: for each part inside the module the parts management specifies which device it belongs to.
- Creating a definition: in parts management open the function templates tab of a part, add a row per function, choose definition via chooser, fill technical data, optionally a symbol; the symbol is used only if no templates exist (otherwise informational, still filterable); apply to save.
**Acceptance:** Adding three template rows to a part and applying stores the definition.

### FUN-021 Device groups `[ext]`
**Shall:** Seized Schematic shall support grouping functions of different trades/DTs into one device in macro projects.
**Details:**
- Creation only in macro projects: select functions and graphic elements, run Group > Device; criteria checked first with message on failure: exactly one main function in multi-line or P&I representation; exactly one main function in pair cross-reference representation (trade configuration of main/auxiliary does not apply); any number of graphic-type components and graphic elements (included graphically only).
- Ungroup breaks it apart in macro projects; in schematic projects Ungroup only handles element groups.
- Navigator shows pair-cross-reference functions below the multi-line main function though DTs differ.
- Groupings act as a unit for edit, delete, copy, move only when the "consider groupings" option is on.
- With grouping on, hovering highlights all members in one color; logic members can still be selected individually and their properties opened; members cannot be removed from the group in a schematic project.
- Placement of a whole group can be removed (Delete > Placement) in navigator or editor; unplaced groups behave like unplaced functions and can be re-placed as a whole if inserted as device with stored part macro.
- Block properties: a format element "device group (further functions)" with next-level navigation reaches other members' properties (parts data, function text, remark); the top element without index outputs the properties of all members except the current one; "function properties 1" targets the main function when called from an auxiliary.
**Acceptance:** Group failing criteria produces an explanatory message and no group.

### FUN-022 Device list (planning list) `[core]`
**Shall:** Seized Schematic shall provide a per-project device list for pre-planning allowed part quantities and comparing them with use.
**Details:**
- Independent of schematics, not counted in the bill of materials, not included in part synchronization or project compression. Its purpose is monitoring built-in parts, not defining project parts.
- Parts repeat allowed. Structured by system part and device description.
- Module-internal parts not counted; only the module part itself. Assemblies may be broken down in the list (link to original lost); breaking down on part selection follows the bill-of-materials setting; assemblies are not broken down when placed.
- Check run reports each entry with negative spare quantity; parts used but missing from the list are not checked.
- Graphical preview shows the symbol or macro stored at the part that will be placed.
- Devices can be placed from the list; list import/export.
**Acceptance:** A part allowed twice and used three times shows spare quantity -1 and is reported.

### FUN-023 Device list dialog `[core]`
**Shall:** Seized Schematic shall provide a dialog to view and edit the device list.
**Details:**
- Opened from devices tab or navigator list; refreshed on open and by refresh command; default sort by system part then device description; sortable by header; filter, quick input as in navigators.
- Columns (configurable): project name (only when several projects open), spare quantity (total allowed minus used; negative rows flagged by marker), part number, system part, device description, number allowed, total allowed, used quantity, type number, order number, variant, designation 1-3, manufacturer, macro name, trade (first trade of part), subtrade.
- Context actions: select all, adjust column width, New (create via properties; sorted by part number), Add part (part selection, one or more, appended at end), Delete (stops monitoring; no effect on placement), Insert device (opens insert-device dialog, then places), Export (all parts regardless of selection; format by file extension XML/text/CSV), Import (same format rule; loads part number, number allowed, device description; appended), Go to (graphic) (first placed object referencing the part), Insert into search results, Configure representation, Properties (block editing of selected; part number chooser allows single part; auto-refreshes dependent fields on leaving the field).
**Acceptance:** Export then import duplicates entries at the end with the three imported fields.

### FUN-024 Device list entry properties `[core]`
**Shall:** Seized Schematic shall provide a properties dialog for device list entries.
**Details:**
- Editable: part number (any length typed, first 96 UTF-8 chars identify; chooser selects), number allowed, trade (prefilled with the part's first placed trade; dropdown), subtrade, system part, device description.
- Read-only, from parts management: variant, ERP number, type number, order number, designations 1-3, manufacturer, macro; used quantity (count of part references); total allowed (sum of number allowed for same part number).
- Adding via part selection defaults allowed quantity to 1. Placing from the list copies trade and subtrade to the component.
- A part may appear several times under different device descriptions.
**Acceptance:** Two entries with the same part number show equal total allowed.

### FUN-025 Inserting and placing devices: concepts `[core]`
**Shall:** Seized Schematic shall distinguish inserting (creates new functions) from placing (uses existing functions), and generating from inserting.
**Details:**
- Generate (New device in a navigator): creates device with all functions unplaced. With templates, normally only the first main function is generated unplaced and remaining templates are shown to assign/place later; without templates, functions of the stored macro are collected, only if the project setting "consider macro when generating devices" is on.
- Insert device (graphical editor): generates the device and places at least part of it immediately.
- Placing a macro from a navigator uses existing functions/templates; the macro supplies only graphics; extra functions/devices contained in the macro are still inserted.
- Project setting for automatic required accessories: on = accessories added on insert/generate; off = add them via device selection and place later.
**Acceptance:** Placing from navigator never increases the function count unless the macro has extras.

### FUN-026 Device insertion procedure `[core]`
**Shall:** Seized Schematic shall resolve what to place on insertion by fixed priority and main-function rules.
**Details:**
- Part data priority: macro reference; preset macro-variant (used only if its representation type fits); device definition (templates); graphical macro with X/Y dimensions (panel layout only); nothing.
- Macro beats templates. DT assignment follows the project's online numbering/copy mode. Placing onto a panel-layout page creates a part placement, not a component.
- Only one part can be placed at a time. A main function must be placed to carry the part; if the device has none, the first placed component becomes main.
- Macro main-function selection: single main function receives the part; none -> the function definition-marked main, else first auxiliary by graphic order; several -> first one the part can overlay, else a device box, else first graphical main function. If the chosen main function already has parts, they are removed first and all technical data (characteristics, connection point designations, identifier) transfers.
- With templates: first the possible main function is offered; after it, remaining templates in definition order; after the last, the main function returns to the cursor for repeated placement.
- Macro variants when generating: setting off (default) -> one unplaced function from first main template, or first main function of first macro variant if no templates. Setting on -> macro only: functions of first variant (search begins with multi-line); macro plus templates: templates overlaid by variant A, then B, ... continuing while free templates are matched; the first variant that matches nothing stops the process (e.g. A used, B fails -> C ignored).
- Macro variants when inserting: setting off -> first variant matching page type offered, Tab cycles variants; with templates unmatched ones stay free. Setting on with templates -> selected variant placed, other variants generated as unplaced with same cascade rule; both placed and unplaced get template data. After placement the macro returns to the cursor for another device.
**Acceptance:** Part with macro and templates and variants A,B,C where B fails overlay: A placed, B/C extras absent.

### FUN-027 Insert-device user procedure `[core]`
**Shall:** Seized Schematic shall let users insert devices from the insert center, navigators or the device list.
**Details:**
- Preconditions: page open; part has macro or templates (symbol/macro at templates optional); with macros but no templates, the setting "consider macro when generating" must be on.
- Flow: choose device in insert center; drop on page; best macro/symbol chosen from page type's representation type (preset variant honored); Backspace before dropping opens Insert device dialog (options such as macro selection or symbol selection opening further dialogs); the item hangs on the cursor; drop writes part data to main function; remaining functions follow on the cursor; DT adoption applies; after the last, first function reappears; Esc or Cancel action ends.
- Keys: N pages through functions (connection point designations shown); Shift+Tab cycles representation types; Tab cycles macro variants; Spacebar interrupts auxiliary placement and restarts the same device; an auxiliary function may be placed first (main becomes unplaced).
- User setting retains chosen symbol/macro variant for subsequent inserts and overrides the part's preset variant. A symbol picked via Backspace and the symbol-selection option is stored in the dialog memory for later; temporary switch during repeated placement is not stored.
- Generate in navigator: choose structure element, New device, select part; device sorted into the structure at the marked element, part data stored, unplaced functions created (e.g. under location PT1, a contactor creates K1 with all functions).
- Insert from device list uses the same procedure and also fills the device list and bill of materials.
- Drag a part from the device list onto a placed component with Ctrl+Shift to add the part; if the device has parts, ask whether to extend or replace.
**Acceptance:** Esc after the third of five functions ends with three placed and the rest unplaced.

### FUN-028 Placing procedure for existing functions `[core]`
**Shall:** Seized Schematic shall place existing functions/templates by matching them to a macro or symbol.
**Details:**
- Macro choice: only macros of the page's representation type; maximize coverage of the selected functions/templates; ties -> macro with fewest other functions of the same device; preset variant honored if type fits. Device within macro: best fit, ties -> graphically first.
- Pairing project functions to macro functions: unplaced-in-target-representation first; highest agreement first (same connection point designations preferred, then merely matching definition); if macro functions remain unpaired, widen to the entire device. Unpaired macro functions are inserted additionally and get the same DT (device not split).
- Data: function data of project functions/templates overwrite macro values, but empty values never overwrite filled macro values; all graphical data (symbols, property placement, DT adoption search direction) come from the macro.
- Template group (multi-line): templates sharing the same group value are placed together with the part macro when any member is selected; only on multi-line and fluid power schematic pages.
- To add functions to an existing device using a macro, insert the macro and set DT.
**Acceptance:** Placing one contact of a template group places all group members.

### FUN-029 Placing from navigators; deleting a placement `[core]`
**Shall:** Seized Schematic shall place functions from any function-showing navigator and remove placements without deleting data.
**Details:**
- Select unplaced functions/templates or a device node; Place attaches the macro/symbol; representation type derives from the open page type but can be overridden; with a macro at the part choose "individual functions" if needed; N cycles functions, Spacebar restarts, drag-and-drop from the navigator behaves the same.
- Delete placement: removes graphic, leaves unplaced function with original representation type, replaceable from navigator. Not allowed for external, graphic, and panel-layout/detailed panel-layout representation types.
**Acceptance:** Delete placement then place again keeps all function data.

### FUN-030 Delete behavior `[core]`
**Shall:** Seized Schematic shall define deletion semantics per object kind.
**Details:**
- Delete and copy act only on the selected objects. Deletion removes all data of the function from the database.
- Placed function: placement and function are deleted; an auxiliary function that exists in the device definition returns as an unplaced function but loses extra data; deleting a main function deletes the device definition (device). Remaining unplaced functions survive deletion of the main function or the last placement.
- Unplaced function: deletable only in navigators or during compression; unplaced connected-by-unplaced-connection functions likewise.
- Function template: deletable via device selection, by deleting main function or the device definition; deleting a definition leaves functions untouched; deleting a function that overlays a template keeps the template.
- Delete placement only (editor): graphic removed, data kept as unplaced.
- Modes by interface: navigator deletes placed and unplaced; schematic deletes placed; compression deletes unplaced. A function not in the device definition is deleted with all extras; Return mode (FUN-055) offers data retention.
**Acceptance:** Delete a placed auxiliary function of a defined device: it reappears unplaced with extras cleared.

### FUN-031 Copy behavior `[core]`
**Shall:** Seized Schematic shall define copy semantics for functions.
**Details:**
- Copy writes all function data to the clipboard; paste transfers all; new functions need DT renumbering.
- Copy main function: auxiliary functions are not copied by default; unplaced functions are ignored when building macros (macros are graphic objects). Overridable by the main-function property that controls whether unplaced auxiliary functions travel with it. A property "insert from macro as unplaced" makes a function appear only as unplaced when its macro is placed.
- Copying can yield inconsistent data (two main functions with same DT): device logged as faulty, project remains editable.
- Placed functions copy only in the graphical editor; unplaced functions cannot be copied in the editor but can be copied within the device navigator (behaves like placed); function templates cannot be copied; device definition copied only with main function.
- Matrix: navigator->navigator: placed+unplaced, results unplaced; schematic->navigator: placed, placement lost; schematic->schematic: placed; pasting from navigator inserts without placement.
**Acceptance:** Copy a placed function to the navigator: new function is unplaced.

### FUN-032 Plug and channel designation transfer `[core]`
**Shall:** Seized Schematic shall transfer plug designation and channel designation from part to target components only in defined cases.
**Details:**
- Transfer if the target already has a plug designation (never overwritten by an empty value) or if DT-based transfer would otherwise produce an incorrect automatic plug designation.
- Triggers: generate device with macro setting on (targets = macro components); insert device with macro; placing a function using a macro; device selection (targets = the project device's components); using unplaced functions/templates (target = where used); assigning function/template to a component.
- Deleting the placement of a component that took its plug designation from another keeps the value stored on the unplaced function. In macros the automatic variant is stored for matching.
- Identical rules for channel designation and its automatic variant.
**Acceptance:** Assign a template to a component with plug designation X2: it keeps X2.

### FUN-033 Part and device selection: overview and data sources `[core]`
**Shall:** Seized Schematic shall assign parts to functions through part selection (sales data) and device selection (technical characteristics).
**Details:**
- Device selection always reads the internal parts database; afterwards data can be completed from an external source. Part selection can read internal database, external SQL database, or a programmatic API source. Sources for selection and for completion are configured independently. Completion is also needed after macro insertion to fill parts held only as references.
**Acceptance:** Selecting a part from an SQL source and then completing with the internal database works.

### FUN-034 Parts storage, limits and update flows `[core]`
**Shall:** Seized Schematic shall store assigned parts in the project and keep them synchronized on request.
**Details:**
- Locations: project-level parts (delivery items, installation material; up to 1,000); main function of a device (up to 50 part numbers); part definition point (up to 50).
- Stored properties configurable per project; non-stored properties are only reachable via database; stored properties travel with the project (so confidential data like purchase price may be excluded from what is handed over).
- Update paths: synchronize, update (replace outdated stored parts by newer ones), complete (add stored parts missing in database), sync at project open, sync after project change. Newer parts replace older in the project. Setting "update device data after storing parts" additionally transfers newer template data to main functions using those parts; update/complete act on all affected parts, synchronize only on selected; part numbers and reference data stay unchanged; only template data is moved.
- On part/device selection of a part older in project than database: device data of the affected main function is updated (including non-template part properties for device selection, e.g. cable length) regardless of that setting; since some usages may not receive changed template data a query asks whether to take the updated part or another; bill of materials navigator offers Update device data to force it.
- Template assignment uses the device selection settings.
- Generate part from schematic; stored-part bill of materials may include extra data (description, supplier) and can be output sorted/grouped with hierarchical groups optionally broken to a depth; parts with quantity 0 are always output unless filtered.
- Panel layout: parts at devices drive mechanical space; mounting data assigns order data to scaled mechanical symbols.
- Assemblies: broken down on insertion by user setting (to a level) and in reports by project setting; membership info retained; once broken on insert they cannot be treated as assemblies in reports.
- Part variants support multifunction relays: adding a part with a template to a device attaches the template; removing the part removes its templates.
**Acceptance:** Update project with the setting on transfers newer template data to main functions; off leaves device data.

### FUN-035 Part selection from properties dialog `[core]`
**Shall:** Seized Schematic shall assign one or more parts to a main function via the Parts tab.
**Details:**
- Chooser allows multiple selection; selected numbers return to the tab; on OK the numbers are looked up, the parts stored in the project including data source and templates; properties of the first selected part written to the device (cable type, cross-section, ...). Later changes in the database do not alter the function.
- If a part or technical properties are already assigned and differ, the conflict dialog (FUN-050) opens. Technical characteristics from the part are transferred only if the main template has none or no templates exist; the main template is the first template whose definition is main function.
- To add several part numbers ensure an empty row is selected, otherwise the highlighted number is overwritten.
- Technical properties come only from the first part (first row). Reselecting for another row shows only conflicting part reference data, with an index in the property column indicating the row.
**Acceptance:** Selecting two parts with an empty row selected yields two rows; selecting with a filled row selected overwrites it.

### FUN-036 Part selection from navigators and the device list `[core]`
**Shall:** Seized Schematic shall allow part selection from the bill of materials navigator, the device navigator and the device list.
**Details:**
- Bill of materials: Add part retains existing references; Exchange part replaces the old part; new part goes to the marked device.
- Device list: Add part appends monitored entries with properties.
- Device navigator New device creates a device from the chosen part.
**Acceptance:** Exchange replaces the reference; Add keeps both.

### FUN-037 Device selection procedure `[core]`
**Shall:** Seized Schematic shall select devices by matching a device's functions against parts' function templates.
**Details:**
- Scopes: whole project, marked pages, or highlighted elements; invoked from Properties, graphical editor, device navigator, bill of materials navigator.
- Candidate rule: same functions as the part; else general definitions as fallback; a device with general functions gets every device with a template from the same group.
- Search by type, order or part number; the part supplies its electrical characteristics, function groups, part group, protection variant, assembly membership and product subgroup; accessories displayed; tabular preview of required templates and those of the device definition; icon shows whether device functions fit a definition; depending on settings, check whether existing function data would change.
- Graphic-definition devices: all parts with graphic templates plus parts without templates and accessories (e.g. mechanics parts).
- Accessories via device selection require the connection point designation criterion to be enabled to consider existing connection points; complete accessory lists can be inserted when flagged.
- Special definition-only functions (device box, PLC box, terminal strip definition, plug definition, cable definition, shield): when a device contains only such functions, parts must have at least templates for them (e.g. empty PLC box -> only parts with a PLC box template plus any PLC point templates; parts with only point templates are excluded).
- Multi-select: from the Properties dialog the chosen part copies to all selected components judged by the first only, with messages after the test run for misfits; from navigator the chooser runs per element, once per main function.
- Result writes: part number(s) back to properties; on OK parts stored with templates; first part's properties and template data written to main and auxiliary functions; existing part overwritten without conflict prompt; component data (e.g. designations) kept, deviations flagged by project check. Bill of materials navigator selection updates part references.
**Acceptance:** Empty PLC box offers only parts with a PLC box template.

### FUN-038 Part-to-device assignment patterns, modules `[core]`
**Shall:** Seized Schematic shall allow any combination of single symbol, distributed, and module devices with single parts, assemblies, hierarchical assemblies and modules.
**Details:**
- Examples: motor with one part; fuse with insert, base and ring; contactor with coil, contacts, quenching circuit; fuse via assembly or nested assembly; module part on U1 with U1-K1..K3 each holding the module's preselected parts and referencing their module.
- Module info stored at the main function. Module assigned to a normal main function stores the module part number; assigned to a device box, parts are distributed to matching main functions of that and cross-referenced device boxes and template data transfers; an assembly assigned to a device box is stored on the box without distribution.
**Acceptance:** Assigning a module to a device box distributes parts to the main functions inside.

### FUN-039 Device selection dialog `[core]`
**Shall:** Seized Schematic shall provide the device selection dialog.
**Details:**
- Elements: automatic filter button and Active checkbox; Main parts list (non-accessory parts suitable for the device, Find field searching all displayed columns, configurable columns, last selection preselected on reopening); Accessories list (for highlighted main part; need a part number in the Selection column: required accessories fill automatically, accessory lists need a chooser dialog with multi-select, optional accessories need a first click to transfer the number; flag "insert complete accessory list" bypasses selection and transfers everything); Selected parts: Functions/templates table; delete button; Settings button.
- Selected table: shows template columns (composed dynamically as in parts management, hide/show all via one "Template data" entry) plus key part data; with no part, shows device functions with a marker for functions not yet overlaid; preview rows in italics before transferring; transfer marks the part with a check; each row icon: function unassigned / assigned / template empty (part has extra functions); rows of one part grouped by shared part number and bold on selection; parts without templates (accessories, selection parts) also listed.
- Example: main 001 (contactor + three power NO), auxiliaries 002 (two NC) or 003 (two NO) gives combinations 001, 001+002, 001+003.
**Acceptance:** Highlighting a part previews overlaid functions in italics.

### FUN-040 Device selection settings `[core]`
**Shall:** Seized Schematic shall provide settings controlling device selection (project-wide and from the dialog).
**Details:**
- Without any criteria checked every part is shown.
- Selection list (preselection scheme) with editor.
- Automatic device selection: compare existing part data with criteria and open the dialog only when a new selection is needed (error such as over-allocation, or no part yet); suitable parts skipped in multi-device runs; for parts with missing technical data (manually typed number) data and templates are added automatically. Off: dialog always opens and no automatic completion.
- Only consider main function: offer all parts matching the main function regardless of auxiliary functions (modular devices). Off: only parts covering main + all auxiliary functions (with or without accessories).
- Minimize unused functions with maximum count field.
- Display even if only one part matches (off: single matching part number accepted immediately).
- Overwrite old parts with current selection: single click replaces existing selected parts (main or accessory); off: new parts append.
- Change symbol if function differs: swap symbol when the part's definition differs (symbol from template, else as in placing).
- Use available function data as criteria: master switch; per-product-group tabs with per-property checkboxes; grayed when off. Only activated properties are retained on functions; deactivated ones are overwritten from templates. Cable/conduit potential type criterion considers only N, PE/PEN, SH. Process-engineering pipe class criterion restricts to parts stored at the pipe class, also for connections.
**Acceptance:** With only-main on, a part lacking the auxiliary template is still offered.

### FUN-041 Device selection automatic filter `[core]`
**Shall:** Seized Schematic shall provide a property filter for the main parts list of device selection.
**Details:**
- Columns: property (suggested by item type, same as main-list columns), value (preset from component; leading/trailing blanks and line breaks hidden for display but kept; wildcards * and ? allowed; edits sync part properties while active), apply checkbox. Dialog is prefilled from the current component each time; apply state remembered per item type (set for a coil => set for all coils). Does not affect the accessories list.
**Acceptance:** Filtering voltage "24*" lists only matching coils.

### FUN-042 Filters, search and parts preselection `[core]`
**Shall:** Seized Schematic shall support filters, free search and preselection lists in part selection.
**Details:**
- Works only on parts-management properties, not definition data. Filter: matches full field contents of selected record fields. Find: same operators/wildcards as insert-center search, default properties limited to major ones (part number, type number, manufacturer ...), "p:" prefix searches all properties; a configure-search dialog saves a scheme of properties and order. Filters stored per user.
- Preselection: named part lists stored per project, exportable/importable; restrict part and device selection to the list; effect also on the insert center, which shows a "(pre-filtering)" tag after the devices folder on the start page and in search. Cable selection has an extra conductor-property filter and its own preselection.
- Editing: choose scheme or create new; add via part chooser; delete selected; description shown; scheme saved and listed in the selection list.
- Project part-selection settings choose between user-defined source settings and project-stored parts (list filled by synchronization), plus preselection scheme.
**Acceptance:** Active preselection hides all other parts in selection and insert center.

### FUN-043 Transferred part data `[core]`
**Shall:** Seized Schematic shall copy defined part properties from the first selected part to the function.
**Details:**
- General devices: coil voltage, switching capacity (to contact switching capacity), PLC type designation, device description file name, object description, version, address range 1 and 2, bus coupler/head station, CPU, power supply, bus distribution device, PLC station type, technical characteristics, connection cross-section, plug pin count.
- Additionally: all properties of the main template; part assignments set in a macro box; technical characteristics from the part only when the main template has none or there are no templates.
- Cables/conduits: type designation, cross-section/diameter and its unit, number of connections, voltage, designation in graphic, cable assignment diagram form, prefabricated length (to length with unit).
- Connections: pipe class, nominal pressure level, standard, material, connection type, unit of cross-section/diameter.
**Acceptance:** Selecting a coil part writes its voltage to the coil function.

### FUN-044 Part reference data, deleting parts at a function `[core]`
**Shall:** Seized Schematic shall store editable part reference data at functions and allow removing parts from them.
**Details:**
- Category dropdown "part reference data"; values from the part (empty if the number is not in the database); user may overwrite; differing values highlighted yellow; clearing a field refills it from the part on apply/OK; to drop manual data clear all except part variant and apply.
- Delete in the Parts tab removes selected parts from the function (they stay stored in the project) and drops their reference data; unused stored parts removed by compression (option for unused parts).
- Reselecting a part removes reference data identical to part data.
**Acceptance:** Overwritten value shows yellow; clearing and Apply restores part value.

### FUN-045 Synchronization of parts and part comparison `[core]`
**Shall:** Seized Schematic shall synchronize stored project parts with the parts database in both directions and compare parts.
**Details:**
- Update project: stored parts replaced by newer database parts (messages to message management). Synchronize dialog (no master-data editor open): Find (by part number across both lists), Stored parts list (status e.g. newer/identical, part number, variant, last change), System parts list (status e.g. not stored/identical, number, variant, last change), alphanumeric sort, variant sort on column click; filters: show differences, project master data (project older than system), system master data (system older than project); arrow buttons move selected parts either way (multi-select); a message reports counts or identical state. Context: select all, adjust widths, open hyperlink, configure representation.
- Extras: update current project; complete current system (add project-only parts to database); compare stored part.
- Moving project->system only transfers parts not yet in the database (templates included); existing ones are not updated; for a single selection of a newer project part the arrow is disabled; "complete system" stays active.
- Replacing newer with older raises a warning allowing cancel. File name comparison is case-insensitive.
- Compare dialog: stored part is the left reference column, read-only; modes all / filled / differences only / from scheme (scheme shared with parts management, with configure dialog for properties and order); Find searches property names and values; differing system cells shaded; also accessible from part selection for up to 10 parts.
**Acceptance:** Project-only part sent to system appears there; existing differing part is unchanged.

### FUN-046 Generate part from schematic data `[core]`
**Shall:** Seized Schematic shall create a part (with templates for all device functions) from a placed main function with exactly one part reference.
**Details:**
- Requires main function component with one part reference (quantity 1). Part and device-specific data (function definition, designations...) go to the database; subdevices contribute their data. Default record type component; module or assembly selectable through the part reference record type.
- New part is filed under the product group by function definition and preselected in parts management. If it exists in the project, confirm overwrite; if in the database, a second prompt: Yes updates device-specific data in the database part, No overwrites only the project copy. Close asks to apply unsaved changes and whether to run an automatic database->project synchronization.
- Generated parts get function group "NEW" for filtering.
- Prefabricated cable: cable definition main function plus one or two plug definitions with plugs: a new part with record type module at the cable generates a module; plug parts are component records flagged as included in a module; module gets templates for all cable functions; plugs become module subparts; nonexistent plug parts are generated as components.
**Acceptance:** Generated part carries function group NEW and one template per function.

### FUN-047 Delete stored part properties `[core]`
**Shall:** Seized Schematic shall delete selected properties of stored parts for the whole project, chosen pages, or marked elements.
**Details:**
- Dialog with Settings dropdown listing predefined and user schemes; manage dialog with scheme dropdown/toolbar and a list of part properties; New opens property chooser (multi-select); includes user-defined properties. Typical use: removing prices before hand-over. Part reference data stays.
**Acceptance:** Deleting the price property leaves reference data intact.

### FUN-048 Part definition point `[core]`
**Shall:** Seized Schematic shall provide a drawing object storing up to 50 parts independent of any device.
**Details:**
- Placed from insert tab; properties: Parts tab (parts and references), Part definition point tab: displayed DT, full DT (chooser for structure identifiers/mounting location), structure identifier chooser per project identifier (adjusts both DT fields), trade (prefilled from part), subtrade (manual). Ordering of new identifiers follows user identifier settings (alphabetical or appended).
- DT enables structured output in parts lists; it is not a device and does not appear in the device navigator or DT list.
**Acceptance:** Point with a structure identifier lists its parts under that identifier in the parts list.

### FUN-049 Part selection dialog `[core]`
**Shall:** Seized Schematic shall provide a part chooser dialog.
**Details:**
- Called from the Parts tab, New device, bill of materials Add/Exchange part, device list Add part.
- Toolbar: tree, list, combination (list shows parts of selected node) views; filter toggle between last filter and unfiltered. Tree configuration controls nodes per record type; optional linked objects under parts/variants; portal node (when signed in and modification allowed) opens the parts catalog portal tab for downloading data.
- Filter dropdown as navigators, including criterion on function template contents (definitions, technical characteristics); quick input rows.
- Find with Enter; default important properties; configure-search scheme; no match -> continue in the parts catalog portal (ignoring operators/placeholders/search config).
- Context: New (below node), New variant, Paste data (choose what to transfer), list with preselection, select in tree, configure representation, Export (selected; nodes expand to descendants), Assign function templates (generate missing templates from stored macros; no undo, back up first).
- Overview tab (read-only with preview); Compare checkbox (max 10 parts, counter "Compare (n/10)", lowest-level parts only, reset on close); Extras: Compare parts, Settings.
- Modification (create/edit parts) only if the user setting allows.
**Acceptance:** Eleventh compare checkbox is refused.

### FUN-050 Conflict dialog `[core]`
**Shall:** Seized Schematic shall resolve differences between existing function data and newly selected part data interactively.
**Details:**
- Columns: status icon, property (tooltip with mapped part property), option (retain, overwrite, attach), result (editable; yellow when not retain), part value, function value. Do-not-show-again checkbox applies new part properties automatically; reset via suppressed-message setting.
- A user setting skips the dialog for placeholder object / macro box value assignments and adopts the number without transfer.
**Acceptance:** Choosing "retain" for one property keeps the function value.

### FUN-051 Parts tab of a main function `[core]`
**Shall:** Seized Schematic shall provide the Parts tab for main functions.
**Details:**
- Only main functions may carry parts. Table: parts of the device; chooser button on part number; quantity preset 1 and editable; move up/down within free rows (affects report order; whole part with reference data moves).
- Context: open hyperlink, assign data (copy a part's data lower in the tab to the function), configure representation.
- Category dropdown: parts data (read-only, project-stored), part reference data (editable; yellow when differing), parts data scheme. Find on names and values.
- Part allocation property: main part (default), accessory, part source/target (cable terminal end, plug); used in reports and cable auto-selection. "Part is included in a module" suppresses the part in parts lists.
- Data source dropdown with settings link; Settings menu: device selection, part selection (project); Device selection button.
- Deleting removes project data; manual entries are lost, selected ones can be reselected.
**Acceptance:** Marking a part as module part removes it from the parts list output.

### FUN-052 Parts user settings and data sources `[core]`
**Shall:** Seized Schematic shall provide user settings for part data sources and behavior.
**Details:**
- Scheme selection prompt option (default off); scheme chooser. Sources: native database file (file chooser, path variable insertion, create new; shows in management title; option to search all languages), cloud-hosted database (first selection downloads local copy for two-way sync; chooser, upload local database, create new; search all languages) `[later]`, SQL server (settings dialog, create new, last 15 used list with clear; always all-language search; optional full-text search: word-prefix matching only, numbers ending in 0 need quotes, requires advanced services on express edition), API (settings dialog naming the action to run; interface is purely programmatic, its UI is the API program's).
- Extend part data using other schemes (commercial data from e.g. PMS): table of scheme names with "generate part if not found" (new part and variant numbers New_<sequence>, function group New).
- Tree configuration scheme; expand tree with linked objects (accessories, module components, drilling patterns; replacement part for discontinued parts; jump via Go to); show portal node; modification allowed during selection (create/edit parts; update query for outdated database); placeholder/macro box option; update device data after storing; summarize function templates automatically (assemblies/modules after edits, imports, API changes; else manual); set origin database (path/name entered on new/copied/externally-edited/ECLASS-imported parts, not parts-archive, XML or portal imports; editable); edit part variants of a node together (all vs first variant).
- Data source selection dialog: scheme dropdown, settings link, "always use this data source" (re-enabled via scheme-selection setting).
**Acceptance:** With full-text search, "BUS" does not find "INTERBUS".

### FUN-053 Spare items and function pools `[core]`
**Shall:** Seized Schematic shall manage unplaced items (spares) and pools distinct from devices.
**Details:**
- Spares are not drawn on schematic, overview or mounting panel pages (anything on those pages is not a spare); any item type can be a spare; optionally output in the bill of materials; spares usually carry no DT because undrawn DTs are errors at project completion; unplaced devices are likewise errors at completion although permitted while working.
- Function pool: contactor with coil and NO contact; 1:1 function-component; generated by device selection or by unplaced functions. Terminal pool: terminals of a strip may be unplaced, wired for jumpers, free cable connections, prewiring; multi-level terminals. Cable connection pool: unplaced/free cable cores placeable on placed or unplaced connection points, enabling full master-cable placement on a strip without drawing everything. Wiring: placed-placed = placed or unplaced; unplaced-unplaced or mixed = unplaced. Cable core: placed-placed = placed or unplaced; unplaced-unplaced and mixed = unplaced.
- Device definition errors: with a definition (e.g. auxiliary contactor with 1 NO and 1 NC), drawing a coil with two NO contacts exceeds the definition and is reported (error, forbidden, or allowed after query).
- Example: undefined female pins A1, A10, A100, A1000, A2 are renumbered A1..A5 once a 7-pole plug definition applies; renaming A5 to A7 keeps uniqueness and the pool pairing; renaming A1 to A2 conflicts and raises an error.
- Unplaced functions: all data editable, connectable to placed and unplaced functions; created from device definitions; no graphic data.
**Acceptance:** Renaming a pin to a duplicate name yields a device definition conflict.

### FUN-054 Function template matching rules `[core]`
**Shall:** Seized Schematic shall use defined overlay/overwrite semantics when pairing functions and templates.
**Details:**
- Template properties (the minimal identity of a function): function definition; connection point designation such as 13Pi14; terminal designation such as 001; two index fields; technical characteristics such as 400V.
- Overlay and overwrite rules from the shared rules; example: function PE with empty level matches only template PE with empty level; level 2 matches templates with empty or 2; level 3 matches empty or 3.
- Cable/connection potential-type special case per shared rules.
**Acceptance:** Terminal PE level 2 does match template PE level empty but not level 3.

### FUN-055 Return placement (delete placement) `[core]`
**Shall:** Seized Schematic shall convert placed functions into unplaced ones while keeping all data.
**Details:**
- Returnable: single/multi-line schematic, overview, pair cross-reference, P&I diagram placements. Not returnable: graphical, external, part placements, objects not functions or that cannot exist unplaced (angles, T-nodes, interruption points ...).
- Representation type is kept. From editor selection or navigator placed functions via Delete > Placement; schematic projects only.
- Command disabled when single selected object is not returnable or when all multiple are not; in mixed selections only returnable ones convert and others stay.
**Acceptance:** Selecting a graphic object and a contact returns only the contact.
