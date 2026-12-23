# Harness Design: Component Definition (Part View)

## Overview
The Seized Schematic harness design module keeps its own component library, and every entry in that library is edited in a "part view": a tabbed editor that holds the common data of a component (identification, manufacturing data, documents, tags, accessories, links to the main E-CAD master data) plus type-specific properties and, where relevant, a 3D window and one or more 2D windows. This area specifies what a library entry of each type contains, how pins and wire content are defined, how accessories and alternatives are linked, how 2D symbols are produced, and how the component navigator and creation flows work. The definitions made here are consumed later by the 3D harness workspace, the nailboard, cable drawing and reports (those are separate areas); this section only fixes what the library must store and how it must behave.

## Concepts and data model

**Library item (part).** A record in the component library. Every item has a type (see HPRT-001), a part number, a part variant identifier, a category, and the common tabs of HPRT-004 to HPRT-011. Items may own a 3D window (a 3D model with pins, leading paths, clip points ...) and zero or more 2D windows (symbols for nailboard and cable drawing).

**Item type groups.**

| Group | Types |
|---|---|
| Electrical components | connector, wire, cable, prefabricated cable, ribbon cable, terminal, connectable object, and the device categories of HPRT-017 |
| Special electrical components | splice, fuse, light, capacitor, resistor |
| Parts / connector components | part, connector housing, hook-up, lock system, backshell, cable duct |
| Leading parts | leading part, clip, grommet |
| Assemblies | assembly, device |
| Attached parts and accessories | wire terminal, cavity seal, multiple seal, cavity plug, label, user-defined accessory, cable tie |
| Surface protections | loom, wrap tape, flexible tubing, braided sleeve, shrink tubing, generic surface protection |
| 2D elements | drawing border, drawing header, nail, 2D symbol, wire symbol |
| Tools | tool, crimp applicator |

**Connectable object (generic term).** Any component to which wires can be attached: connectors, terminals, connectable objects proper, the device categories of HPRT-017, special electrical components, and wire terminals used as stand-alone objects. All of them are built from pins.

**Pin architecture.** A connectable object owns pins of four kinds: single pin, grouped pin (one 3D element standing for several pins), ribbon grouped pin (a row of pins for flat cable), and inline ribbon grouped pin. Each pin carries designations, a color, wire-handling data (extra length, stripping length, coating), sealing data (cavity size, sealed flag, cavity plug flag, wire terminal flag) and lists of eligible accessories. Global pin settings give defaults for all pins of the object; per-pin detail settings override them when the pin is flagged "customize".

**Pin naming by object kind.**

| Kind | Primary designation | Full pin name pattern |
|---|---|---|
| Connector | pin designation | pin designation : connection point designations |
| Connectable object | plug designation (no pin designation) | plug designation : connection point designations |
| Terminal | terminal designation (per level) | terminal designation : connection point designation - level |
| Relay/contactor, device categories, special components | connection point designation only | connection point designations |

**Required-accessory flags (object level).** Five booleans: multiple seal, cavity seal, wire terminal on pin, wire terminal, cavity plug. They declare what a placed instance of the object must receive in a 3D document.

**Cable content tree.** A cable (or prefabricated cable) is described by a tree of nodes: insulator (parent for wires and shields), wire (always inside an insulator or twisted node), shield (only as child of an insulator; may contain wires, insulators, shields, twisted bundles, strength members), twisted bundle (container, holds no data except name and twist factor), strength member (only inside an insulator or shield). Ribbon cables have a flat list of wires and strength members.

**Cross-cutting rules.**
- Numeric lengths use the unit settings of the application; entering a bare number completes the unit from the default of the matching quantity.
- A part cannot be saved while mandatory fields (marked with an asterisk) are empty.
- Parts whose status is "Obsolete" are shown struck through in the library list, cannot be chosen in the component navigator and are flagged by document checks when used.
- Library items placed into an assembly or device are referenced, not embedded: later changes to the referenced item take effect in the assembly only after it is reopened.
- Dependencies on other areas: the 3D workspace (placement, auto-routing, attached part auto-placement, checks/tasks), nailboard and cable drawing documents with their display configuration sets, the formula editor, the user-defined property editor, library import/export and synchronization with the main E-CAD master data database.

## Requirements

### HPRT-001 Library item types and their windows `[ext]`
**Shall:** Seized Schematic shall provide a component library whose items belong to a fixed set of types, each with a defined combination of type-specific properties, a 3D window and a 2D window.
**Details:**
- Sections common to all types: global properties, additional info, accessories (where applicable), and the main-platform properties tab for synchronized parts. Type-dependent: type-specific property section, 3D window, 2D window.
- Availability matrix (S = type-specific properties, 3 = 3D window, 2 = 2D window; "opt" = optional, can be added by the user, "req" = always present):
  - Connector, terminal, connectable object, sensor/switch/pushbutton, relay/contactor, signal device, splice, capacitor, resistor, fuse, light: S, 3 (req), 2 (opt).
  - Protection device, converter, transmission path, measuring instrument/test device, voltage source/generator, transformer, rectifier, amplifier/controller, brake, coupling, modulator, field distribution device, heater, power switchgear, terminator/filter, valve, PLC, motor, logic item, inductor, semiconductor: 3 (req), 2 (opt); the matrix lists them without a separate special-property column, but each still exposes the pin-settings block of HPRT-012/013.
  - Wire, cable, prefabricated cable, ribbon cable: S only (no 3D, no 2D).
  - Part, connector housing, hook-up, lock system, backshell, cable duct: 3 (req), 2 (opt); cable duct also has S; the others have no special properties.
  - Leading part, clip, grommet: 3 (req), 2 (req, one default 2D window exists from the start).
  - Assembly, device: 3 (req), 2 (req).
  - Wire terminal: S, 3 (opt), 2 (opt). Cavity seal, multiple seal, label, cable tie: S only (label and cable tie additionally allow an optional 2D window). Cavity plug: S (cavity size). User-defined accessory: no windows.
  - Loom, wrap tape, flexible tubing, braided sleeve, shrink tubing, surface protection: S only.
  - Drawing border, drawing header, nail, 2D symbol, wire symbol: a 2D window only.
  - Crimp applicator: S only. Tool: nothing.
