# Additions and Refinements

## Overview
This area collects small, self-contained additions and refinements that no other area states: each names the existing area it extends.

## Concepts and data model
- **Release compatibility rule:** persistent stores (project databases, parts databases) carry a format version. A store written by a newer format cannot be edited by older program versions; older stores must be upgraded before they can be edited, and the upgrade is offered, never silent.
- **Display-only property:** a part or object property that is computed from other data or from user-specific/company-specific stores; it can be shown, filtered and reported on but not edited, and is not written to exchange files.
- **Selection-list property default:** a property whose value comes from a fixed list has a default entry (for example "undefined" or "as in project"). Having only the default selected is equivalent to "not filled".
- **Value with unit:** a property field type holding a number and a unit of a named unit group (length, pressure, inductance, ...). Rules are in NEWS-023.
- **Exchange enumerations:** the parts exchange format uses several fixed or extendable selection lists; their members are listed in NEWS-025.

## Requirements

### NEWS-001 Parts database version compatibility and legacy databases `[core]`
**Shall:** Seized Schematic shall detect a parts database written in an older format when the parts editor is opened, offer to upgrade it, and otherwise open it read-only.
**Details:**
- Prompt on opening the parts editor: "Yes" upgrades the database; "No" opens it for viewing only, with every editing command disabled, while part and device selection from it still work.
- A newer or freshly upgraded parts database must remain openable (for selection only, not editing) by the immediately preceding program versions that support the same storage technology; the program documentation states which versions. Editing and management of a shared database shall always be done with the newest program version in use.
- Databases from the storage technology that preceded the current one cannot be upgraded in place. The legacy "migrate old parts database" function and the corresponding legacy database file type in the database-source chooser are not provided. Legacy data are brought in by exporting from the old program and importing the export file (parts exchange format), or by migrating with an intermediate version that still supports it.
**UI:** upgrade prompt (Yes/No); read-only indication in the parts editor title.
**Acceptance:** Open an older parts database, answer No: parts can be selected for a device but the Properties tab is not editable; answer Yes on reopening: it is editable and a back-up copy of the old file exists.

### NEWS-002 Parts database integrity check after abnormal termination `[core]`
**Shall:** Seized Schematic shall detect a native parts database that was not closed properly and offer a check-and-repair dialog the next time the parts editor opens.
**Details:**
- Typical damage: empty entries and duplicate entries (part numbers, part variants and similar identifying records).
- On the next opening a prompt asks whether to check; "Yes" opens a Check parts database dialog that reports found problems and lets the user correct them; "No" continues without repair.
- The check is analogous to the repair offered for projects after a crash.
**UI:** prompt; dialog listing findings with a repair action.
**Acceptance:** Kill the process while the parts editor is open, restart and open the editor: the prompt appears; confirming lists any duplicate part-number records and removes them on repair.

### NEWS-003 Check runs for discontinued parts, replacement parts and bill-of-materials flagging `[core]`
**Shall:** Seized Schematic shall provide part-master-data checks for discontinued/replacement-part consistency and shall mark affected devices in the bill-of-materials navigator.
**Details:**
- Four checks in the part master data message class: (a) parts that are both discontinued and replacement parts forming a cycle of replacements; (b) discontinued parts without a replacement part; (c) parts that name a replacement part but are not flagged discontinued; (d) discontinued parts whose named replacement part does not exist in the parts database.
- The device check that finds use of discontinued parts which must no longer be used is extended so the offending devices appear as faulty in the bill-of-materials navigator tree. The navigator can then be filtered with the criterion "check run messages available" to find them quickly.
- When a discontinued part has a replacement part number stored, the exchange-part action in the bill-of-materials navigator presets that replacement (existing behavior of the exchange action is retained).
- Results appear in the Messages tab of the parts editor; the existing "Go to" action jumps to the part.
**Acceptance:** Part A names B as replacement and B names A: check (a) reports both; set B non-discontinued without cycle and A discontinued: no finding.

