# Pre-planning, P&ID Diagrams and Connection Pre-planning

## Overview
This area covers the early engineering phase that precedes detailed schematics. The user builds a rough, tree-shaped model of a machine or plant out of structure segments and planning objects, attaches expected quantities, parts, function templates, PLC addresses and macros to them, and later turns that model into schematic pages by drag and drop. The same model can be drawn graphically on dedicated pre-planning pages and on piping-and-instrumentation (P&I) diagram pages, where process-control-technology (PCT) loops, containers, junctions and pipings are drawn and tied back to the tree. A separate, smaller capability lets the user plan connections between device connection points before any page exists. Everything here is an extension module of Seized Schematic; it reuses the core notions of device tag, structure identifier, function definition, macro, part, report and check run.

## Concepts and data model

### Entities
| Entity | Purpose | Key attributes |
|---|---|---|
| Segment | Common base of all pre-planning tree nodes | segment definition, designation, full designation, description, segment template reference, structure identifiers, pages, documents, "pre-planning finished" flag, "automatically generated" origin (e.g. import, segment template), protection flags, error marker |
| Structure segment | Part of the project structure; can be drawn as a structure box | one visible structure identifier per identifier block (function designation, location designation, ...) |
| Planning object | One device (the "central device") of a machine or plant | description, technical description, product aspect, product aspect (full), single-component structure identifiers, parts, function templates, PLC addresses, macro + variant, hook-up |
| PCT loop (loop / consumer) | Planning object variant that follows the process-control numbering scheme | technical facility, measurand, processing function(s), number, PCT type, safety / GMP / quality relevance flags; can hold macros, not parts or function templates |
| PCT loop function (measuring / consumer function) | Sub-function of a PCT loop; may carry parts | same designation components as the loop |
| Container | Apparatus-group element (vessel etc.) | general tab, documents/pages, function templates; no PLC addresses, parts or macros |
| Connection planning object (piping / cable) | Describes a pipe or cable between two segments | source segment, target segment; piping: pipe class, substance, cross-section; cable: cable type, cable length, number of conductors |
| Link | Reference node in the tree pointing to an existing segment elsewhere | target segment |
| Segment definition | Type of a segment (like a function definition for functions) | identifying name, displayed name, basic segment definition, navigator display format, allowed parents, preceding sign, property list, numbering rules, available tabs, "do not use anymore", icon |
| Segment template | Reusable, project-specific preset of a segment | unique name, description, segment definition, all segment properties, ordered subordinate segment templates, parts, PLC addresses, macro |
| Pipe class template / Substance template | Project-wide named presets for piping data | name, description; pipe class: nominal pressure level, material, standard, optional part list; both extensible with user-defined properties |
| Piping definition point / piping connection point | P&I diagram objects that attach piping data to an autoconnecting line | piping name, pipe class, substance, state, cross-section/diameter + unit, optional link to a piping planning object |
| Pre-planning macro | File holding a sub-tree of segments (no graphics) | description |

### Basic segment definitions
Structure segment, planning object, PCT loop, PCT loop function, container, piping planning object, cable planning object, plus "other templates" (pipe class, substance). Predefined segment definitions (created on first non-write-protected opening of a project that has none): general structure segment, general planning object, loop, consumer, measuring function, consumer function, general container, general piping planning object, general cable planning object (plus general pipe class and general substance for templates).

### Rules shared by several requirements
- A planning object stands for exactly one device; a macro on it may contain several devices but only one is the central device whose properties the object carries. Each planning object may be linked to at most one main function.
- Full designation of a segment = designations of all superior segments joined with each definition's preceding sign, plus the segment's own designation.
- Tree ordering default: by basic definition in this order: structure segments, containers, PCT loops, PCT loop functions, planning objects, connection planning objects; inside a group by designation (for PCT loops only the identifying number components count). Manual ordering by arrow buttons overrides.
- Structure segments cannot be located below planning objects; PCT loop functions only below PCT loops; containers only below structure segments (not below planning objects or loops); a link may not have children. Which definition may sit below which is configurable per segment definition.
- Fields whose value differs from the assigned segment template are highlighted (yellow background) in the property dialogs; identifying fields and structure/product-aspect fields are never highlighted.
- Linking a function (or 3D part placement) to a segment is the central integration mechanism: it enables DT numbering, data transfer, cross-references, protection and detailed-planning updates.
- A segment can be placed graphically several times; only the first placement may lie inside another segment's box.

## Requirements

### PRE-001 Pre-planning phase and overall workflow `[ext]`
**Shall:** Seized Schematic shall provide a pre-planning mode in which a machine or plant is modelled as a tree of segments before schematics exist, and in which that model later drives creation of detailed planning.
**Details:**
- Purpose: define and describe machine areas as structures, draw first graphical overviews, create rough placeholders for functions or parts not yet detailable, estimate quantities (drives, sensors, PLC I/O), produce first bills of materials and capture long-lead items.
- The pre-planning structure need not equal the final project structure; it may be a manufacturing structure or the later functional structure. In detailed planning it acts as a template.
- Supported operations: view/edit the tree and create segments; reference existing segments through links; output segment data in reports (bill of materials, cost/effort calculation); store specific parts or only function templates; save sub-trees as pre-planning macros; attach macros to planning objects (with placeholder objects); create schematics by drag and drop; show and edit linked planning-object properties on schematic components; draw pre-planning graphically on a dedicated page type; protect functions linked to planning objects; define custom segment definitions and properties; draw simplified single-line schematics (page type single-line) alongside.
- Workflow stages: (1) configure segment definitions, user-defined properties, macros with placeholder objects and value sets; (2) build the tree, enter data, attach macros/parts/templates, optionally import lists from external applications; (3) create detailed planning by placing macros or functions from the tree; a per-segment "pre-planning finished" flag marks readiness; (4) generate reports before and after detailed planning; (5) run checks before and after (segment, definition and user-defined-property checks, completeness checks, user-defined pre-planning-depth checks).
- Segments with errors show a red exclamation mark in the tree; a "check messages available" property can be used as a filter criterion to list only them.
**Acceptance:** Create a structure segment with two planning objects, place a macro from one, run reports and checks; the resulting pages and report rows reference the planning objects.

### PRE-002 Structure segments `[ext]`
**Shall:** Seized Schematic shall let the user create and edit structure segments that represent parts of the project structure.
**Details:**
- A structure segment may stand for one or more structure identifiers (typically function designation) of the later project; the final project structure is derived from these identifiers.
- Reports on a structure segment can aggregate expenditure (time, energy, cost) from subordinate planning objects.
- A structure segment can be drawn as a structure box on pre-planning pages (structure derived from nesting) and on P&I diagram pages (display only, via a generated reference).
- Creation: select the project or a structure segment in the navigator and choose "new structure segment"; if the project has several structure-segment definitions a selection dialog asks for the definition. Edit data in the structure-segment tab and the documents/pages tab.
- Structure segments cannot be created below, or moved below, planning objects.
**UI:** Structure-segment tab: designation (shown in the navigator by default); full designation (read-only, includes superior designations); description (shown beside the designation; may later be transferred as the description of the corresponding structure identifier); segment template (name with select button and a delete button that removes the reference and clears template-supplied values but keeps manually changed ones; only templates matching the segment definition are offered); structure-identifier table with columns structure (identifier block with its preceding sign), visible (editable value, with select button opening the structure-identifier selection), complete (read-only value including superior segments); a properties group (property table for further properties).
- Preceding signs and separators come from the extended project-structure settings and are not editable here.
- Only a single identifier (no separators, no sub-identifiers) may be entered per field; deeper structure is made with further segments. Users should plan one identifier block at a time; the fields may stay empty when the segment is only for grouping.
**Acceptance:** Create a structure segment with function designation "A1" below another with "B"; the complete column shows the combination, and an attempt to create it below a planning object is rejected.

### PRE-003 Planning objects `[ext]`
**Shall:** Seized Schematic shall provide planning objects, each describing one device of the machine or plant at an adjustable level of detail.
**Details:**
- Detail levels: free description of functionality; technical description (free text of features such as power, drive type, pressure, current) plus user-defined properties; function templates of the same device; specific parts of the same device.
- Created in the navigator (menu "new planning object": select segment definition, then edit properties) or by dragging parts (see device creation requirement). Also created by drawing device boxes graphically.
- Planning-object tab fields: designation; full designation (includes superior planning objects and structure segments); description; segment template; technical description; product aspect (shown in navigator by default) with actions "determine new counter" (generates a counter for the product identifier, keeping existing ones, incrementing if the same identifier already exists on the same tree level) and "identifier subclasses" (choose a subclass defined in the online-numbering project settings; creates a new product aspect with counter, discarding any existing one, incrementing on collision); product aspect (full), read-only, including superior segments; a properties group.
- A planning object may be placed under structure segments, containers and other planning objects according to the segment definition rules.
**Acceptance:** Create a planning object, enter a technical description and request a new counter; a second object with the same identifier on the same level receives the next counter.

### PRE-004 Deviating structure identifiers on planning objects `[ext]`
**Shall:** Seized Schematic shall allow planning objects to contribute or override individual structure-identifier components.
**Details:**
- Planning objects (and PCT loops etc.) have single-component properties per identifier block (e.g. location designation single component). The total identifier of the object is its own component plus those of all superior segments and planning objects.
- Prefixing a value with ">" makes superior identifiers be ignored, so the object has an independent structure.
- Without ">" the property adds a separate extra component for that identifier block, e.g. to distinguish different locations inside one loop.
- Setting "only take structure identifiers of structure segments into account" (see general settings) controls whether these single components flow into page identifiers.
**Acceptance:** Enter ">X" as location single component on an object; its full location identifier is "X" regardless of ancestors.