- The library list view shows a computed "connectable object type" column for connectable objects (derived from the pin kinds used in the 3D model).
**UI:** Library list with item type icons; item opens in a tabbed part environment.
**Acceptance:** Create one item of each type and verify only the windows and sections listed above are offered.

### HPRT-002 Creating library items `[ext]`
**Shall:** Seized Schematic shall let the user create a new library item either through a type-selection wizard or directly inside a category that already implies the type.
**Details:**
- Wizard path (menu Library > Create > Part): step 1 choose part type; step 2 choose subtype (where a type has subtypes); step 3 enter basic data: optional part number, category, and a few type-specific starter properties; "Finish" opens the new item in a type-specific editor tab.
- Category path: select a category that has a part type assigned and run "New part"; the editor opens with the type predetermined.
- In both cases the user must fill at least all mandatory fields before saving.
- Newly created parts are not yet synchronized with main master data; the platform-properties tab appears only after a successful synchronization (see HPRT-008).
**UI:** Create-part wizard (type page, subtype page, basic data page); category panel with New part command.
**Acceptance:** Create a connector via the wizard and a wire via a wire category; both open with the right editor and cannot be saved without mandatory data.

### HPRT-003 Part variants `[ext]`
**Shall:** Seized Schematic shall support part variants: parts with identical part number but different variant identifier.
**Details:**
- Create via context action "New variant" on an existing part (copy of that part). The default identifier of a new variant is "1".
- Variant identifier: at most 3 characters, unique within the part number.
- Delete a variant via context action "Delete parts".
- All variants of a part number share the same version; creating a new version of one variant produces an independent new part (it leaves the variant family).
- Variants share part number, ERP numbers and category.
- When a variant is created from the main E-CAD module, the harness-specific data (2D and 3D windows) is not copied into the variant; the recommended practice is to create variants in the harness module whenever such data exists.
**Acceptance:** Make a variant, check the identifier "1", try a 4-character or duplicate identifier (rejected), and verify the 3D window is copied when created in the harness module.

### HPRT-004 Global properties: categorization `[ext]`
**Shall:** Seized Schematic shall give every library item a global properties tab whose categorization block holds identification, numbering and life-cycle status.
**Details:**
- Part number (mandatory) and part variant identifier (mandatory) identify the item.
- Category (mandatory) subdivides parts of the same type; family (optional) groups items of different types that are used together in one harness. There are no predefined categories or families: they come into existence when a name is typed while creating a part, and later parts choose from existing entries in a drop-down. A category can also be picked from a tree chooser opened by a button beside the drop-down. The family value also feeds the "fixed length check" (alternative cable of the same family with suitable length).
- ERP number: reference to the external ERP system. Up to ten ERP numbers exist in synchronized libraries; the library field maps to ERP/PDM number 1 of the main platform. Each ERP number must be unique among numbers of the same level (e.g. two parts may not share ERP/PDM number 3). Others are edited on the platform-properties tab.
- External numbers table: columns Type (internal, cross-reference, supplier, manufacturer), Company (drop-down of companies) and Number. Rules: an internal number is shown automatically as "internal no." on the placed instance; for supplier and manufacturer types several rows with different companies are allowed and become selectable lists on the instance; a cross-reference number links supplier and purchaser and does not appear in reports or tables of the nailboard.
- Part status with values: work in progress, approved, released, under appraisal (default), active, obsolete, stipulated. Obsolete parts are struck through in the library, cannot be selected in the component navigator, and their use is reported by document checks.
**UI:** Fields as above, external numbers as an editable grid, status drop-down.
**Acceptance:** Save two parts with equal ERP/PDM number 3 (rejected); mark a part obsolete and verify it is struck through and missing from the navigator.

### HPRT-005 Global properties: manufacturing and attributes `[ext]`
**Shall:** Seized Schematic shall store manufacturing data used for the bill of materials and automatically managed attributes on each item.
**Details:**
- Manufacturing block (not offered for 2D elements): "use in bill of materials" checkbox; cost per item and weight per item (value entry, unit completed from application settings, with a tooltip listing available units and highlighting the default); lead time; temperature range (single value or range); product color (used only for reports, no effect on drawing appearance); quantity per packaging (minimum deliverable number of units).
- Attributes block: creator (login name of the creating user, set automatically but editable); version; creation date and modification date (system-managed, read-only).
**Acceptance:** Create a part, verify creator is the current login and dates cannot be edited; toggle the bill-of-materials flag and check report inclusion.

### HPRT-006 Additional info tab `[ext]`
**Shall:** Seized Schematic shall provide an additional info tab with user-defined and free properties, attached documents, a preview image, a description and tags.
**Details:**
- User-defined properties: "Add" picks from properties defined in the user-defined properties editor. A "free properties" button creates ad-hoc properties; they appear in the properties panel and the component navigator. Free-property types (choose via context menu): yes/no (checkbox), color (drop-down), date (default today, editable by keyboard or calendar), text (default type for new properties), with units (number or range auto-completed with the default unit of the chosen quantity; another unit may be typed). Names can be picked from a drop-down of previously used names. Free properties are editable only if the application setting "editable free properties" is on.
- Attached documents section: see HPRT-007.
- Preview: defaults to the 3D model view (or 2D drawing for 2D items). "Load" lets the user select a bmp, png, jpg or gif image; "Clear" restores the automatic preview.
- Description: long free text.
- Tags: a "new tag" entry adds a tag to the library and assigns it to the current item immediately; the available-tags list shows checkboxes to assign existing tags. Tags are search criteria in the library view and the component navigator.
**Acceptance:** Add a date free property, set a tag, search for the tag in the navigator and find the part.

### HPRT-007 Attached documents `[later]`
**Shall:** Seized Schematic shall let a library item carry documents as linked files, embedded files or web links.
**Details:**
- Three kinds: a link to a file location (e.g. network folder) so the document stays current; a copy embedded in the library item (independent of the original afterwards); a hyperlink to a website.
- Add through "Add" in the attached documents grid. Embedding is chosen with a "download file" checkbox, which also sets the "attached" column. The grid shows the document name for embedded documents and the path for linked ones; a description text can be entered per document.
- Double-click opens the document with the associated application when installed.
- Attached documents are included in export/import of libraries, categories and single parts. They also appear in the properties panel of the placed component and in a documents tab of the component navigator.
**Acceptance:** Attach one of each kind, export and re-import the part, confirm all three persist.