### NEWS-004 Global asset ID property `[core]`
**Shall:** Seized Schematic shall provide a "Global asset ID" part property that links a part uniquely to external systems, with uniqueness checks.
**Details:**
- Free text, normally a URL (for example to an asset-administration endpoint from which standard-classification data are fetched). Located in the General group of the Properties tab; usable in tree/list configuration, filters, property arrangements and forms; included in manufacturing export/import and part synchronization exchange.
- Copying a part does not copy the value (same rule as ERP/PDM numbers), so each copy receives its own ID. If the value is a hyperlink, Ctrl+click opens it.
- Three checks in the part master data message class: (a) the same value used by more than one part in the database; (b) the same value in different variants of one part; (c) different values in the variants of one part. Check (c) is meant for parts that have several variants only for technical reasons (for example different function templates): all such variants should carry the same ID so one data sheet is reachable.
- Consistency and uniqueness across manufacturers and systems remain the users' responsibility.
**Acceptance:** Copy a part that has an ID: the copy's ID is empty. Give two parts the same ID and run checks: check (a) lists both.

### NEWS-005 Display-only and provenance part properties `[core]`
**Shall:** Seized Schematic shall provide computed/provenance part properties and remove the identifying-length limit of ERP/PDM numbers.
**Details:**
- **Replaced parts:** read-only list (comma separated) of all part numbers that name this part as their replacement part.
- **Tags and Favorite:** read-only part properties showing the insert-center tags (company-specific) and favorite flag (user-specific, shown as check box) of the part; usable in parts-editor filters and displayable on the device in the graphical editor; because they are not part data, they are not written by parts export (exchange package, XML, external editing).
- **Origin database:** property naming the parts database (directory and name) in which the part was originally created, so other users can see the origin once the part is stored in a project. A user setting "set origin database" fills it automatically for newly created parts; the value may be edited, deleted or changed through external editing.
- **ERP/PDM numbers:** the whole entered text is significant for identification (no truncation at 64 characters).
- **Technical-data additions:** the part catalogue carries more than seventy additional technical properties for industrial, power, building-automation and process engineering, grouped as extra electrical/functional data (including inductance and capacitance limits), cyber-resilience compliance data, and explosion-protection (gas/dust approval) data. Two new unit groups, inductance (H, mH, µH, nH) and inductance per length (H/m), are selectable for user-defined value-with-unit properties and as display units in property dialogs.
**Acceptance:** Part B names part A as replacement: A's replaced-parts property shows B's number; export A to the exchange package: tags and favorite are absent.

### NEWS-006 Parts management refinements `[core]`
**Shall:** Seized Schematic shall implement the following parts-management behaviors.
**Details:**
- **Maximize/restore:** the parts editor title bar has maximize and restore buttons.
- **Search in all languages:** for a native-file parts database the search considers all languages by default (as server databases already do), so translated texts that are not in the current interface language match. A user setting "include all languages in search" can be switched off to limit the search to the current interface language.
- **Filled-property view:** a selection-list property with only its default entry selected (even if chosen explicitly) is not "filled" and is hidden when the filled-properties view is active.
- **Individual-file export naming:** when exporting individual files (exchange package or XML), files of record types other than parts receive a record-type suffix in the name (for example connection point patterns, drilling patterns) so a part and a pattern with the same name do not overwrite each other.
- **Settings export/import:** the user-specific settings export and import dialogs contain a "parts management: schemes for user-defined properties" entry that exports/imports all those schemes in one step.
- **Catalog portal with pre-filtering:** the parts catalog portal search remains available in the parts editor when parts pre-filtering is active, provided the user is signed in to the cloud and the display-portal-node option is on (and, for part selection dialogs, modification during selection is allowed).
- **Pre-filtering opt-out:** see the existing parts pre-filtering requirement; the "also apply in parts management" option is part of it.
**Acceptance:** Export a part named "X" and a connection point pattern named "X" as individual files into one directory: both files exist.