### PRE-005 Segment definitions `[ext]`
**Shall:** Seized Schematic shall type every segment through a segment definition and ship predefined definitions that the user can extend.
**Details:**
- Definition determines the segment's type, allowed parent definitions, available tabs, default properties, numbering behavior, tree display format and icon.
- Predefined set listed in the data model; they are generated when a project without definitions is first opened writable (depending on installed modules).
- Changing a segment's definition afterwards is possible through "change segment definition" (multi-selection allowed when basic definitions agree).
- Segment definitions are stored per project; when macros/segments are copied to another project, used user-defined definitions are copied along.
**Acceptance:** Open a new project in the pre-planning module; the nine predefined definitions exist.

### PRE-006 Configure segment definitions dialog `[ext]`
**Shall:** Seized Schematic shall provide a dialog to create, edit, delete, import and export user-defined segment definitions.
**Details:**
- Not available in multi-user operation.
- Left tree: basic segment definitions as top level, definitions below with displayed names; multiple selection allowed but creation and property configuration are disabled for multi-selection. Basic nodes: structure segment, planning object, PCT loop, PCT loop function, container, piping planning object, cable planning object, other templates (pipe class, substance). Checkbox "only display 'do not use anymore'" filters to deprecated definitions.
- Toolbar: new (opens "new segment definition" dialog), delete (only for definitions not used in the project), import (from another project / file), export (selected definitions to XML, deprecated ones skipped).
- New definition: choose a basic node (or an existing definition to copy), enter a unique identifying name. Name rules: letters in either case, digits and the characters ". - _ &"; must contain at least one dot, not at the start or end; must not start with the vendor-reserved prefix; recommended to begin with a company code; immutable after creation.
- Configuration tab: identifying name (read-only); displayed name (multilingual); navigator display format (format dialog allowing segment data and indirect data of superior/subordinate segments such as template name, part number, device tag of linked function); "can be inserted in" (select dialog of definitions, must save with Apply first for a new one to appear; tick own definition to allow nesting of same type); preceding sign (character placed before the segment's designation in the full designation; default a space); "preceding sign also at beginning" (default off: sign hidden when the segment is the first element); properties group with category selector and table (property name, default value, value chooser; for planning objects also default trade); "do not use anymore" (write-protects the definition; removable when compressing the project if unused); icon chooser (predefined icons per basic type or user file in icon, JPEG, BMP formats).
- For pipe-class and substance predefinitions only displayed name, "do not use anymore", icon and the user-defined property assignment are configurable.
- Segment properties tab: table with row, property (displayed name), write protection (yes/no; fixed when the property itself is write-protected in the property configuration), copy (include value when a project is copied), default value (typed or chosen); buttons new (property selection dialog, appended at the end), delete, move to start / up / down / to end. Order matters in report output. User-defined properties must exist in the project (created in the property configuration or supplied by special base projects, e.g. building automation).
- Removing a property from a definition later does not strip it from segments already holding it; after switching definitions segments can carry non-permitted properties, which project compression can remove.
- Numbering / availability tab: designation numbering group: start value, minimum number of digits (applies to integer part, padded with filler), increment, filler character. Structure-identifier table (per identifier block): write protection (when set, the identifier is shown but read-only; used e.g. to force a user to edit only one identifier block on a structure level) and numbering mode (only when not write-protected): do not number; consecutive (increment counter); number of designation (identifier takes the "number" component of the designation, formatted per designation numbering); from designation (identifier adopts the full designation, overwriting existing values; number formatted per designation numbering). Applies likewise to the symbolic-address single component. For non-structure definitions write protection applies to single components of identifiers. "Available data" table: per tab (data) a display flag to hide tabs such as PLC or macro; rows for tabs not applicable are greyed; a tab holding data is shown regardless.
- A definition imported/copied into another project with an unknown name is created there flagged "do not use anymore"; a check can find segments using deprecated definitions.
**Acceptance:** Create a definition named "ACME.Pump.Type1" under planning object; names lacking a dot or starting with the reserved prefix are rejected; it appears in the select-definition dialog.

### PRE-007 PCT loops and PCT loop numbers `[ext]`
**Shall:** Seized Schematic shall model PCT loops (also called MSR or EI&C loops) with a structured PCT loop number in line with DIN, ISA and NAMUR practice.
**Details:**
- PCT loops are managed like planning objects; macros may be stored, parts and function templates may not. Each is either a loop or a consumer (by definition).
- PCT loop number components: technical facility (optional extra identifier), measurand (process value), processing function(s) (a loop may have several), number (mandatory; for systematic running numbers and for distinguishing loops with equal other components). Components are combined automatically; the result including superior segment designations is the full designation.
- Number is renumbered when loops are copied/pasted according to the segment-definition numbering configuration, and can be renumbered later from the navigator ("number PCT loops") or the property dialog. Other components take part in numbering only if flagged identifying in the numbering settings.
- Standard-conform P&I representation: three flags (relevant to safety, GMP-relevant, quality-relevant). When enabled and added to a property arrangement, extra marker symbols appear at placed measuring points/consumers (distinct shapes for safety, GMP, quality). These flags are also available to reports, labeling and block properties; report forms can map flag values to graphics via an assignment of property value to graphic (three marker graphics are supplied in the graphics library).
**UI:** PCT loop / PCT loop function tab: designation group (technical facility; measurand with select button offering predefined identifiers; processing function with select button, multi-select; number), full designation, description, segment template (as in PRE-002), properties group.
**Acceptance:** Create a loop with measurand "T" and number 1 and processing functions "IC"; full designation contains all components and superior designations.

### PRE-008 PCT loop functions and containers `[ext]`
**Shall:** Seized Schematic shall support PCT loop functions below PCT loops and containers below structure segments.
**Details:**
- PCT loop function = sub-function (measuring or consumer); parts may be stored at it, relevant when it represents a device. Selecting a loop in the "new planning object" menu restricts offered definitions to loop functions; loop functions cannot be created elsewhere.
- Container = apparatus-group element in process engineering; may contain PCT loops and planning objects; stores function templates and external documents/pages, but no PLC addresses, parts or macros; its property dialog has only the general (same as planning object), documents/pages and templates tabs. Insertion only below structure segment.
- Creation honors the PCT loop project settings (identifying properties and hierarchy levels that permit duplicates).
**Acceptance:** Attempting to add a loop function directly below a structure segment offers no loop-function definitions.

### PRE-009 Connection planning objects (piping and cable) `[ext]`
**Shall:** Seized Schematic shall provide piping planning objects and cable planning objects that describe a pipe or cable between a source and a target segment.
**Details:**
- Managed like planning objects; may hold documents/pages, parts and function templates, not PLC addresses or macros.
- Source and target segment are mandatory for validity: entered in the dialog (fields with select button listing all project segments) or implied from the graphical polyline's start and end points when drawn as an open polyline on a pre-planning page. When placed as polyline the dialog fields become read-only; changes happen by editing polyline ends.
- On creation the fields may be left empty; they are filled when the object is first placed.
- "Exchange source and target" command swaps both for selected objects, updating dialog values and the graphic.
- A check reports missing source or target.
- Piping tab: designation, full designation, description, segment template, source segment, target segment, technical description, pipe class (select from the pipe-class templates), properties group.
- Cable: see PRE-010.
**Acceptance:** Swap source and target on a piping planning object drawn between two boxes; the polyline direction and fields change accordingly.

### PRE-010 Cable pre-planning `[ext]`
**Shall:** Seized Schematic shall let cable planning objects carry early cable data and transfer it to detailed cables.
**Details:**
- Typical use: network-like cabling of the whole plant planned before schematics exist.
- Properties on the first tab: cable type (selectable through part selection), cable length, number of conductors. Overall length can be summed in reports.
- Planning-object overview report outputs source/target, planning and construction time, first costs and total cable lengths.
- When a matching function (e.g. cable definition) is placed for the cable planning object, cable type maps to the function's cable type, length to its length with unit, number of conductors to its number of connections (all on its cable tab). Cable planning objects can also be assigned to existing schematic cables so that values are transferred, displayed and reported.
**Acceptance:** Assign a cable planning object with length 30 m to a cable in a schematic; the cable shows length 30 m.

### PRE-011 Pre-planning navigator `[ext]`
**Shall:** Seized Schematic shall provide a navigator showing all segments in a tree view and a list view, with filtering and in-place editing.
**Details:**
- Opened from the pre-planning tab or from the navigators menu in any editor. Top level of the tree is the project.
- Below a planning object are shown its PLC addresses and function templates. Status icons mark: project, each segment type, segment placed several times (or subordinate segment outside its parent's box), non-assigned detailed planning (see below), link, macro stored, main-function template, auxiliary-function template, PLC address, structure box in P&I diagram, piping definition point, piping connection point, external document.
- Non-assigned detailed planning: a node collects objects (pages, functions...) whose segment was deleted; these have no properties; commands "go to (graphic)", "disconnect" (remove assignment) and "delete" apply.
- Sorting as in the shared rules; drag and drop moves segments (hold Ctrl to copy).
- List view columns by default: segment definition name, designation, description, function-designation and location-designation identifiers; further identifier blocks and any property (technical description, power consumption, user-defined) can be added; values editable directly.
- Filter drop-down: list of saved filters (applies to tree and list), "not activated" entry, filter manager (create, edit, delete, copy, export, import), context actions deactivate / reactivate last filter; quick-input rows to alter filter criterion values. In the tree a hidden segment hides its descendants; in the list descendants stay visible.
- Representation configuration chooses displayed properties for list and for non-segment tree objects; the tree text of segments comes from the segment definition's display format.
- Generic table popup items (e.g. configure, copy cell) apply.
**Acceptance:** Apply a filter hiding a structure segment; its descendants vanish in tree view but remain in list view.

### PRE-012 Navigator commands `[ext]`
**Shall:** Seized Schematic shall offer the following context commands in the pre-planning navigator.
**Details:**
- New structure segment; new planning object; new device (planning object) (opens part selection first, then definition selection if needed); copy/paste (copying a structure segment copies the whole sub-structure); insert link (tree only); duplicate (duplicates structure below the item, auto-incrementing designation and identifiers); delete (multi-selection; in tree deletes the whole sub-branch); rename (tree only).
- Place: places functions for the highlighted planning object or template on a schematic, places the segment on a pre-planning page, or places its macro/part macro on a project page; requires the macro to contain the representation type matching the page; macro boxes are placed too so contents can be updated later. Modifier key before placing switches to "individual functions" mode; a secondary key opens the "place device" dialog (macro selection, representation type).
- Place (device): only for planning objects without stored part; if templates exist opens device selection, else part selection; the part goes to the main function, not into the planning object.
- Place functional: finds the part macro of the functional representation type and places as symbol or macro graphic (secondary key opens selection).
- Generate new page from macro (list only; multi-select): creates schematic pages with the macro, named from the object's structure identifiers.
- Update placeholder data: refresh placeholder-object data of selected objects from their assigned macros without opening each.
- Update detailed planning (see PRE-024). Assign / Split (link or unlink function or 3D placement). Number PCT loops (uses the numbering tab settings). Reset to segment template. Change segment definition. Create / insert pre-planning macro. Go to (cross-referenced), go to (all representation types), go to (graphic). Tree view dialog; list with preselection (tree; opens list pre-filtered to the current selection); select in tree (list); configure representation; edit in table; properties (components) and properties (global: device properties).
**Acceptance:** Duplicate a structure with objects named "M1"; the copy contains "M2" with incremented identifiers.

### PRE-013 PLC addresses and symbolic addresses at planning objects `[ext]`
**Shall:** Seized Schematic shall let planning objects (also PCT loops and loop functions) carry planned PLC inputs/outputs that are matched to PLC connection points through symbolic addresses.
**Details:**
- PLC tab table columns: row; direction (input, output, undefined); data type (address range, e.g. BOOL, BYTE, WORD, DWORD); counter (checkbox for inputs, used to tell building-automation input kinds apart); configuration project (indirect); PLC station ID (indirect); CPU (indirect; a CPU is identified as configuration project, station ID and CPU identifier); symbolic address (single component); symbolic address (pre-planning), the concatenation of components from the top node down, copied to the automatic symbolic address when that is empty; PLC address (real address; select button opens a "select for use" dialog that fills the rest of the row from an existing PLC address); symbolic address (automatic; same select dialog; users should not type it manually); function text (automatic); macro ID.
- Example of derivation: structure segment component "HK1", segment "HW2", object "MA9", input row "I1" gives HK1HW2MA9I1; structure segments themselves do not receive a symbolic address.
- Toolbar: return (removes the row from the table but keeps the PLC address data in the database), new (append row, defaults copied from the selected row), delete (multi-select, renumbers; written on close/apply), move up/down.
- Configuration project, station ID, CPU and symbolic address together identify I/O when synchronizing with PLC connection points, for global editing and reporting.
- Macro preparation: a macro to be attached should contain all PLC points and a placeholder object per point using the PLC-address symbolic-address property as an indexed variable (indices 1 to 50). One tab row must exist per macro I/O and rows must follow the graphical order of I/O in the macro.
- A PLC input/output from the tree can be linked ("assign") to connection points on a PLC overview page; the symbolic address and function text flow into the overview; later, physical addresses, channel designations, connection point designations and planned power supplies from the overview flow into the schematic when detailed planning is generated by drag and drop. If a part with PLC function templates is assigned to a linked PLC device, block-wise use can map pre-planned I/O to those templates.
- Planned I/O lists can be exported through an assignment list for PLC configuration programs.
**Acceptance:** Given segments HK1 and HW2 and object MA9 with input row I1, the symbolic address (pre-planning) shows HK1HW2MA9I1.

### PRE-014 Documents, pages and page linking `[ext]`
**Shall:** Seized Schematic shall allow external documents and project pages to be attached to any segment.
**Details:**
- Documents table: file/hyperlink (selected by file dialog, path variables insertable, openable from a context action "open document"); designation (text shown when the hyperlink is placed in reports).
- Pages table: row, full page name, page type, page description; context actions open / open in new window; new (page selection dialog, multi-select) and delete buttons.
- Effects of linked pages: a plot-frame property can show information of the segment placed on the page (for several segments, the graphically first); linked pages appear in the graphical preview; reports of segments output page names and descriptions.
- Assignments are dropped from copies of a segment and when creating pre-planning macros. Pages generated from macros are entered automatically.
**Acceptance:** Assign two pages to a planning object; the object's report row lists both names.

### PRE-015 Macros at planning objects, placeholder values `[ext]`
**Shall:** Seized Schematic shall let a planning object (or segment template) reference a window or page macro whose placeholder objects receive values from the object.
**Details:**
- Macro tab: macro name (select); variant (window macros only; restricts displayed placeholders to that variant; if the variant has just one representation type the selection dialog on drag and drop is skipped; when the macro comes from the assigned segment template the macro cannot be changed but the variant can); information row (shown e.g. when the macro changed after assignment and the stored value sets differ: if pages already exist a button updates the object's data, otherwise data is taken automatically when the dialog first opens; a check can find mismatches).
- Properties table lists placeholder objects and variables of the macro. Values are typed or selected from a value set; choosing a value set in the header row fills the whole column. A cell can reference a property of the planning object (property selection; stored as a property reference), including block properties that reach linked objects (part, main function, PLC data). Values are resolved once at placement and copied to the placed functions.
- Placeholders that must not be edited in pre-planning are flagged before macro creation as not considered in pre-planning and then never appear on the tab.
- If the planning object has no macro but its part carries one, the part's macro is used for placement.
- Placeholder values override planning-object data; for DT purposes, see DT numbering.
- Changing the variant of an already placed macro is propagated through "update detailed planning" with the place-again option.
**Acceptance:** Select a value set on a placeholder column and place the macro; the placed functions carry the values.

### PRE-016 Function templates tab `[ext]`
**Shall:** Seized Schematic shall let planning objects hold function templates that describe the functions of the device without a fixed part.
**Details:**
- Table "device selection" lists templates from the assigned parts first (read-only, order fixed by part order then template order within the part; removed or replaced automatically when the part is deleted or replaced), then templates stored directly (function definition column opens a function-definition chooser).
- Only one main function per planning object is allowed, so templates should come either only from the part or only from this tab.
- To postpone part choice, enter only templates.
- Toolbar: find (part selection; copies templates of a part without assigning the part), new (copy of selected row), delete (multi-select), move up/down; changes persist on close/apply.
**Acceptance:** Copy templates from a part with the find button; the part number does not appear in the Part tab.

### PRE-017 Creating planning objects from parts `[ext]`
**Shall:** Seized Schematic shall allow creating planning objects directly from parts.
**Details:**
- "New device (planning object)": select a part, then (if a structure segment is highlighted and several planning-object definitions exist) a definition; the properties dialog opens with the part number on the Part tab and the part's function templates on the Templates tab.
- Drag and drop of a part from the parts master-data navigator or device list onto a structure segment or planning object creates a planning object below it with the same dialog sequence.
**Acceptance:** Drag a part onto a structure segment; a new planning object holds that part.

### PRE-018 Links `[ext]`
**Shall:** Seized Schematic shall provide links as reference nodes to existing segments and expose link relationships in the property dialog and reports.
**Details:**
- Creation: copy a segment, choose "insert link" on the target segment (multi-selection allowed); or drag with Ctrl+Shift held. Shown with an arrow icon.
- Actions on a link apply to the linked segment (e.g. properties). Nothing may be inserted below a link. Deleting a link leaves the segment; deleting a segment removes its links. "Go to (cross-referenced)" jumps between link and segment. Links cannot be copied alone; to copy a segment with its link, select both segment and the structure holding the link. Links are considered when creating/inserting pre-planning macros under the same condition.
- An indexed property (up to 100 entries) at a segment lists complete designations of linked segments (e.g. a loop with links to another loop and to a structure segment shows each full designation per index); usable in property arrangements on schematics.
- Reports: placeholder elements "linked segments" (all segments inserted as links below this one) and "linked with superior segments" (all places where this segment is linked).
- Automatic links: source and target segments of connection planning objects can be shown as non-deletable links via the tree-view dialog (checkbox "links to cable and piping planning objects"), shown under the source with go-to jumping to the connection planning object. The same dialog toggles visibility of other tree children (PLC addresses, structure boxes, functions...).
**Acceptance:** Insert a link, delete it, the target remains; delete the target, all its links disappear.

### PRE-019 Pre-planning macros `[ext]`
**Shall:** Seized Schematic shall save and insert sub-trees of segments as pre-planning macros.
**Details:**
- A macro holds the highlighted structure segment or planning object with its complete sub-structure; no graphics; only creatable/insertable in the navigator; separate file type.
- Create: file dialog with default directory, file name, optional description (shown as comment when inserting; other fields disabled); overwrite confirmation on name clash. Segment templates used are stored in the macro; links are included under the copy conditions.
- Insert: choose a structure segment (macros containing structure segments cannot go below planning objects), pick the file; the contents appear below the selection. Segment templates missing in the project are added; existing ones are not overwritten, only a reference is set.
- Allows vendor-neutral macros: template names fix the object type, project templates carry the concrete part.
**Acceptance:** Create a macro from a segment with children and insert it elsewhere; identical tree appears.

### PRE-020 Placing function templates, PLC addresses and macros `[ext]`
**Shall:** Seized Schematic shall place functions derived from a planning object onto project pages and link them to it.
**Details:**
- Any number of times; previously placed, unplaced, and any representation type are allowed; the representation type is chosen at placement, independent of page type. Multi-selection is only possible for identical objects.
- Function templates: placing the object places all templates (own and from the part); placing a single template finds and places a fitting function. Found functions hang on the cursor one by one; if none fits, symbol selection opens. Placed functions are linked.
- PLC addresses: function definition is derived from data type and direction; the PLC connection point symbols of single-connection-point definitions are used; symbol selection opens if none found.
- Macros: "place" opens a dialog with part macro preselected and a representation-type list; the macro symbol hangs on the cursor.
- Drag and drop from the navigator onto the editor works for all three.
**Acceptance:** Place a planning object having two templates; two linked functions result, each with a reference to the object.

### PRE-021 Assigning segments to functions and 3D placements `[ext]`
**Shall:** Seized Schematic shall link existing functions or 3D part placements to segments.
**Details:**
- "Assign" attaches the description of the chosen segment (planning object, PCT loop, function template or PLC address) to the cursor; components highlight under the cursor; clicking one transfers the data and links it. Structure segments can only be assigned to structure boxes. Protected functions cannot normally be targets.
- If the target is a main function, parts stored at the object are copied to it. Function templates support multi-selection; the target function overlays the template. For PLC addresses, PLC address, symbolic address, function text and data type go to the connection point.
- A "properties (pre-planning)" action on a function opens the linked segment's dialog.
- 3D placements: with a layout space containing an enclosure or mounting panel with 3D placements, "assign" then click a placement; no data is transferred, only the link. Used in macro projects to link 3D macro contents to segments so the inserted 3D macro brings its part structure into the pre-planning structure.
- "Split" removes the link.
**Acceptance:** Assign a planning object with a part to a contactor coil; the coil receives the part and shows the link.

### PRE-022 Graphical pre-planning `[ext]`
**Shall:** Seized Schematic shall support drawing pre-planning graphically on pages of the pre-planning page type.
**Details:**
- Representations: structure segments as structure boxes, planning objects as device boxes (distinct symbols), either rectangles or polygons (special polygon symbols are provided for both); connection planning objects as open polylines. No connection points or logical connections exist on these pages.
- Structure determination: the page structure itself is irrelevant. Drawing new boxes derives hierarchy from nesting (outermost box becomes a top node; nested boxes become children). Placing existing segments keeps their hierarchy, except when placed inside a box of a different structure or when a box is moved into another segment's box. Graphical planning may begin at any node; non-graphical segments may continue below graphical ones.
- Multiple placement is allowed; only the first placement of a segment may be inside a box; further ones elsewhere yield a message. Further placements are marked with an icon.
- Segments with a placement cannot be moved in the navigator. Deleting a graphically placed segment keeps subordinates; only when all subordinates are unplaced is deletion offered.
- Creating: insert structure box / device box command, draw rectangle, choose definition if several, enter designation in the properties dialog, set further tabs. Polygon variant: insert polygon symbol, draw, "complete polyline".
- Connection planning objects: pick the polyline symbol, click inside a segment box (source), add points, click inside another box (target), complete polyline, choose definition, edit properties.
- Placing existing: "place" on a segment draws a box whose properties are the segment's; "place" on a connection planning object attaches a polyline; drag and drop from the navigator also works.
- Segments placed can be saved in window or page macros to create graphical planning from macros.
**Acceptance:** Draw a box inside another box; the navigator shows the new segment under the outer one.

### PRE-023 Cross-references for segments `[ext]`
**Shall:** Seized Schematic shall display cross-references between segment placements, linked functions and report pages.
**Details:**
- Possible pairs: main placement on a pre-planning page and other placements; PCT loop on pre-planning page and on P&I diagrams; planning object on pre-planning page and its main function on a schematic; segment and its report page; PCT loop on P&I diagram and its report.
- Report cross-references appear at the first placement if a pre-planning report exists for the segment; the setting "auxiliary functions also refer to the device tag list" extends them to other placements.
- Settings: cross-reference display table must select the pre-planning page type and/or P&I diagram page type, plus the relevant pre-planning report types; prefix highlighting is set in the pre-planning general settings per page type.
- Navigation: "go to (counterpiece)" jumps to the counterpart; a jump from a pre-planning-page segment to its linked main function happens only if there are no further pre-planning placements.
**Acceptance:** With cross-references enabled, a planning object box shows a reference to its main function's page.

### PRE-024 Update detailed planning `[ext]`
**Shall:** Seized Schematic shall transfer modified pre-planning data to linked objects in the detailed planning on request.
**Details:**
- Applies to selected segments and all their descendants; multi-selection allowed. Options dialog (each unchecked option leaves its objects untouched):
  - Place macros again: deletes previous placements of macros of the selected objects and places the (possibly new) macros; everything inside a macro box is exchanged.
  - Update device tags and symbolic addresses: renews DTs of placed functions and structure boxes, and symbolic addresses of subordinate segments and placed PLC connection points (e.g. after structure identifiers of superior segments changed).
  - Update value sets of placeholder objects: applies changed placeholder values to placed macros.
  - Update piping data: pipe class, associated properties and substance go from piping planning objects to placed piping definition and connection points; for functions on the piping only pipe class and its properties.
  - Synchronize parts: see PRE-027.
- A side effect of the DT update: functions/representations of a device lacking a reference are linked to the object if the device has only one main function (e.g. contactor contacts, single-line view of a motor whose multi-line view is linked).
**UI:** Dialog with five checkboxes as above.
**Acceptance:** Change a superior location identifier, update with the DT option; placed DTs change.

### PRE-025 Creating detailed planning from macros `[ext]`
**Shall:** Seized Schematic shall generate schematic pages by placing the macros stored at planning objects.
**Details:**
- Placement by "place" onto an existing page (representation type selected), or by dragging planning objects from the tree into the page navigator, or via "generate new page from macro" in the list view (multi-select).
- Page macro stored: a new page is created. Window macro: possibly one new page per representation type; if multiple types/variants exist a dialog selects type and variant, skipped when the variant has a single type. Page names derive from structure identifiers of superior segments; unless "only structure segment identifiers" is set, single components from the planning object are added.
- Multi-selection creates by default one page per macro. With "place several macros on one page", macros are placed consecutively until the page is full, then a new page is started; dropping onto a page node creates a new page directly; dropping onto an existing page uses it if space remains. Macros are placed side by side by default, or stacked when "place macros below each other" is set; distance to margin and spacing apply in the respective direction (spacing relates to the full extent incl. objects outside the macro box).
- Generated pages are entered into the object's page list, flagged as automatically generated by pre-planning; optionally change-protected (see general settings). Macro boxes are placed so contents can be updated.
- A macro for graphical/P&I use can additionally be stored (see extension requirement).
- Update options: place macros again; update placeholder values; and "update macro" on a schematic page, which refreshes a macro box from its source keeping logic data but adopting graphic information such as property arrangements and formatting.
**Acceptance:** Drag three planning objects with macros into the page navigator with "several macros per page" on; macros appear side by side on one page.

### PRE-026 Macro ID `[ext]`
**Shall:** Seized Schematic shall use a macro ID property to match macro contents to templates and PLC addresses unambiguously.
**Details:**
- By default functions in a macro are matched to templates by function definition; with many similar objects (several cable definitions or PLC points) matching fails to disambiguate. Set an equal macro ID at the object template/function and at the function in the macro.
- PLC connection points match PLC rows by equal macro ID plus equal direction; the PLC tab has a macro ID column.
- Macro ID on functions and on segments is also used when exchanging macro variants on P&I diagrams (and other page types with variants) so that DTs, designations and segment assignments survive the exchange.
**Acceptance:** Two cable definitions in a macro receive their own templates through distinct macro IDs.

### PRE-027 Synchronizing pre-planning parts with detailed planning `[ext]`
**Shall:** Seized Schematic shall synchronize parts stored at segments with the parts on the linked main functions.
**Details:**
- Replaces the part information on main functions with that of the assigned segment.
- Algorithm: first compare parts irrespective of order; parts only on the function are removed; parts only on the segment are added keeping the segment order where possible; parts on both keep the function's order and receive part reference data; device settings for synchronization in project device settings apply.
- Preconditions: parts stored at segments; segments assigned to functions. Triggered via the "synchronize parts" option of update detailed planning for selected segments including descendants; a message is shown and must be confirmed. Part placements in a layout space are not touched.
**Acceptance:** Replace the part at a planning object and synchronize; the main function carries the new part.

### PRE-028 Device tag numbering for linked functions `[ext]`
**Shall:** Seized Schematic shall number the device tags of functions linked to planning objects automatically.
**Details:**
- Triggers: placing a template of a planning object, assigning an object to a function, moving an object with linked functions in the tree, moving an object to another structure box graphically.
- Rules follow the online numbering settings for inserting symbols, whether placed as symbol or from a macro; unlinked functions in the same macro follow the macro online-numbering settings. Offline numbering numbers linked functions first.
- Structure identifiers of a function = those of the planning object plus the target page. A product aspect at a structure segment is always part of the identifier structure; for a subordinate object lacking one it is added during numbering.
- DT must stay unique: a product aspect set at the object is tried first; on duplicate a subcounter is added or the highest subcounter incremented by one. Recommend product aspects without subcounters, and at the function only a question mark plus identifier (no counter); that identifier outranks the macro's identifier. Placeholder value-set data outranks object data; object defaults (without question mark) outrank the numbering format.
- PLC connection points belonging to an address entry via the same symbolic address and CPU are not numbered, unless they reference a planning object (only when their PLC box is defined in that object), in which case they follow it. Unlinked inserted functions are numbered independently but respect DTs of existing linked ones.
- DTs are not renumbered automatically when identifiers of an object or superior segment change; use update detailed planning with the DT option.
**Acceptance:** Place two objects with identical product aspect; second function gets a subcounter or incremented counter.

### PRE-029 Extending pre-planning with graphical and P&I window macros `[ext]`
**Shall:** Seized Schematic shall let any segment reference a window macro with pre-planning and/or P&I diagram representations for graphical placement.
**Details:**
- Property "macro for pre-planning and P&I diagram" on the first tab. Dropping the segment onto a matching page type places the macro sections.
- Graphical pre-planning match rule: the macro's top-level segment needs a counterpart of at least the same basic definition; sub-segments existing only in the macro are created and placed; sub-segments existing only in the project are not placed.
- P&I match rule: a counterpart of the same basic definition on the same level and identical sub-structure; then the structures are auto-sorted in the Select structure dialog (project field). If sub-structures differ, macro structures are sorted into existing segments but new segments are created and marked with a "new" icon. If top segment definitions' basic types differ, no automatic assignment: all must be sorted manually.
- Precedence: drop into the page navigator ignores this property and uses the macro tab; drop onto a pre-planning or P&I page uses this property even if a macro tab macro exists (representation type must match). Recommendation: keep detail-planning macros in the macro tab and graphical/P&I ones in this property.
**Acceptance:** Drop a segment with a P&I window macro on a P&I page; the macro appears and its loops are sorted under the segment.

### PRE-030 Segment templates `[ext]`
**Shall:** Seized Schematic shall provide project-specific segment templates that preset segment data.
**Details:**
- A template has a unique name, description, a segment definition and all properties available to segments of that definition (tabs depend on the definition: parts, PLC, macro, etc.).
- A segment may reference one template of the same segment definition; the tree icon is overlaid. On assignment only empty values are filled; existing values are never overwritten; further properties may be added or overridden. Differences are highlighted (see shared rules); only fields with a template value are highlighted.
- Creation ways in the template navigator: new segment template (on a definition node), copy/paste, duplicate, drag a segment from the pre-planning navigator (all data copied; template not assigned back to the segment; nested templates cannot be created this way), import/export.
- Assignment ways: drag template to the tree (creates a new segment with it); drag to a pre-planning page (creates and places); Ctrl+Shift drag onto an existing segment of the same definition (then release mouse first, keys after); the template field in the segment dialog; "assign" in the template navigator to a segment selected on a pre-planning or P&I page. Assigning a template with sub-templates through dialog, import, or external editing transfers only the template's own data and ignores sub-templates.
- Removing the assignment (delete button) removes the template-supplied values but keeps manual ones. "Reset to segment template" overwrites segment values with template values (acts only on selected segments; select nested ones too if wanted).
- Nested templates: a table of subordinate segment templates (new opens a chooser with search over name and description, multi-select, move-right; offered templates depend on the definition configuration, e.g. measuring-function templates for loop templates). Order of the table determines the order of generated children. Dragging a nested template into the tree creates nested segments each marked with a template icon and with automatic-generation value "segment template". "Update segments" propagates template changes to segments; if sub-templates were removed, the user is asked whether to remove child segments. A check finds differences between nested segments and templates (manually added children ignored). Drag and drop inside the template tree moves unused templates to another node of the same basic definition (Ctrl copies) and adopts the new definition; block editing allows setting/removing sub-templates for several templates sharing them.
- A macro in a template transfers to the planning object; manually changed placeholder values stay when the template is reassigned; changes are highlighted.
- Templates inside pre-planning macros are carried along; on insertion missing ones are added, existing ones kept.
- Changing the part in a template changes it on all linked objects (via update segments).
**Acceptance:** Assign a template to a segment having a manually set manufacturer; the manufacturer is retained and other template values fill empty fields.

### PRE-031 Segment template navigator and tabs `[ext]`
**Shall:** Seized Schematic shall provide a navigator for segment templates, pipe classes and substances with tree and list views.
**Details:**
- Tree levels: project; basic definitions; definitions; templates (icon for those with sub-templates); sub-templates; and an "other templates" branch holding pipe classes and substances. List view default columns: template name, template description, definition name, segment designation and description, function and location designation; other templates show name and description in the template columns; further columns are configurable and editable in place. Refresh action available. Same filter, quick input and generic popup behavior as the pre-planning navigator.
- Context items: new segment template (on a definition), new pipe class / new substance (on the matching definition), copy/paste (templates auto-numbered; copying a definition node copies its tree), duplicate (name incremented), export / import (XML), delete (only unused templates; multi-select), rename (tree), update segments (refresh PLC addresses and/or parts of segments from changed templates; only possible if the segments have no manually assigned PLC addresses/parts), assign (needs open pre-planning or P&I page), update placeholder data, change segment definition (only for unused templates), list with preselection, select in tree, properties, properties (global). Rename, update segments, assign and change definition do not apply to pipe classes and substances.
- Segment template tab: identifying name (unique); description (multilingual); subordinate templates table as in PRE-030.
**Acceptance:** Delete a template used by a segment; the operation is refused.

### PRE-032 Pipe classes and substances `[ext]`
**Shall:** Seized Schematic shall manage pipe class and substance templates for piping data.
**Details:**
- Created only via "new pipe class" / "new substance" below the "other templates" branch. Pipe class properties: name, description, nominal pressure level, material, standard; substances initially only name and description. More properties via user-defined properties assigned to the "pipe class general"/"substance general" definitions. Tab fields: identifying name, description, properties group.
- Pipe class parts tab: parts assignable to the class act as filter: at segments only parts of the class can be chosen; for a device or connection with that pipe class in the P&I diagram device selection considers only those parts (depending on selection criteria). Substances cannot hold parts.
- Available for selection at pre-planning segments and at piping definition / connection points. Export/import via the navigator.
- Checks: substance or pipe class on an object not existing as template; parts at connections, functions or segments not matching the chosen pipe class.
**Acceptance:** Assign a pipe class holding two parts to a piping object; part selection offers just those two.

### PRE-033 Protection of segments `[ext]`
**Shall:** Seized Schematic shall support device protection and change protection for segments.
**Details:**
- Device protection (assigned via the protection configuration dialog; automatic for functions with a planning object when the project setting is on): protects part-derived data. Effects: parts cannot be changed (no device/part selection, exchange, edit or add part); function templates cannot be assigned (tab greyed); protected segment, and also its superior and subordinate ones, cannot be deleted; cannot be moved in the tree nor changed graphically; graphical deletion removes only the placement. Other properties remain editable.
- Change protection (manual for pages/functions/segments, automatic in some operations; optionally for generated pages): all properties locked, segment neither deletable nor movable, everything below inherits protection, nothing can be inserted below. Pre-planning changes still flow through update detailed planning. A hierarchical change-protection property tells whether the object itself or a superior one is protected; it also exists for other objects such as interruption points or graphical elements.
**Acceptance:** Mark a segment change-protected; its children cannot be edited and no new child can be inserted.

### PRE-034 Pre-planning reports `[ext]`
**Shall:** Seized Schematic shall provide report types for pre-planning data.
**Details:**
- Structure segment overview (all structure segments with summed time, energy, cost from subordinate planning objects).
- Structure segment plan (one output per structure segment: selected properties such as technical description, power consumption; directly subordinate segments in the data area).
- Planning object overview (all objects with expenditure, documents, parts, PLC addresses; with suitable forms also building-automation function lists and piping/cable object reports with substance, pipe class, source and target).
- Planning object plan (data-sheet style, one per object: parts, PLC addresses, subordinate segments; also usable for piping objects).
- Segment template overview and plan (per template: parts, and properties of segments using it).
- Pipe class overview and substance overview (also per-item sheets with suitable forms), manually placeable as embedded reports.
- Assembly/module overview (assemblies and modules; a record-type property separates them; used for hook-ups).
- Parts entered only at planning objects can be included in parts lists, summarized parts lists and bills of materials when the "pre-planning part" option is on in the parts settings. Other reports (device tag list, terminal diagram, PLC diagram...) can include planning objects linked to main functions via dedicated placeholders in forms.
- Placeholder texts for links in forms (see links).
**Acceptance:** Generate a planning object overview; each object appears with its parts and PLC addresses.

### PRE-035 Hook-ups `[ext]`
**Shall:** Seized Schematic shall output hook-ups (mounting accessory drawings and tables) for planning objects.
**Details:**
- Hook-ups are assemblies in parts management: assemblies under a mechanics product group, subgroup hook-up general; accessory parts as components under hook-up accessories. A graphic requires a macro stored for the assembly in the part's schematic-macro property.
- Assign by choosing the assembly in the planning object's part tab (recommended: always the same part row, e.g. row 10, so the hook-up is recognizable and protected from overwriting); the user setting "break up assembly" in part selection must be off, otherwise the component parts are assigned. A property shows the first hook-up assembly part of the object.
- Output via the assembly/module overview report with a product-group filter restricted to hook-ups (default output includes all assemblies and modules); a start page is chosen. Supplied forms contain a placeholder that is replaced by the part's reporting macro graphic.
**Acceptance:** Report with hook-up filter outputs one page per used hook-up assembly.

### PRE-036 Building automation support `[ext]`
**Shall:** Seized Schematic shall support function lists for building automation according to VDI 3814 and EN ISO 16484.
**Details:**
- Dedicated basic project, forms and properties. Form is organized by sections and columns; section 1 shows PLC I/O counts derived from the PLC tab: binary outputs (switching), analog outputs, binary inputs (signaling), counter inputs, analog inputs; type is determined by direction, data type and counter flag. Sections 2 to 8 use predefined user-defined properties.
- Output through the planning object overview report with the VDI 3814 form (variants exist).
- BACnet-compliant list: PCT loop functions represent software functions (one per PLC input/output) located below loops; each by default has a PLC row, address assignment optional; further forms provided.
- A sort-code property keeps report and manufacturing/labeling export order equal to the navigator order when chosen as sort category.
- Automation scheme: draw an overview on a P&I diagram page and show total I/O counts per planning object by property arrangements; a "zero as blank" display option hides zeros; path-wise placement uses automatic Y coordinate (column-wise layout) or automatic X (row-wise, e.g. for NFPA projects) display options, with page/plot-frame properties delivering the resulting coordinate.
**Acceptance:** Planning object overview with the VDI form shows the right I/O counts per object.

### PRE-037 Importing pre-planning data `[ext]`
**Shall:** Seized Schematic shall import segment lists from Excel and delimited text files with field mapping and a reviewed synchronization step.
**Details:**
- Excel preparation: define a named range containing the data (headers optional) in the workbook. Text files require a header row and a separator.
- Import dialog: type of data source (Excel, text); data source (file selection dialog depending on type); target structure segment (preset from selection; lists all structure segments); field assignment scheme (select or edit); options: ignore errors (otherwise abort on first error); overwrite existing planning objects (same name; otherwise unchanged); do not generate new structure segments and planning objects (only update existing, ignore others); delete missing objects at re-import (segments gone from the source are shown as deleted in the next dialog and removed unless action none, otherwise kept); update segments from segment templates after import (transfer template data incl. sub-templates and generate nested segments; if off, nested segments are not created until "update segments").
- Excel data source dialog: file; table (all sheets and named ranges; a filtered range appears as a special filter entry importing only filtered values); column names in header row (if off the headers are ignored and fields numbered).
- Text data source dialog: text file; header row always on; separator: blank, tab or any other single character.
- Field assignment dialog: scheme management (new, save, copy, delete, import, export; only user-defined schemes editable; description). Table: status (green: field found in source; yellow: absent, row ignored and deletable); external field; level (hierarchy level of the generated segment; rows with equal level form one segment); segment definition (type created from the record); property (chooser); identifying (mandatory: at least one per object type, matching and sync use these); filter (single value = equality; comparison expressions like "> 100" allowed). Toolbar: new and delete. Rows without property are ignored. Alternative identification by an object-ID property, suited to updating existing segments: level is then 0 for the identified object, 1, 2... for subordinate objects (identified by designation). Object IDs can be exported with manufacturing/label data.
- Synchronize dialog: filters (as navigator; note: an active filter does not limit the import, all data is imported according to actions, so deactivate filters and review actions); table columns: line, status, action, mapped properties, segment definition identifying name, full designation; status filter: all, changed, deleted, identical, new. Status/actions: new (import or none), identical (none), deleted only in project (delete or none), changed (change or none; differing cells dark grey with tooltip showing project value), invalid (not assignable, e.g. ambiguous definition or designation; none). Default actions come from the import options.
- Auto-created segments get automatic-generation value "import". A segment template assigned by import transfers only its own data.
**Acceptance:** Import a sheet with 3 new and 1 changed row; the sync dialog shows 3 new and 1 changed and applies chosen actions.

### PRE-038 General pre-planning settings `[ext]`
**Shall:** Seized Schematic shall provide project settings for protection and schematic generation.
**Details:**
- Device protection when creating functions (functions linked to objects get device protection when placed, assigned or generated; protects parts and deletion).
- Change protection when creating pages (pages from macros and their contents locked; updates only via update detailed planning).
- Take into account only structure identifiers of structure segments (when on, object single components go only to functions with function template; when off they are applied to page identifiers and all functions on the page).
- Keep page names when inserting page macros (on: stored names kept; off: names start at 1; collisions with existing pages always renumber).
- Place several macros on one page; distance to margin; space between macros; place macros below each other (only with several-macros option; spacing applies in Y rather than X).
- Page type / prefix table for highlighting cross-references with a prefix.
**Acceptance:** Turn on change protection; generated pages refuse edits.

### PRE-039 Measurand and processing function identifiers `[ext]`
**Shall:** Seized Schematic shall let users predefine identifier lists for PCT loop measurands and processing functions.
**Details:**
- Two settings pages, each a table of identifier and description with new button; rows entered in place. Entries appear in the selection dialogs on the PCT loop tab (measurand single choice; processing function multiple choice). Without predefined processing identifiers the user types one freely. Identifier is a letter (processing functions). Generic table popup applies.
**Acceptance:** Add measurand "T" and see it in the loop's measurand chooser.

### PRE-040 PCT loop numbering and uniqueness settings `[ext]`
**Shall:** Seized Schematic shall let users define which properties identify PCT loops and where duplicate designations are allowed.
**Details:**
- Identifying components beyond number: technical facility, measurand, processing function. With none, all numbers share one sequence using the increment; with some, numbering runs group-wise per distinct identifier combination. These properties also take part in duplicate detection. Start value, increment etc. are configured per segment definition.
- Allow identical designation: "No" (unique project-wide) or "up to level in tree" with a level number: designations may repeat across different branches at or above that level but must be unique below any one segment of that level (including all deeper descendants). Example: with level 2, T3 under two different level-2 segments is fine while two T31 under the same level-2 segment is an error. Violations are reported by a check.
- Always transfer the loop's number to subordinate loop functions (also across intervening planning objects). If off, functions are numbered separately with their own identifying properties group (same semantics as for loops), and "allow loop functions of identical designation" (off = unique project-wide, violations checked).
- Retain leading zeros during numbering: on keeps leading zeros of designations and identifiers in copy/paste numbering (A00001 to A00002, B02 to B003 with min digits 3 and filler 0); off removes them (A00001 to A002, B02 to B003).
**Acceptance:** Level 2 setting: duplicate loop designation in different level-2 branches is accepted, within one is rejected.

### PRE-041 Pre-planning depth and check runs `[ext]`
**Shall:** Seized Schematic shall check segments against user-defined mandatory property sets.
**Details:**
- Settings table: row, name (shown as message text), segment definition (a specific definition, a basic definition category, or all), up to ten mandatory properties (property chooser; standard or user-defined). A property fails if empty, not enabled (flag), or "undefined" in a list. Checks run only when selected in the check-run scheme.
- Further checks (by description): segments and definitions validity; PCT loop designation duplicates; loop function duplicates; missing source or target of connection planning objects; template-vs-object macro data mismatch; nested segments vs templates; pipe class / substance missing as template; parts not matching pipe class; segments using "do not use anymore" definitions; completeness of detailed planning per segment; piping source/target mismatch; contradictory piping directions; connections within a piping with other pipe class than the definition.
**Acceptance:** Define a depth check requiring technical description; objects without it produce messages.

### PRE-042 P&I diagram project settings `[ext]`
**Shall:** Seized Schematic shall provide project settings controlling P&I diagram coloring, junction gaps, piping-oriented connection logic and direction arrows.
**Details:**
- Coloring group: "with assigned segment" (components and pipings linked to a segment that has a color are drawn in it; the segment text in the navigator uses the color; off disables all colors); "in pipings (without assigned segment)" (only if the former is on; also colors unlinked components of a colored piping).
- Display gaps for connection junctions: automatic gaps per EN ISO 10628-1: crossing pipings of equal line width interrupt the vertical one; of different width the thinner one. Off: no gaps; special junction-with-gap symbols can be inserted manually.
- Piping-oriented connection logic: on aligns all connections of a piping in one direction during connection update, enabling arrows and automatic symbol alignment; off sorts connections by device tag (possibly contradictory directions) and disables dependent settings; meant only for old projects. Changing it requires regenerating connections (offered by prompt).
- Direction-arrow group (needs the logic on): automatically display direction arrows (at begin and/or end of autoconnecting lines and wherever the piping continues: angles, junctions, splicers); arrow symbol (name and selection dialog); placement (begin / end / both); minimum distance between consecutive arrows (unit follows the user length-unit setting): when closer, arrows at angles/junctions are dropped first, start/end arrows kept. A manually placed arrow suppresses the automatic one on that line; an empty-graphic arrow symbol suppresses it deliberately.
**Acceptance:** With minimum distance larger than a line section, only start and end arrows remain.

### PRE-043 P&I diagram page type and content `[ext]`
**Shall:** Seized Schematic shall provide a P&I diagram page type for process engineering drawings.
**Details:**
- Uses: process piping representation, plant overview with instrumentation, functional overview drawings of machines.
- Content classes: basic (purpose and type of apparatus/machines, identification numbers, characteristic sizes, pipings with nominal size, pressure level, material and class, general data on apparatus, pipings and control valves, measuring/control functions with identification, motor data) and additional (energy designation, flow rate, quantity; flow paths and directions; type of important devices; main materials; platform height and approximate vertical position; control valve reference identification; part-section designations).
- The page origin is at the lower left and pages are never rotated when the standard changes.
- Page property "structure segment for the P&I diagram" assigns the structure segment under which inserted loops are sorted.
**Acceptance:** A new P&I page has its origin at lower left.

### PRE-044 PCT loops on P&I diagrams `[ext]`
**Shall:** Seized Schematic shall draw PCT loops and loop functions with P&I symbols selected by PCT type and let users place them from the navigator or the symbol palette.
**Details:**
- PCT type matrix: rows (general, control system, process computer, PLC) against columns for activation site/implementation (on-site, measuring station, control room, measuring station not visible, control room not visible); each cell gives one symbol of the P&I symbol library. PCT type is chosen in the PCT loop tab property table before placing; afterwards it is read-only, but changing implementation and activation site on the symbol-data tab changes symbol and type.
- Placing from the navigator: with a P&I page open drag the loop/function onto the page, click a start point, drag to size, click to place; backspace before placing opens symbol selection. A loop may be placed multiple times, even on different pages; "go to (graphic)" jumps to it.
- Insert via the symbol palette: set page property "structure segment for the P&I diagram" (via page properties, new property, value chooser listing structure segments); pick a P&I symbol, drag onto the page, size it, choose segment definition, fill the designation group (technical facility, measurand, processing function) and other data; the loop appears below the page's structure segment in the navigator and stays on the cursor for repeated placement until cancelled. Alternative: the select-structure dialog shown on insertion.
- Symbol data tab: symbol (graphic) group with number/name and selection button, preview; implementation and activation-site groups choose the variant; changing the symbol adapts these options.
**Acceptance:** Select type "PLC / control room"; the placed symbol matches the matrix cell.

### PRE-045 Structure segments and visible designations on P&I diagrams `[ext]`
**Shall:** Seized Schematic shall show structure segments as structure boxes on P&I pages and display shortened loop designations.
**Details:**
- Drag a structure segment onto the page: a reference is created and placed as structure box carrying the segment's identifiers; the box appears below the segment in the navigator (own icon). Segment and hierarchical-segment properties are displayable at the box. A segment may be placed multiple times (one box around all objects or several with the same DT), boxes may be polygons. "Go to (graphic)" jumps to the box. Changed identifiers are transferred by update detailed planning with the DT option.
- Visible designation: for loops/functions inside a structure box the designation omits the part of the structure given by the box; when the object belongs to a different structure, a leading ">" shows the reduced form. A separate full designation includes all superior identifiers.
**Acceptance:** A loop inside a box for structure "A" shows no "A" part; outside it, the reduced designation is prefixed ">".

### PRE-046 Piping definitions `[ext]`
**Shall:** Seized Schematic shall let users define which components, connection symbols and autoconnecting lines form one piping.
**Details:**
- Piping definition points: (a) place a piping planning object (menu "place", drag onto an autoconnecting line, or "assign" to an existing point): data of the object flows to the point and a reference exists; (b) draw a piping definition point from the P&I command group directly on an autoconnecting line without pre-planning; properties are entered on the piping definition tab (piping name, pipe class, substance, state, cross-section/diameter and unit). Holding the mouse button while sweeping across lines places a point on each crossed line. Piping connection points define the piping at the start of an autoconnecting line and can also be assigned an object later.
- Substance state changes (heat exchangers, shut-off valves etc.): add further points with the same piping data before and after the device, entering the state.
- Piping definition tab fields: piping name; pipe class and substance (chooser of templates); state (free or choose from values already used for the substance); cross-section/diameter (chooser from parts management values; used as device-selection filter) and unit (taken from the chosen value, otherwise selectable); properties group.
**Acceptance:** Place a piping planning object onto a line; the point shows the object's pipe class and substance.

### PRE-047 Piping route, source/target and route editing `[ext]`
**Shall:** Seized Schematic shall determine the route and direction of a piping and allow editing of both.
**Details:**
- Route: set by the potential transfer defined in the connection point logic of functions (the route continues through a component if a suitable transfer exists). With piping-oriented logic off, source/target follow the same rules as ordinary connections.
- Exchange source and target: via the "source and target" command on the linked piping planning object (flow direction on the diagram follows if source and target functions are linked to planning objects matching the object's source and target segments), or via the "exchange source and target" property at a piping definition point (only allowed when the linked planning object does not fully specify source and target). A check reports mismatches between diagram and pre-planning.
- Edit piping route command: after selecting a piping definition point the piping's lines are highlighted (color from the user setting for potential tracking; candidate lines in the external-symbol color) and flow direction is shown temporarily by arrows. Cursor icons show whether the line under the cursor can be added, removed, or not changed; click toggles membership and adapts connection-point logic automatically. With piping-oriented logic off, connection definition points are inserted where the direction of a section contradicts the piping, with exchange switched on. Holding Shift extends the route beyond components that do not pass the piping by default, highlighting lines at the limiting component. End via complete-action menu item or space bar. It can also be started with a piping object already selected in graphic or navigators, opening the page as needed. With logic and automatic arrows on, use the command mainly to add/remove lines.
- Permanent flow display: automatic arrows (see settings) or manual direction-arrow symbols (two variants in the special library) whose variant may need adjusting via update or route editing.
**Acceptance:** Remove one autoconnecting line from a piping; it is no longer highlighted and its connection logic changes.

### PRE-048 Piping data transfer `[ext]`
**Shall:** Seized Schematic shall propagate piping data (name, pipe class, substance, properties, diameter) along a piping.
**Details:**
- Piping data = pipe class, substance and their template properties. They can be displayed at piping definition points, connection definition points and partly functions; property source objects (piping definition point, piping planning object, pipe class, substance, connection, connection definition point) exist only when the item has a value.
- Behavior mirrors potentials/signals: name, class and substance cross a function according to its connection-point potential transfer; functions flagged "with signal isolation" (pumps, control valves etc.) stop the transfer.
- Piping planning object placed or assigned: pipe class, substance, properties and connection cross-section/diameter (unit from the project default for process-engineering connections) go to the point.
- Entry: pipe class and other data can be set at connections, connection definition points and partly functions (substance not at functions); recommended to set them only on definition points and piping planning objects. Deviations from the chosen template are highlighted; choosing the class again transfers its data and removes manual entries.
- Priority: pipe class at a connection > at connection definition point > at piping definition point. A check reports connections within a piping whose class differs from the definition's.
- Connection update transfers name, class, substance and the linked planning object to connections. Connection properties cannot be shown on the connection itself, only at definition points; an "empty" connection definition point on a line can be used to display them (property selection then offers sources "piping planning object", "connection definition point", "connection").
- Connection numbering has a "piping data" format element to number sections by piping number/name.
- Update from pre-planning (update detailed planning) overwrites existing piping data at linked definition points; if none of an object's points has class/substance, only the graphically first point receives it; functions along the piping also receive data. Without planning object, updating a point (navigator action) pushes its changes to connections and functions.
- Junction with separate substance: see junction requirement.
**Acceptance:** Set class at a definition point and a different class at a connection definition point on the same line; the section after the latter carries its class.

### PRE-049 Piping-oriented connection logic and automatic symbol alignment `[ext]`
**Shall:** Seized Schematic shall determine flow direction per whole piping and align inserted symbols accordingly.
**Details:**
- Default (logic off): direction per connection section from device tags, or from graphical positions if the "determine source and target from placement" setting is on; contradictions are possible.
- Logic on: whole-piping direction; without direction-defining functions (definition points, pumps) the graphically first connection decides; direction-defining functions override.
- Check for contradictory direction definitions (opposing pumps, manual exchange overrides).
- Symbol alignment while inserting: moving a symbol over an autoconnecting line switches to the variant whose connection points fit (e.g. rotating a left-right symbol on a vertical line); a key cycles through matching variants. With logic on, process symbols of the categories air compressor, pump, ventilator, compressor, check/control valve and crusher align to the flow direction (for pumps second connection point is input, first is output). With logic off, alignment follows neighboring source/target logic or connection points.
- Reducer alignment: symbols whose two connection points differ in cross-section rotate so the smaller one faces the neighbor with the smaller cross-section; requires connection-point cross-sections entered at source and target functions in a property holding per-connection-point values separated by a paragraph mark in forms: with nominal diameter prefix, with number and unit, or number only.
**Acceptance:** Insert a pump on a horizontal line with flow left to right; its inlet faces left.

### PRE-050 Junctions for pipings `[ext]`
**Shall:** Seized Schematic shall provide a junction connection symbol with three connection points for pipings.
**Details:**
- Two points pass through; the third is where the branch ends. Placed on an autoconnecting line it creates a new pipe segment rather than a complete second connection (A, B, C joined at junction D yields connections A to B and from the junction branch toward C, as one piping continuation).
- Insert via the symbol command group "junction" button (more-button expands it). Variants chosen in the properties dialog; the junction is marked by an arrow in the symbol on a special hidden-by-default layer for connection symbols; hidden layers are shown during insertion and in the dialog so the correct variant can be picked; a key toggles display of invisible elements on a page. Two special symbols exist: angular and straight-line junction.
- Symbol data tab: symbol group (name, chooser, preview) and "separate substance at junction": on = branch carries a different substance, no piping data crosses the branch connection point; off = same substance, data forwarded.
**Acceptance:** Turn on "separate substance"; the branch does not inherit the main line's substance.

### PRE-051 Gaps and interruptions of pipings `[ext]`
**Shall:** Seized Schematic shall draw crossing gaps and explicit interruption symbols on P&I diagrams.
**Details:**
- Automatic gaps through the setting; manual gap symbols (three variants) exist.
- Piping interruption symbol (for when a piping overlaps another symbol such as a container): from the special library choose the interruption variant for vertical or horizontal section, click the two positions between which the line is to be interrupted; the piping remains logically intact, only the drawing is interrupted; repeat for others; cancel with escape.
**Acceptance:** Interrupt a vertical piping behind a container; the connection stays, the line is hidden between the points.

### PRE-052 Containers and container connection points on P&I diagrams `[ext]`
**Shall:** Seized Schematic shall place containers and container flanges on P&I diagrams.
**Details:**
- Commands "container" and "container connection point" in the P&I command group. A container is drawn with a fixed non-scalable symbol or a special scalable box; symbols are from the special library; backspace after choosing the command opens a symbol selection pre-filtered to the same function category.
- Container connection points (flanges) belong to a container when their insertion point lies inside its enclosing rectangle; their default connection point type is process engineering.
**Acceptance:** A flange dropped inside a container rectangle is assigned to it.

### PRE-053 Fill patterns `[ext]`
**Shall:** Seized Schematic shall support area fill patterns on P&I diagram pages.
**Details:**
- Closed graphical elements (rectangles, polylines, arcs...) have a fill property under their format properties: no fill, single-color fill, fill pattern, single-color fill with pattern (the latter two reveal a pattern sub-level with a predefined pattern selection and its settings). On other page types and for boxes (structure, device boxes) and closed comments on every page type only no fill / single-color fill exist.
- Display settings can be copied via copy/paste to elements with matching display properties. Patterns are editable only on P&I pages; copied to another page type the pattern is shown but can only be removed by editing the fill property.
**Acceptance:** Paste a patterned rectangle onto a schematic; pattern displays, only "no fill" can be chosen.

### PRE-054 Exchanging macro variants and structure dialogs `[ext]`
**Shall:** Seized Schematic shall preserve identities when macro variants are exchanged on P&I pages and shall let users integrate segments through dedicated dialogs.
**Details:**
- Matching of functions to exchange defaults to function definitions or graphical positions; a unique macro ID on functions and segments (loops etc.) keeps DTs, designations and segment assignments across variants. Works for other page types having variants too.
- If the new variant adds segments, the select-structure dialog opens; if segments become superfluous and their placements vanish, the delete-planning-objects dialog opens.
- Select structure dialog (opened also on inserting loops through the palette, and on inserting clipboard copies or macros with linked segments): source (tree tab with the original hierarchy; list tab with columns as in the navigator; multi-select only if no node and its descendant are selected together) and project (target structure with all placed and unplaced segments; new ones marked). Buttons: insert (selected source below selected project node; selecting a superior inserts the full structure), assign (map a project segment to a source segment of same basic definition so an existing loop gets the graphic; assigned items bold with status icon; pressing again undoes; whole structures can be assigned by selecting matching nodes), undo (moves the item with its superior structure back). Project-side popup: new structure segment (only on a structure segment) and properties. Checkbox "number segments": device tags and designations are numbered locally using the numbering tab settings; off = not numbered.
- Delete planning objects dialog: tree table with designation, action (delete / none), and check columns graphical pre-planning, P&I diagram, detailed planning showing existing placements; deleting a superior object also deletes subordinate objects with placements; optional extra columns (definition name, description) via configure representation.
**Acceptance:** Exchange to a variant with fewer loops; the dialog lists the loops to delete and honors "none".

### PRE-055 Coloring and hiding by linked segments `[ext]`
**Shall:** Seized Schematic shall color or hide P&I objects according to segments they are linked to.
**Details:**
- Set the segment property "color for P&I diagram" (color chooser) and enable the "with assigned segment" setting; descendants' objects take the color; segment text in navigator shown in that color. "In pipings (without assigned segment)" colors the remaining parts of colored pipings.
- Alternative property "layer for color and visibility" (layer chooser): colors via the layer; if the layer's visible flag is cleared, the graphics and property placements of the components on the piping are hidden but the piping line stays visible; to hide the line itself, assign the same layer on the connection-graphic tab of the piping definition point. Layer print/background settings affect components, not the piping. Colors background, inverse to background and watermark also affect property placements. Containers that are piping targets are hidden by default; give their segment another layer to avoid this.
- Color transfer changes component and piping colors but keeps colors of property placements on the piping. A layer setting at a segment has priority over the color property for the same and subordinate segments.
**Acceptance:** Assign a hidden layer to a segment; the linked components at the piping disappear while the line stays.

### PRE-056 Window macros with P&I data `[ext]`
**Shall:** Seized Schematic shall store and insert P&I page sections containing segment-linked components.
**Details:**
- A window macro may contain loops, loop functions, containers, planning objects, piping planning objects etc.; inserting it into another project brings the segments along.
- Insert: in the macro palette navigate to a macro of representation type "P&I diagram", click its tile (type is shown in the info area), click to position. New structure identifiers of contained devices are added to the project's identifier table per the user setting (alphabetical or at end). The select-structure dialog sorts contained segments into the existing structure. If devices are contained and online numbering is set to prompt, an insertion-mode dialog allows numbering.
**Acceptance:** Insert a macro with two loops; the structure dialog opens and both loops land below the chosen segment.

### PRE-057 Block properties for PCT loops `[ext]`
**Shall:** Seized Schematic shall allow format definitions that combine several properties into one displayed block property.
**Details:**
- Each indexed block property has a format property; the format property defines which properties contribute and how, the block property shows the resulting data.
- Procedure: on the loop/function tab add the format property from the property selection; in its value format dialog move properties from the available list to the selected list; per element choose category entry, minimum number of digits and filler character, and conditions under which the element is hidden; confirm. Then add the matching block property to show the concrete values (reopen the dialog if not refreshed).
**Acceptance:** Define a format combining measurand and number; the block property shows "T 001" style text.

### PRE-058 Pipings navigator `[ext]`
**Shall:** Seized Schematic shall provide a navigator for substances, pipings, states and their definition points.
**Details:**
- Tree: project (shown only when several projects are open), substance, piping name, state, placed piping definition point, placed piping connection point. List shows substance, state, placement by default plus optional properties (pipe class, temperature). Selecting a point shows its placement in the graphic preview. Filter, quick input as in other navigators.
- Context items: edit/delete revision marker (when a changed object in a revision is selected), delete (after prompt; also removes graphic placements), place (create a new point with the selected name; modifier keys as in pre-planning), update piping (push changed data from definition/connection points to connections and functions; multi-select; linked planning object data included), go to (graphic), insert into search results, edit in table, properties.
**Acceptance:** Delete a piping name in the navigator; its definition points disappear from the pages.

### PRE-059 Connection pre-planning `[ext]`
**Shall:** Seized Schematic shall let users create connections between device connection points before devices or connections are placed on pages.
**Details:**
- A connection has a device source and device target; cables can be planned unplaced as well.
- "Interconnect devices" dialog (from the devices tab extras): source device preset from the selection; target device chosen via select button; connection points of each shown in a column; user selects equal numbers on both sides (unequal selection yields as many connections as the smaller side; if more points are selected than cable cores exist, only available cores are connected).
- Wire/conductor mode: "generate connections".
- Cable mode: use an existing cable (cable DT chooser) or a new one (cable type via part chooser plus entering a cable DT); optional "edit cable" checkbox opens the cable edit dialog afterwards; new cables appear in the cable navigator.
- Prerequisite: at least two devices with connection points.
**Acceptance:** Select 3 source and 2 target points; two connections result.

### PRE-060 Placing connected functions `[ext]`
**Shall:** Seized Schematic shall place all directly connected functions and connections of an already placed function in one step.
**Details:**
- After unplaced connections exist, drag a device onto a page, select it, and run the "connected functions" command from the insert tab: all directly connected unplaced connections and functions are placed. Update the view afterwards.
- (Related area: automatic function generation by numbering pattern is described in the connections area.)
**Acceptance:** Placing the connected functions of a device puts its neighbors and the wires between them on the page.