### HPRT-008 Main-platform properties tab `[later]`
**Shall:** Seized Schematic shall show a tab with the main E-CAD master data properties for parts that have been synchronized with the master data database.
**Details:**
- Visible only for already synchronized parts. A newly created part must be saved and closed, then synchronized; until then the part is greyed out in the list with a tooltip stating it is not yet synchronized.
- Because of the large number of properties, the table has a filter (matches property identifiers and names) and a "filled properties" view that hides empty ones.
- Some properties have validity rules (for instance format restrictions on ERP/PDM numbers); invalid input is refused.
- Part and property mapping between the harness library and master data differs between regular cables and prefabricated cables (see HPRT-023).
**Acceptance:** Open an unsynchronized part (tab absent), synchronize, reopen (tab present, filter works).

### HPRT-009 Function definitions tab `[later]`
**Shall:** Seized Schematic shall let the user assign the pins of a connectable object to function definitions that are used by the main E-CAD module.
**Details:**
- Applies only to parts built from pins: connectors, terminals, connectable objects and special components (single, grouped and ribbon grouped pins).
- Every pin must be assigned to some function definition; the part cannot be saved while the "unassigned pins" list is non-empty.
- Function definition list actions: move to top / up / down / bottom (moves function definitions in the list, or pins within a definition); edit function definition (replace selected definitions by another type chosen in a pop-up; if the new type has fewer slots, surplus pins are highlighted in red and must be reassigned); remove (removes definitions or unassigns selected pins); add (new definition from a pop-up).
- Unassigned pins list actions: "generate pins based on function definition" (creates pins for all empty slots, placed in a default pattern around the 3D origin; disabled when no slot is empty); "assign to new function definition" (creates a new definition of the chosen type for the selected pins, adding further definitions of the same type if selected pins exceed the slot count; disabled without selection); "assign default function definitions" (replaces all existing definitions by defaults for all pins; the choice depends on the pin count and, for connectors, the gender; disabled if the part has no pins).
- Context menus: on a pin, "edit pin" jumps to the pin in the detail pin settings; on a function definition, "unassign pins".
- Drag-and-drop of pins (single or multiple) between definitions or into the unassigned list.
- The connector gender property and the gender function definition are linked (HPRT-014).
**UI:** Two-pane window (definitions with child pins; unassigned pins) with toolbar buttons above.
**Acceptance:** Create a 4-pin connector, assign default definitions, remove one pin from a definition, verify save is blocked until reassigned.

### HPRT-010 Accessories and alternative parts `[ext]`
**Shall:** Seized Schematic shall let a library item reference accessory parts and alternative parts.
**Details:**
- Accessories are linked parts handled together with the main item when it is placed in the workspace; their purpose is evaluation in reports.
- "Add" opens the component navigator; each added accessory gets a "mandatory" flag (on by default, can be cleared) and a number/units column holding either a count or a length.
- Remove via Delete key or context menu "Delete".
- Alternative parts: same add/remove mechanics; they permit swapping the main item in a workspace, e.g. when stock is missing. Only items of the same item type as the main part may be listed.
- Assemblies and devices additionally allow "non-graphical" accessories (HPRT-029).
**Acceptance:** Add an accessory with length 150 mm, remove it by key; try adding a different-type alternative (refused).

### HPRT-011 Component navigator (part chooser) `[ext]`
**Shall:** Seized Schematic shall provide a component navigator dialog for selecting library items wherever other items must be referenced.
**Details:**
- Toolbar: update (re-sync with current library state); search text field (searches part numbers, descriptions, designations; start by button or Enter); tag drop-down filter; "stop active query" (clears all filters); library selector listing the libraries linked to the project (links are defined at project level in the 3D workspace).
- Category tree: shows the categories of the active library arranged per the category tree application setting; content depends on the caller (only relevant types are shown).
- Parts list: columns can be reordered by dragging, hidden by dragging off the header and recovered through a column customization window (context menu "customize columns", then drag back or "show this column"). Part number and part state columns can never be hidden. Header menu: sort ascending / descending (also by clicking the header, with an arrow indicator), autofit column, autofit all columns.
- Side panes: preview; user-defined and free properties tabs; documents tab (attached documents of the item).
- Query pane: number of pins (enter a value and Enter); connectable object type buttons; connector (pin) type buttons; all buttons start active (everything visible), clicking one hides that group. A condition table with one row per condition (property, operator chosen from a list depending on the property, value); all rows are combined with AND; "start query" runs it, "stop active query" cancels.
- Obsolete parts are not selectable.
**Acceptance:** Query "no. of pins = 4" AND a property condition and verify only matching connectors listed.

### HPRT-012 Shared pin settings: required flags and global pin settings `[ext]`
**Shall:** Seized Schematic shall provide, for every connectable object type, an object-level "required" group and a global pin settings block that apply to all of its pins.
**Details:**
- Required group (five flags): multiple seal, cavity seal, cavity plug, wire terminal on pin, wire terminal. When "wire terminal on pin" is required, the first wire terminal in the wire terminal list is placed on every pin of the instance in a 3D document; when a wire gets connected, the terminal automatically moves to the wire end, and moves back onto the pin if the wire is rerouted elsewhere. When "multiple seal" is on, individual pins cannot be flagged sealed or get individual cavity seals; adding a seal in the global settings then only allows multiple seals.
- Global pin settings: fixed extra length (length added automatically to a wire when it is connected to the pin); stripping length (insulation length to strip); preferred coating (material of the thin metal layer on the pin base material); cavity size (diameter of the cavity that accepts a seal or plug); cavity plugs list; wire terminals list (any number; the auto-place command searches the list for a suitable one); cavity seals list (any number, searched likewise). Lists are filled by "Add" and the component navigator.
- Terminals, wire terminals and special components show the same group; for wire terminals only the cavity plugs, cavity size, wire terminals and cavity seals items appear.
**Acceptance:** Set "wire terminal on pin" on a connector, place it, connect a wire, verify the terminal moves to the wire end.