### NEWS-007 Insert center recent tiles and device preview `[core]`
**Shall:** Seized Schematic shall allow favorites and tags to be set directly on tiles of the Recent folder and shall improve the device preview.
**Details:**
- Tiles in Recent offer a favorite icon and a tag icon; with a tile selected, the key F toggles favorite and T opens tag assignment (same as in other folders).
- Device preview for schematic insertion: for a device that has only function templates, the preview shows property values (displayed DT, connection point designations and so on) in addition to the symbol graphic; for a device with a macro, the preview shows the schematic section that will actually hang on the cursor when inserting, not the generic catalogue image.
**Acceptance:** In Recent, select a tile and press T: the assign-tags dialog opens for that object; a device with a macro previews the same section that attaches to the cursor.

### NEWS-008 Layer property position and text display properties `[core]`
**Shall:** Seized Schematic shall list the layer display property first within the Format group of property dialogs.
**Details:**
- Reason: choosing another layer often changes other display properties (line thickness, color), so layer must be set first.
- Several text display properties of the Format groups (angle, row spacing and similar) are additionally available in the property overview and in the dialogs of placeholder objects.
**Acceptance:** Open the property dialog of a text: the first entry under Format is Layer.

### NEWS-009 Property arrangement values and scheme import overwrite prompt `[core]`
**Shall:** Seized Schematic shall show the current values of arranged properties in the Display tab and shall ask before overwriting schemes on import.
**Details:**
- In the Display tab of property dialogs, for property arrangements the value of each contained property is displayed (component, 3D function and connection point tabs). Shown values can differ from the graphical editor because abbreviations and formatting apply there.
- Importing schemes through a scheme toolbar into a store that already holds same-named schemes prompts whether to overwrite; the user decides.
**Acceptance:** Import a filter scheme with an existing name: an overwrite prompt appears; declining keeps the old scheme.

### NEWS-010 Table editing with up to 200 supplementary fields `[core]`
**Shall:** Seized Schematic shall let table editing configure, show and edit up to 200 indexed supplementary fields per function.
**Details:**
- A function can have up to 1000 supplementary fields; the table-edit column configuration can now select up to 200 of them via the index (previously 100).
**Acceptance:** In the table-edit settings, choose supplementary field 150 as a column: it displays and is editable.

### NEWS-011 Additional report and navigator data `[core]`
**Shall:** Seized Schematic shall offer the following report and navigator data.
**Details:**
- Connection-type reports (for example terminal connection diagrams): the placeholder elements for externally connected and internally connected target functions (levels 1 to 3) in the part category provide the part image (indexed, up to 50), so images of the assigned part of the target can be printed.
- The terminal device position property is usable as placeholder text in terminal report forms and as filter and sort criterion in terminal reports.
- The interruption point navigator filter offers the criteria "check run messages available" and "message text", so faulty interruption points can be isolated.
- Exports to the wire-harness design tool carry the cable properties source, target, source/target with plug designation and the exchange-source-and-target flag; on re-import these are not written back because they are computed (write-protected).
**Acceptance:** Filter the interruption point navigator by check messages: only faulty points remain.

### NEWS-012 British English language code `[core]`
**Shall:** Seized Schematic shall support the standards-conformant language entry for British English as dictionary language and translation language.
**Details:**
- The code is "en_GB" (English, Great Britain); available in the dictionary management language list, the user-specific translation settings and the project translation settings.
- The earlier non-conformant entry keeps its code but its display name changes to "English (England)".
**Acceptance:** Add en_GB as dictionary language; it can be chosen as target language in project translation settings.

### NEWS-013 Additional check runs for fluid-character sensors and piping direction `[ext]`
**Shall:** Seized Schematic shall extend or add the following check runs.
**Details:**
- The check that reports electrical functions with fluid-power character lacking the pair cross-reference representation type also covers functions of category digital sensor (previously only valves and analog sensors).
- A connections-class check reports contradictory direction definitions on a piping even when piping-oriented connection logic is on: direction-defining functions (pumps) pointing against each other, or a manual source/target exchange at a piping definition point that conflicts.
**Acceptance:** Two pumps pointing at each other on one piping: the check reports the piping.