### HPRT-013 Detail (per-pin) pin settings `[ext]`
**Shall:** Seized Schematic shall provide a per-pin table that overrides global pin settings.
**Details:**
- Detail settings take priority over global settings. The table lists all pins.
- Columns/fields: customize checkbox (first column; enables the individual wire terminal, cavity plug and cavity seal lists for that pin); full pin name (pattern depends on object kind, see data model; pin designation and connection point designations are bound to the same data in the 3D window, changes propagate both ways); color (pin color in the 3D window); fixed extra length; stripping length; cavity size; wire terminal required, sealed and cavity plug flags (cavity plugs can be chosen directly, seals and terminals through their own lists); coating.
- For relays/contactors there is additionally a contact/coil index per pin (synchronized with the main platform property of the same meaning). For terminals there is a level and a terminal designation (HPRT-016).
- Add/remove pins via the table context menu ("add pin", "add pins") or an add button at the upper right. Pins can be created in the table only if the 3D model contains a grouped pin or a ribbon grouped pin; individual (non-grouped) pins must be created in the 3D model.
- Multi-select editing is supported.
- For selected pins with customize active, the lists wire terminals, cavity plugs, cavity seals are editable (any number of terminals/seals).
**Acceptance:** Select three pins, set extra length once, activate customize on one and give it a distinct seal list; verify the other pins keep global values.

### HPRT-014 Connectors `[ext]`
**Shall:** Seized Schematic shall support connector items with a 3D model, optional 2D symbols, gender, a mating component and the shared pin settings.
**Details:**
- A connector is a component to which wires attach. The 3D window models the connector and pins; a 2D window is not present by default and is added via Part > Windows > Add (HPRT-040). The 2D window automatically gets one connecting point (HPRT-042).
- Connector-specific: gender (not set / male / female; used in reports; bound to the gender function definition so that switching the function definition from "plug for male pins" to "plug for female pins" sets the gender to female); mating component (drop-down of connectors in the current library).
- The connectable object type is derived automatically from the kinds of pins in the 3D model and shown as a library column.
- Pin naming: pin designation : connection point designations.
- Required group, global and detail pin settings per HPRT-012/013.
**Acceptance:** Change gender function definition and check the gender property follows.

### HPRT-015 Connectable objects `[ext]`
**Shall:** Seized Schematic shall support a generic connectable object type for pin-bearing items that fit no other category.
**Details:**
- Same properties as connectors (required group, mating component, global and detail pin settings) except that pins have a plug designation instead of a pin designation. Full pin name: plug designation : connection point designations; plug designation and connection point designations are linked to the 3D window.
- "Connectable object" is also the umbrella term for every component to which wires may be connected.
**Acceptance:** Create one, verify no pin designation column and the plug designation in the full pin name.

### HPRT-016 Terminals and terminal levels `[ext]`
**Shall:** Seized Schematic shall support terminals as multi-level connectable objects.
**Details:**
- A level property can be set per pin (or per pin of a grouped pin) in the 3D window or in the detail pin settings. Example: a two-level terminal with levels "L1 : Level 1" and "L2 : Level 2", sides "A" and "B", four pins with terminal designations 1, 2, 2, 1; pin full name pattern "terminal designation : connection point designation - level", e.g. "1:A - Level 1".
- In the 3D workspace the terminal has a terminal designation holding one value per level; changing a level's value rewrites the terminal designation of all pins on that level. Therefore the library should give all pins of one level the same terminal designation (strongly recommended); unique per-pin designations are allowed but are overwritten by such a change and can cause problems in terminal strips (see the terminal strip area).
- Rest of the properties: required group, global and detail pin settings as HPRT-012/013; full pin name pattern includes the level; pin designation and connection point designations are linked to the 3D window.
**Acceptance:** Edit the designation of level 2 in the workspace and verify all level-2 pins change.

### HPRT-017 Device-category connectable objects `[later]`
**Shall:** Seized Schematic shall offer a family of device categories that behave as connectable objects with a 3D window, an optional 2D window and the shared pin settings.
**Details:**
- Categories and their role (each follows HPRT-012/013; each has an automatically created connecting point in an added 2D window):
  - Relays and contactors: switching devices; per-pin contact/coil index; pin full name has only connection point designations; 2D symbols usable in nailboard and cable drawing.
  - Sensors, switches and pushbuttons: pushbuttons/switches, proximity and limit switches, light barriers, level detectors, and analog or digital sensors; 2D symbol usable in the nailboard.
  - Signal devices: signal lamps, acoustic signal devices, display devices, data recorders, measuring instruments.
  - Protection devices (disconnect supply on abnormal conditions, e.g. surge protectors, RCCBs, lightning arresters), converters (convert energy form), transmission paths (data/signal channel devices), measuring instruments and test devices (create signals and capture responses), voltage sources and generators, transformers, rectifiers (AC to DC), amplifiers and controllers, brakes (current-controlled), couplings, modulators, field distribution devices (interface between I/O blocks and fieldbuses), heaters, power switchgear (e.g. circuit breakers), terminators and filters, valves (e.g. solenoid valves), programmable logic controllers, motors, logic items (logic circuits, industrial computers), inductors, semiconductors.
- The 2D symbol of a measuring device, amplifier/controller is described as usable on nailboard and workdesk documents; others on nailboard and cable drawing.
- The pin full name for all of these is the connection point designations only; they are linked with the 3D window.
**Acceptance:** Create a motor and a PLC; both offer identical pin-settings sections and accept a 2D window.

### HPRT-018 Special electrical components `[later]`
**Shall:** Seized Schematic shall support splices, fuses, lights, capacitors and resistors as special electrical components with pins and type-specific data.
**Details:**
- Special properties per type: splice (connection type abutting or overlapping; for overlapping an embedded length = overlap length of wires; splices are also called inline wire terminals); fuse (time to respond, rated current); light (power consumption, rated current); capacitor (capacity, max. voltage); resistor (resistance, power dissipation).
- General properties: color (3D color) and size (diameter of the 3D representation).
- 3D representation: by default a sphere representing the pins; its color and radius can be changed but it cannot be moved from the origin; custom graphics can be imported to enrich it. Older special components lacking 3D graphics remain compatible; an upgrade process adds the 3D representation with identical size and color to the former version.
- Optional 2D window usable in nailboard, cable drawing; the connecting point is placed at the centre pointing right along the horizontal axis (HPRT-042).
- Required group, global and detail pin settings, pin name = connection point designations.
**Acceptance:** Create an overlapping splice with embedded length; verify field enablement.