### NEWS-014 Cable numbering includes devices of prefabricated cables `[core]`
**Shall:** Seized Schematic shall number cables by renumbering all devices that share the device tag, including nested devices such as the plugs of a prefabricated cable.
**Details:**
- Previously only the cable's own device tag was renumbered. Now every device with the same device tag follows, matching device numbering, so connected plugs keep their relationship to the cable.
**Acceptance:** Renumber a prefabricated cable W5 to W6: its plugs that carry tag W5 change to W6.

### NEWS-015 Bus ports as a separate object type `[core]`
**Shall:** Seized Schematic shall manage bus ports and normal PLC connection points as separate object types in property editing.
**Details:**
- The bus port properties are on one Bus port tab (see the existing bus port requirement); the former separate bus data tab does not exist.
- Changing the function category of a normal PLC connection point (for example input to output) offers only function definitions suitable for normal PLC connection points, not network/bus cable points.
- If a selection (graphical editor or PLC navigator) contains both kinds, an object-selection dialog first asks which kind to edit, then the matching property dialog opens.
**Acceptance:** Select one PLC input and one bus port and open properties: the object-selection dialog appears.

### NEWS-016 PLC engineering-tool exchange versions and other bus system name `[ext]`
**Shall:** Seized Schematic shall support AutomationML-based exchange with recent versions of a major PLC engineering tool and a free name for unlisted bus systems.
**Details:**
- The PLC data export/import tool list is extended by the engineering tool's versions 20 and 21 (AutomationML application-recommendation format, version 1.4.0); the entries for versions 15, 15.1, 16, 17 and 18 are no longer offered.
- A bus port whose bus system is "other bus systems" has an "Other bus system: Name" property. Export writes it to the AutomationML file; import fills it when the imported bus system is unknown.
**Acceptance:** Export a bus port with "other bus system" named "XYZ-Net": the file contains that name; re-import into a clean project restores it.

### NEWS-017 Layout space views and handle logic `[ext]`
**Shall:** Seized Schematic shall provide convenience features for 3D layout space views and handles.
**Details:**
- A layout space view is saved in the views dialog also by double-clicking an empty tile.
- Project compression has an option under the 3D data branch, "remove invalid items and connections from layout space views", removing entries that no longer exist in the layout space.
- In the handle properties dialog the Logic tab shows the descriptions of mounting points as columns, helping to assign mounting points when defining default placement.
**Acceptance:** Delete an item referenced by a saved view, compress with the option: the view no longer references it.

### NEWS-018 Subordinate 3D part placement block format element `[ext]`
**Shall:** Seized Schematic shall provide a block-property format element that reads properties of a subordinate 3D part placement.
**Details:**
- Reached via a "next level" step in the format dialog of block properties; it lets, for example, a mounting rail show the part number of the device or terminal placed on it.
**Acceptance:** A rail block property using the element displays the part number of the terminal on it.

### NEWS-019 Production-planning export of selected layout spaces `[later]`
**Shall:** Seized Schematic shall export manufacturing data to the production-planning interface for selected layout spaces only.
**Details:**
- Select layout spaces in the layout space navigator before export; the export dialog has "apply to entire project" to override the selection and export everything.
**Acceptance:** With two layout spaces selected and the box off, only those two appear in the output.

### NEWS-020 Numbering of PCT loop functions and insertion below planning objects `[ext]`
**Shall:** Seized Schematic shall number PCT loop functions independently of the superior loop and allow them below planning objects.
**Details:**
- Numbering settings for PCT loops contain a group "identifying properties of PCT loop functions in addition to the number". It is only enabled when the option "always transfer the loop number to subordinate PCT loop functions" is off. The number component always identifies; additionally the technical facility, measurand or processing function can be switched on as identifying. Functions are then numbered in groups per identifying value (for example if only measurand is added, all functions with the same measurand form one counter). With no extra identifying property, all functions are incremented with the configured increment.
- Start value, increment and similar come from the numbering settings of the respective segment definition.
- Segment definitions of PCT loop functions can be configured to be insertable below planning objects ("can be inserted in" selection includes planning-object definitions); separate numbering settings exist for these PCT loop functions. This relaxes the earlier restriction that functions sit only below loops.
**Acceptance:** Identifying = number + measurand: functions with measurand "T" are numbered 1, 2, 3 independently of those with "P".

### NEWS-021 Rights management changes `[core]`
**Shall:** Seized Schematic shall add the new rights and handle legacy rights databases and local users as specified.
**Details:**
- New rights under the parts management topic: "configure property write protection" (guards the write-protection dialog); the former "configure properties" right is renamed "configure user-defined properties". Under master data: "generate preview images".
- Users are only added by import from the cloud account directory or the operating system; creating local users with local passwords is not supported, nor are predefined administrator/guest user accounts.
- Importing a rights database from an older version maps the removed local-sign-in operating mode to "without rights management"; the administrator must then reconfigure users.
- The user list shows a team column for cloud-imported users; the "Groups" folder is called "Permission groups" everywhere.
**Acceptance:** Import a legacy rights database with local sign-in: operating mode shows "without rights management".

### NEWS-022 Project database upgrade on first open `[core]`
**Shall:** Seized Schematic shall upgrade project databases of older versions on first open, with back-up and batch upgrade.
**Details:**
- Opening an older project asks whether to import it. "Yes" first writes a back-up archive of the not-upgraded databases into the project directory (restorable by opening it like any back-up), then upgrades and opens. Declining means the project cannot be opened at all.
- After upgrade, the project can no longer be opened by older versions; new projects and projects upgraded by older versions cannot be opened either in the reverse direction.
- Many projects can be upgraded at once from project management through automated processing with a "project import" scheme.
**Acceptance:** Open an old project, confirm: a back-up archive appears; reopening in the old version fails.

### NEWS-023 Value-with-unit and indexed property conventions `[core]`
**Shall:** Seized Schematic shall apply common rules for value-with-unit and indexed properties across dialogs, filters and reports.
**Details:**
- Property catalogue columns: designation, object classes, description, category, field type, unit group (for value-with-unit), maximum index, read-only flag, name used by the API. Optionally the UI displays internal numbers (user setting).
- A value-with-unit property with a unit group: a number typed without unit is interpreted in the base SI unit of the group (also in conversions). Display uses the operating-system decimal separator regardless of which separator was typed. Filtering by a quantity matches equal quantities written in other units (a filter for 1 kV also finds 1000 V) when a native parts database is used. Otherwise it behaves like monolingual text.
- Indexed property: a selection tree shows the indexed parent and the individual items; index 0 (the parent) means all values (for example all part numbers), index n a specific one.
- Placeholder elements follow the same index rule: an indexed element (for example parts data) with index selects one target, without index outputs all targets. Elements flagged "header data" can be used in the header of a form.
**Acceptance:** Filter parts by 1 kV: a part stored as 1000 V is listed.

### NEWS-024 Parts exchange format structure rules `[core]`
**Shall:** Seized Schematic shall obey cardinality and variant-inheritance rules in the parts exchange format.
**Details:**
- The root element appears once; other elements may repeat and be omitted (a variant without function templates, a pattern without items). Exception: every part has at least one variant element.
- From the second variant on, the variant-difference element carries only properties that differ from the first variant; properties formerly stored only on the part are variant-dependent. The part number is stored only on the part.
- Element kinds in the format: root, part, variant, variant difference, function template, free property, keep-out (blocking) area, door, mounting panel, support rail, assembly item, module item, attribute item, accessory item, accessory list and list item, construction (drilling pattern) and its items, connection point pattern and items, terminal and terminal items, safety-related value, address.
**Acceptance:** Import a part with two variants where the second omits manufacturer: it inherits the first.