### HPRT-019 Wires `[ext]`
**Shall:** Seized Schematic shall support wire items with electrical and visual properties.
**Details:**
- Cross-section (mandatory; area in mm2 or AWG): AWG shows a single value when the metric value lies within 5 percent of the converted AWG value, otherwise a range. The AWG field is filled automatically when a square-unit cross-section is entered. (AWG: a numeric gauge system in which smaller numbers are larger wires, steps of about 20.6 percent of area.)
- With insulation (checkbox): on, the outside diameter must be entered; off, the outside diameter is calculated automatically.
- Outside diameter (mandatory, includes insulation); min. bending radius factor (multiple of outside diameter); max. resistance; max. voltage; max. current.
- Electrical class: user-defined classification (high voltage, data, control ...), used as default for the wire occurrence and changeable later; checked by tasks to keep incompatible classes out of the same bundle; also used by automatic routing based on electrical classes.
- Material code (short form, e.g. PVC); wire strands (number); color (3D color; nailboard and cable drawing may lighten or darken it so that, for example, white wires remain visible on a white background); stripe color; imprint (printed marking).
**Acceptance:** Enter 2.5 mm2 and verify AWG auto-fills; toggle insulation and verify outside diameter becomes editable.

### HPRT-020 AWG to metric conversion `[later]`
**Shall:** Seized Schematic shall convert AWG sizes to metric dimensions using the standard formulas and provide the reference chart.
**Details:**
- AWG (ASTM B258) sizes with several zeros may be written as a number of zeros or as n/0 (0000 = 4/0 ...).
- Outside diameter in mm = 0.127 x 92^((36 - n)/39); cross-section in mm2 = 0.012668 x 92^((36 - n)/19.5); n = gauge number (0000 treated as -3, 000 as -2, 00 as -1).
- Example n = 1: 7.348 mm and 42.409 mm2.
- Reference rows, listed from the smallest wire upward as AWG: outside diameter mm / cross-section mm2 (inch diameters follow from mm / 25.4 and are shown to 3-4 significant digits): 40: 0.080/0.005; 38: 0.101/0.008; 36: 0.127/0.013; 34: 0.160/0.020; 32: 0.202/0.032; 30: 0.255/0.051; 28: 0.321/0.081; 26: 0.405/0.129; 24: 0.511/0.205; 22: 0.644/0.326; 20: 0.812/0.518; 18: 1.024/0.823; 16: 1.291/1.309; 14: 1.628/2.081; 12: 2.053/3.309; 10: 2.588/5.261; 8: 3.264/8.366; 6: 4.115/13.302; 4: 5.189/21.151; 2: 6.544/33.632; 1: 7.348/42.409; 1/0: 8.251/53.460; 2/0: 9.266/67.400; 3/0: 10.405/84.970; 4/0: 11.684/107.160. Odd sizes in between follow the same formula, rounded to three decimals.
**Acceptance:** AWG 10 yields 2.588 mm and 5.261 mm2.

### HPRT-021 Cables: properties and content tree `[ext]`
**Shall:** Seized Schematic shall support cable items whose internal structure is a tree of insulators, wires, shields, twisted bundles and strength members.
**Details:**
- Cable-level properties: outside diameter (mandatory; an "auto compute" link derives it from the wire list); min. bending radius factor (multiples of outside diameter); max. voltage (phase to ground); max. line voltage (between phases in 3-phase systems); fixed length (set if the cable is delivered only in a fixed length; the "fixed length check" task may suggest swapping to a family member whose length fits when the cable in a 3D document is needlessly long or too short); electrical class (default for the cable occurrence, as for wires).
- Node types and rules: wire (cannot exist alone; must be inside an insulator or twisted node); insulator (should be the parent of wires and shields); shield (metal layer against interference; braided, foil, tube or conductive material; only below an insulator; may contain wires, insulators, shields, twisted bundles, strength members; if conductive the workspace lets the user toggle its connection state: through the context menu of the shield, or through dedicated buttons that show up for a selected shield end); twisted (two or more insulated wires twisted together; holds no wires by itself, they must be added manually); strength member (non-conducting stranded element for pulling strength; only inside an insulator or shield).
- Property availability per node: Wire: name, color, stripe color, multi-color, min. bending radius factor, product color, imprint, material, cross-section, resistivity, max. current, max. voltage, wire strands, insulation, outside diameter. Insulator: name, color, product color, imprint, material, thickness (wall). Shield: name, color, product color, cross-section (only when conductive), imprint, material, conductive. Twisted: name, twist factor. Strength member: name.
- Meaning of fields: color = appearance in 3D; product color = color coding system to identify conductors (in synchronized libraries the master data wire/shield name maps here); cross-section = metal area in mm2 or AWG; imprint = printed identifier; material; max. current, max. voltage; resistivity (maximum allowed); insulation (checked: outside diameter manual; unchecked: calculated); wire strands; thickness of insulator wall; conductive (only then may a shield be attached to a pin, or be treated like a wire when mapped onto a grouped pin); twist factor = twists per unit length; multi-color enables stripe color.
**Acceptance:** Build insulator > shield(conductive) > 2 twisted wires; auto-compute outside diameter; verify illegal nestings (wire at root) are refused.

### HPRT-022 Cable and ribbon cable mapping `[later]`
**Shall:** Seized Schematic shall let a cable item carry pre-defined connectable objects and wiring so a ready-made unit can be placed at once.
**Details:**
- "Connectable objects" section: via the component navigator assign connectable objects to the two cable ends; one end may be left empty. For a standard cable the allowed objects are connectors, connectable objects, terminals and assemblies; for a prefabricated cable any connectable object (no special components, no assemblies) and zero, one or two may be saved; for a ribbon cable connectors, connectable objects or terminals, but only objects containing a ribbon grouped pin, and not those whose ribbon grouped pin has the inline option.
- Wire/pin mapping table: for each wire and each end object, pick a pin from a drop-down; a checkbox leaves a wire unconnected at that end.
- When the cable is placed in the 3D workspace, the mapped objects are inserted with it.
**Acceptance:** Map a 3-wire cable to two connectors, place it in a workspace and verify objects and wires appear.