### NEWS-025 Parts exchange selection lists `[core]`
**Shall:** Seized Schematic shall use the following selection lists for exchange attributes, storing internal codes and showing the names below.
**Details:**
- **Potential characteristic (cables, connections):** undefined, L, N, PE, plus, M, minus, SH (shield), PEN.
- **Terminal category:** feed-through, isolating, switching, diode, fused, resistance, thermocouple terminal.
- **Bus system:** other; CANbus, DeviceNet, EtherCAT (also P and G), Ethernet, FOUNDATION Fieldbus, Interbus, Lightbus, local bus (rack/PLC card and extension), Modbus, Modbus TCP, MPI, PROFIBUS, PROFINET, ASI, X2X, Powerlink, CC-Link (also IE, IE Control, IE Field, IE Field Basic), ControlNet, DALI, EIB, KNX, EtherNet/IP, FIPIO, LON, RS232/RS485, SERCOS interface and III, USB, IPLink, Axioline, DIOBus, RIOBus, ERIOBus, RIO/DIO bus, MDI I/O bus, VARAN, DRIVE-CLiQ, SSCNET III, IO-Link, SSI, ET connection, PortToPort, MELSECNET/H, BACnet.
- **Mounting site (part):** not defined, mounting panel, pivoting frame, door, side section, top cover. **Door hinge:** left, right. **Mounting panel location:** back, left, right.
- **Conductor cross-section/diameter unit:** as in project, mm², sqmm, AWG, mm, kcmil/MCM/KCM, inch, µm, µm².
- **Connection point direction:** automatic, up, down, left, right.
- **Connection category:** undefined; modern list: screw, spring cage, push-in, insulation-displacement (penetration), plug-in, push-wire, bolt, flat plug-in, crimp, band, rail, soldering lug, wrap post; legacy entries (single/double screw clamp, cage clamp, ring/U lug, ferrule, plug, circuit board, fluid plug-in, nipple, internal/external thread, compression nut/fitting) are accepted on import but flagged "do not use any more".
- **Part type:** component, assembly, module, supplemental part.
- **Terminal (pin) processing type:** undefined, cut, strip, crimp, other; additional entries are definable in a lookup table with key, internal number and a multilingual display text.
- **Blocking area type:** restricted placing area, restricted cut-out area.
- **Drill type:** undefined, drill, thread, rectangular, slotted hole, hexagon, octagon, user-defined outline; **subtype (rectangular):** undefined, square, chamfered, rounded.
- **Address type:** customer, manufacturer/supplier.
- **3D item roles per function definition:** frame profile (vertical left/right front/back, horizontal, cover, floor, generic); panel (side left/right, floor, roof plate, rear panel, generic); door (door, left, right); mounting surfaces and profile levels (mounting panel front/back, door/side/cover/floor/rear/panel inside and outside, profile levels in all directions and vertical variants, NC surface, floor sheet area, flange plate, 19-inch level, copper surface, wiring comb front/rear); rectangle shapes (square, rounded, chamfered).
**Acceptance:** Import a terminal with unknown processing-type code 7 present in the lookup table: it shows the lookup's display text.

### NEWS-026 Symbol library additions `[ext]`
**Shall:** Seized Schematic's supplied symbol libraries shall include the additions and corrections below.
**Details:**
- New symbols in the IEC, GOST and GB multi-line libraries and, with identical graphics, in their single-line counterparts; several symbols share a graphic but differ by trade, function definition, properties and property positions. Corrected descriptions for several of them.
- New symbols in the NFPA multi-line and single-line libraries; character rendering corrected for plus/minus-type characters.
- New process engineering symbols in the P&I library and in its half-size (50 percent) twin library; one symbol with wrong connection point numbering is blocked and replaced.
- The special library gains half-size P&I symbols (PCT loops, PCT loop functions) with a size suffix; their property arrangements use two new dedicated layers. A direction-of-flow symbol without graphic is added.
**Acceptance:** Both full-size and half-size P&I libraries contain the same symbol names.