### HPRT-023 Prefabricated cables `[later]`
**Shall:** Seized Schematic shall support prefabricated cables as cables with a mandatory fixed length and up to two mapped connectors.
**Details:**
- Same property set and node tree as HPRT-021 except fixed length is mandatory (the length of the prefabricated cable). Fixed length check task applies likewise.
- Mapping as in HPRT-022.
- Difference to regular cables: how parts and part properties are mapped when synchronizing to main master data (regular cables and prefabricated cables are treated differently during synchronization).
**Acceptance:** Saving without fixed length is refused.

### HPRT-024 Ribbon cables `[later]`
**Shall:** Seized Schematic shall support ribbon cables as flat parallel-wire cables.
**Details:**
- Width (mandatory) and height (mandatory; given by wire diameter); an "auto compute" link derives both from the wire list.
- Max. voltage (phase to ground), max. line voltage.
- "Fixed lengths only" option: enables a list of the lengths in which the cable is supplied; when a ribbon cable in a 3D document is longer than the longest listed length, the fixed length check task reports it.
- Wire list contains wires and strength members. Wire properties: name, color, stripe color, multi-color, product color, imprint, material, strands, cross-section, resistivity, max. current, max. voltage, min. bending radius (multiples of outside diameter), insulation (manual outside diameter when on, computed otherwise), outside diameter. Strength member: name only.
- Mapping per HPRT-022.
**Acceptance:** Enter lengths 1 m, 2 m with "fixed lengths only"; a 3 m ribbon in a document triggers the check.

### HPRT-025 Mechanical parts `[later]`
**Shall:** Seized Schematic shall support purely mechanical library parts: part, connector housing, backshell, hook-up and lock system.
**Details:**
- "Part" is the term for purely mechanical elements. Connector housing (mechanical body holding pins), backshell (cover of a connector), hook-up (mounting/installing aid) and lock system (access restriction) behave exactly like a part.
- No type-specific properties.
- Each has a 3D window (for use in devices, assemblies, workspace and workdesk documents) and optional 2D window (added by Part > Windows > Add) for the nailboard and cable drawing.
**Acceptance:** Create each; verify no special property section.

### HPRT-026 Cable ducts `[later]`
**Shall:** Seized Schematic shall define cable ducts as straight segments used by routing.
**Details:**
- Two variants: slotted (conductors may enter/leave anywhere along sides and ends, never through top or bottom) and solid (conductors enter at one end and leave at the other only). Slotted ducts have breakable tabs (fingers) separated by slots.
- Properties: width and height of the profile; delivery length (segments may be shortened on site); solid checkbox (no fingers/slots); finger width and slot width (editable only when solid is off); color.
- Interacts with placing ducts, unrouting, manual routing, auto routing of wires and cables, active dimensions and tasks in the 3D workspace.
**Acceptance:** Tick solid and verify finger and slot width become read-only.

### HPRT-027 Leading parts, clips and grommets `[later]`
**Shall:** Seized Schematic shall support leading parts, clips and grommets that define bundle paths.
**Details:**
- Leading part: defines the way of bundles; can be a T-node whose internal ways run from entry to exit points. The 3D window defines the leading path and the 3D shape. The default 2D window carries the nailboard shape.
- Grommet: ring (metal, plastic, rubber) inserted into a hole to protect passing cables; same structure as the leading part (leading path in 3D, 2D shape for nailboard).
- Clip: holds bundles at single points; the 3D window defines the clip point layout and shape; one 2D clip point is created automatically per 3D clip point.
- Each item always has one default 2D window; for each end point of the leading path in 3D a 2D end point is created automatically; the end point arrow should point out of the shape.
**Acceptance:** Add an end point in 3D and verify a 2D end point appears.

### HPRT-028 End points and clip points in 2D `[later]`
**Shall:** Seized Schematic shall create 2D end points and clip points that mirror 3D ones and align the symbol in the nailboard.
**Details:**
- End points represent leading-path ends of leading parts and grommets; clip points represent the clip point of a clip (exactly one per clip).
- They mark where and in which direction paths (cables, wires, bundles, surface protection) enter/exit; they are not drawn in the nailboard.
- They cannot be created, deleted or renamed in the 2D environment; the user places (moves/rotates) them onto the symbol to correspond to real alignment.
**Acceptance:** Attempt to delete an end point in 2D (not possible); move it and see symbol alignment in nailboard.

### HPRT-029 Assemblies and devices `[later]`
**Shall:** Seized Schematic shall support assemblies and devices as pre-assembled compositions of library items.
**Details:**
- Assembly: simple 3D units such as connector with pin mappings, housings, backshells, grommets. Device: pre-assembled complex appliances. Both are placed in one step. They have no type-specific properties; each has 3D and 2D windows (2D symbol used in nailboard/cable drawing when the "prefer assembly/device symbol" option of the document is on).
- May contain connectors, connectable objects, terminals, mechanical parts (parts, housings, backshells), leading parts including clips and grommets.
- Accessories tab: additional "non-graphical" items (invisible in 3D but evaluated in reports). Allowed types: all connectable objects (connectors, connectable objects, terminals), wires, mechanical parts (parts, backshells, connector housings), leading parts with clips and grommets, labels, user-defined accessories, and every kind of protective covering or binding (cable ties, looms, wrap tapes, flexible tubing, braided sleeves, shrink tubing, generic surface protection). Uncountable ones (wires, surface protections) get a length in the properties panel of the 3D window.
- Changes in an included library item show in the assembly/device only after it is reopened.
- Libraries from a defined older version upgrade by splitting stored assembly/device compositions into individual parts.
**Acceptance:** Edit a connector inside an assembly; assembly is unchanged until reopened.

### HPRT-030 Cable ties `[later]`
**Shall:** Seized Schematic shall define cable ties used to bind bundles.
**Details:**
- Mandatory properties: max. bundle diameter and cable tie width. Color (appearance in documents).
- Optional 2D window for the nailboard with an automatically created connection point.
**Acceptance:** Save without max. bundle diameter (refused).

### HPRT-031 Cavity seals, multiple seals and cavity plugs `[later]`
**Shall:** Seized Schematic shall define seals and plugs that attach to pins.
**Details:**
- Cavity seal: crimped onto the wire terminal to fix the wire position in the housing cavity; placed on a pin with a wire connected. Properties: diameter (range of wire outside diameters it suits) and cavity size.
- Multiple seal: one seal covering several cavities; can be placed on a connectable object (connector, connectable object, terminal) or special component in a 3D document; placed automatically when the object has the multiple-seal requirement.
- Cavity plug: fills and seals unused cavities; placed on a pin with no wire. Property: cavity size.
**Acceptance:** Place a plug on an unwired pin and a seal on a wired one.

### HPRT-032 Labels `[later]`
**Shall:** Seized Schematic shall define labels whose text may contain variables resolved at placement.
**Details:**
- Properties: text (plain text, variables, or both, e.g. cable name plus version); width; color.
- Variables: object name (name of the carrier; for ribbon cable the tree-view name); version of the cable; cross-reference, internal, supplier and manufacturer numbers (from the external numbers table, independent of the cable component carrying the label); connector 1/2 (tree names of the from/to connectable objects); pin 1/2 (from/to pin names); parent cable tree name (regardless of component).
- Resolved values are shown in the label properties section of the placed label.
- Optional 2D window for the nailboard with an automatic connection point.
**Acceptance:** Text "Cable $NAME$ $VERSION$" on a cable named W1 version B shows "Cable W1 B".

### HPRT-033 User-defined accessories `[later]`
**Shall:** Seized Schematic shall allow generic items that can be attached as accessories for a complete manufacturing bill of materials.
**Details:**
- Assignable to other parts as accessories in the library or in the workspace; no windows or type-specific properties.
**Acceptance:** Attach one to a connector, check it in the BOM.

### HPRT-034 Wire terminals `[ext]`
**Shall:** Seized Schematic shall define wire terminals with crimp-related data that the auto-place command and checks use.
**Details:**
- Placement in workspace: either without any graphic, or graphically: as free-standing connectable objects, or attached to pins and wire ends.
- Gender (not set/male/female; bound to the gender function definition).
- Wire section: cross-section range the terminal suits (mandatory); "insulation crimp required" checkbox - when on, auto-place and the attached-parts-size task consider both cross-section and outside diameter; when off the outside diameter field is disabled and only cross-section counts; outside diameter range (mandatory); fixed extra length (wire length inserted in the terminal); stripping length.
- Mechanical: base material; coating; pull-off force; with protection (contains protective parts).
- Crimp applicators: list of applicators suitable for crimping; add via navigator, reorder with arrow buttons (order = priority), remove by Del or context menu. In the workspace and workdesk a crimp applicator can be selected for the terminal and shows in wire, cable, special component reports and nailboard wire lists.
- Pin data: global and detail pin settings (cavity plugs, cavity size, terminals, seals; per-pin items as HPRT-013).
- Optional 3D window with a pin makes the terminal insertable graphically; 2D windows can represent it in nailboard and cable drawing.
**Acceptance:** Turn off insulation crimp required and verify the outside diameter input is disabled.

### HPRT-035 Tools and crimp applicators `[later]`
**Shall:** Seized Schematic shall store tools and crimp applicators.
**Details:**
- Tool: miscellaneous installation/maintenance tool with no type-specific properties and no windows.
- Crimp applicator: tool for attaching terminals to wires; properties: applicator ID, tool options (text on how to use), crimp force. Attached to wire terminals (HPRT-034) and placed with them.
**Acceptance:** Link an applicator to a terminal and see it in a report.

### HPRT-036 Braided sleeves `[later]`
**Shall:** Seized Schematic shall define braided sleeves with fill-dependent length correction.
**Details:**
- Properties: diameter range; knitted density (percent); braid crossings per inch; length correction; material (choose, create, edit, remove; used in 3D); hatch (choose, create, edit, remove; used in 2D).
- Length correction rule: the correction is 0 while the sleeve is at or below its minimum diameter (5 mm) and rises progressively to the full percentage as the sleeve fills to its maximum diameter. Final length (= order quantity in reports) = length x (1 + fill ratio x correction).
- Example: range 5-25 mm, correction 10 percent, length 200 mm, 40 percent filled gives 208 mm.
**Acceptance:** Reproduce the 208 mm example.

### HPRT-037 Other surface protections `[later]`
**Shall:** Seized Schematic shall define looms, flexible tubing, shrink tubing, wrap tapes and generic surface protection.
**Details:**
- All have material (3D) and hatch (2D) selectors with create/edit/remove.
- Loom (any covering over a bundle): wall thickness, max. diameter (stretch limit).
- Flexible tubing (corrugated plastic): inside diameter, outside diameter, min. bending radius (multiples of outside diameter), fill ratio (percent of inner space usage).
- Shrink tubing: diameter (before shrinking), shrink diameter (smallest inner diameter after shrinking), length correction (percent shortening or extension depending on material).
- Wrap tape: thickness, width, overlap as ratio or length (the two are interlinked).
- Surface protection (generic): material and hatch only.
**Acceptance:** Edit overlap length and see ratio update.

### HPRT-038 2D drawing elements `[later]`
**Shall:** Seized Schematic shall support library items that consist only of a 2D drawing: drawing border, drawing header, nail, 2D symbol.
**Details:**
- No special properties; one 2D window by default (more can be added); manufacturing section is not offered.
- Drawing border: frame around a drawing. Nail: user-defined nail symbol placeable in the nailboard. 2D symbol: free drawing for detailing nailboards.
- Drawing header (title block): create layout with rectangle and line tools, insert text elements into the grid, then assign external values to text fields via the formula editor. In the workspace nailboard/cable drawing the texts can be replaced manually or by a property value, so distinguish fixed titles from replaceable values.
**Acceptance:** Create a header with a text bound to a document property and see it filled when placed.