### NEWS-027 API additions: projects, data and reports `[core]`
**Shall:** The API shall provide the following capabilities.
**Details:**
- Updating only the reports of a whole project (also as a value of the reports action's type parameter).
- Exporting parts to the exchange package with referenced data complete (same as the dialog option).
- Setting whether a report block updates with a specific form.
- Removing property-comparison revision data.
- Generating several unplaced functions for a new or existing device tag by a numbering pattern.
- Creating a project from a basic project with an option to open it in standard (shared) mode rather than exclusive.
- Removing unused user-defined property definitions of a project or of a parts database.
**Acceptance:** Call the report-only update on a project: only report pages change.

### NEWS-028 API additions: placeholders, pre-planning and ribbon `[core]`
**Shall:** The API shall expose placeholder values, pre-planning placeholder sets and richer ribbon controls.
**Details:**
- Current value of a variable of the selected value set of a placeholder object.
- Placeholder value sets of pre-planning segments, PCT loops and PCT loop functions, not only planning objects (the planning object type derives from the segment type; the older planning-object-only accessor is deprecated).
- Subordinate segment templates of a segment template can be set and read.
- Ribbon: large buttons; drop-down buttons, either drop-down-only or split (button action plus list).
- Command identifiers are shown in the Customize tooltips when the "display identifying numbers" user setting is on.
**Acceptance:** Create a split button via the API: the primary click runs its action, the arrow opens the list.

### NEWS-029 API additions: 3D, routing, manufacturing, cross-references `[ext]`
**Shall:** The API shall support the following.
**Details:**
- Mounting grid generation and reading of existing grids.
- Adding a handle to grouped 3D items.
- Routing selected 3D connections either through cable ducts or freely; bundling an explicit set of 3D connections.
- Exporting enclosure machining data for the enclosure processing center as an AutomationML file.
- Placing complex items and assemblies from the mounting layout navigator into a layout space.
- The three additional representation types (multi-line, fluid power, P&I) have document-type values for use in scripts.
**Acceptance:** Call route with "free": no duct is used in the track.

### NEWS-030 Dual API runtimes `[core]`
**Shall:** Seized Schematic shall offer its extension API on a current long-term-support managed runtime in addition to the previous runtime, and run scripts on the current language standard only.
**Details:**
- Both API flavors coexist; the new one allows use from standalone .NET applications. The installer verifies that the required desktop runtime (version 8 or newer) is present and offers to install it; otherwise installation is cancelled.
**Acceptance:** Installer on a machine without the runtime offers installation or cancels.

### NEWS-031 Cloud entry points, AI assistant and portal window `[later]`
**Shall:** Seized Schematic shall show cloud application buttons in the title bar, offer an AI assistant and keep the parts catalog portal window usable at small size.
**Details:**
- Cloud applications (for example the cloud dashboard) appear as buttons at the right of the title bar.
- An AI assistant with an integrated prompt library supports engineering tasks in each module.
- The portal window's minimum size stays small even at high resolution and scaling, so it can sit beside the graphical editor.
**Acceptance:** Resize the portal window to its minimum on a high-DPI screen: it still fits beside the editor.

### NEWS-032 Macro collection directory specifications `[core]`
**Shall:** Seized Schematic shall allow positive directory specifications for the macro collection.
**Details:**
- The macro collection settings have a "specifications" field listing directories to include; they appear as folders in the insert center. Only the default macro directory or directories below it may be specified; exceptions (exclusions) must be below the macro directory too.
- Specifying only the needed directories reduces the number of exceptions and speeds up collection updates.
**Acceptance:** Specify one subdirectory: only its macros appear in the insert center.