### HPRT-039 Wire symbols `[later]`
**Shall:** Seized Schematic shall let a user design wire symbols whose appearance is driven by the connected wire.
**Details:**
- Assigned to a nailboard display configuration; shown inside the 2D pin a wire connects to.
- Closed-loop objects (ellipse, circle, rectangle) expose editable formula-driven properties: visible (condition), color (line/border), line thickness, fill color, fill background color (when a hatch is on). Open objects like lines have fewer. Texts: text (static or property), visible, color. In the properties panel unassigned properties sit in a grey box, assigned in blue.
- Edit via double-click or context menu Edit (opens the formula editor); Clear removes the formula.
- Example 1: two concentric circles; big circle fill = wire library color, small = wire library stripe color, enable fill on both; small circle visible = wire multi-color; text = wire name.
- Example 2: text color via conditional formula on library color: if color is black or green then white else black (boolean list with two rows, result mapped to white/black).
**Acceptance:** Reproduce example 1 and verify stripe circle hidden for a plain wire.

### HPRT-040 Adding 2D windows `[ext]`
**Shall:** Seized Schematic shall let users derive a 2D window from the 3D window of most parts.
**Details:**
- Command Part > Windows > Add; multiple 2D windows allowed when the type supports 2D.
- Pins placed in 3D appear in the new 2D window at its lower-left, projected along Z onto XY; pins at different heights may overlap. Remedy: switch to Top view, rotate model until pins separate, then add a new window.
**Acceptance:** Overlapping pins become separated after rotating and regenerating.

### HPRT-041 2D pins `[later]`
**Shall:** Seized Schematic shall create 2D pins automatically in the 2D window.
**Details:**
- Represent 3D pins; available for connectors, connectable objects, terminals and special components. Shown in the nailboard when they are visible in the 2D window and the nailboard display configuration set shows them inside the connectable object symbol; wire symbols appear in them when assigned.
- Projection from the XY plane of the 3D window; shape (round/square) per settings in 2D environment settings. Properties and shape editable in the properties panel; position via Move.
- From single pins: same color and size for all, shape from settings, initial coordinates equal to 3D pins; moving a pin in 3D does not move the 2D pin (to avoid disturbing arranged symbols).
- From grouped/ribbon grouped pins and special components: color from the grouped-pin color setting, size from the pin size setting; a group becomes a square.
**Acceptance:** Move a pin in 3D and verify the 2D pin stays.

### HPRT-042 Connecting points `[ext]`
**Shall:** Seized Schematic shall give every connectable object and special component exactly one connecting point in its 2D window.
**Details:**
- A vector (origin + arrowhead) that fixes symbol position and rotation relative to wire ends: the end of the longest connected wire meets the arrow origin and the arrow direction orients the symbol; sets the symbol's distance from that wire end. Not shown in the nailboard.
- Symbol-to-point relative placement in the library equals that in the document. With the symbol at [0,0] the point's coordinates can be entered in the properties panel; a rotation property sets symbol rotation in the nailboard.
- For connectable objects the point is imagined at the tip where fanned-in wires end (this also holds for fanned-out or stand-alone wires). For special components it sits at the centre pointing right along the horizontal axis.
- Cannot be created, removed or renamed in the 2D window.
**Acceptance:** Rotate the point 90 degrees and see the symbol rotated in a nailboard.

### HPRT-043 Dimension points `[later]`
**Shall:** Seized Schematic shall support dimension points in 2D windows to drive dimensioning.
**Details:**
- Used e.g. for total length between connectable objects at both cable ends; used by the total length entry of auto dimensions when the "with connectable object" option is chosen.
- Properties of a selected point: length (direct distance to the connecting point) and customized length (any value, independent of real distance; added to the placed dimension).
- Custom dimension points can be added to assembly, device, connectable object and leading part symbols via Shapes > Auxiliary > Dimension point; editable, renamable, removable. Points for pin-bearing items are available only in cable drawing documents; for leading parts only in nailboard documents. No dimensions are generated automatically for custom points.
**Acceptance:** Add a custom point and verify no dimension is auto-created.

### HPRT-044 Default 2D windows for nailboard and cable drawing `[later]`
**Shall:** Seized Schematic shall let users designate which 2D window represents a part in the nailboard and in the left/right sides of the cable drawing.
**Details:**
- Relevant to parts allowing several 2D windows (connectors, terminals, cable ties, labels ...). The first created window is default for both nailboard and cable drawing. Best practice: top view for the nailboard, side view for cable drawing left, mirrored side view for cable drawing right.
- Commands in a 2D window: Part > Defaults > Nailboard; Part > Defaults > Cable drawing left/right (repeat for the other side to give both sides the same symbol).
- If only one cable-drawing side is defined, the other side uses that symbol rotated 180 degrees. A window not marked as default for either use has a distinguishing icon state.
- The cable drawing default window is applied only if enabled in the cable drawing display configuration set editor, where visibility of 2D pins for connectable object and splice symbols is also set.
**Acceptance:** Set windows 2 and 3 as left and right, switch to only left, verify 180-degree rotated right.

### HPRT-045 Creating a 2D symbol from a 3D object `[later]`
**Shall:** Seized Schematic shall derive a 2D symbol from the 3D window of parts, connector housings, backshells, leading parts, clips and grommets.
**Details:**
- Command Edit > Tools > Symbol derivation in the 2D window opens a dialog with a 3D preview (choose view by mouse wheel zoom/rotate and a fit command) and a 2D preview refreshed with an update button (must be updated after every change; fit available; the symbol can be created without previewing).
- Options: include visible and/or hidden lines; color, pattern and width of visible and hidden lines; respect visibility (keep 3D visibility vs show all); show pins; show control points; show end points; show clip points; show leading paths.
- The result is merged automatically (HPRT-047).
**Acceptance:** Derive with hidden lines on and off and compare.

### HPRT-046 Exploding imported symbols `[later]`
**Shall:** Seized Schematic shall convert an imported DXF/DWG symbol in a 2D window into editable elements.
**Details:**
- Select the imported symbol, run Edit > Tools > Explode symbol. A group named after the file appears, containing individual elements (lines, circles, polylines, texts, arcs ...) and subgroups. Objects can be modified, deleted, regrouped, ungrouped.
**Acceptance:** Explode and edit a single line.

### HPRT-047 Merge group `[later]`
**Shall:** Seized Schematic shall merge groups of 2D objects into one aggregate object to improve performance.
**Details:**
- Edit > Tools > Merge group on selected groups/elements creates "Merged group: [index]". The merged group cannot be expanded or edited; use explode to regain editing. Not all element types are supported. Runs automatically after symbol derivation.
**Acceptance:** Merge, verify it is not editable, explode it back.
