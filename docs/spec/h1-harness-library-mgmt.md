# Harness Design: Component Library Management, Library Views, 2D/3D Library Environments and Library Settings

## Overview
The Seized Schematic harness design module is a separate 3D wire-harness / cable-assembly product that works from a shared component library. This area specifies the stand-alone component library editor of that module: creating, opening, synchronizing, importing, exporting and maintaining part libraries; browsing and searching them; authoring the 3D model and 2D drawing of each part; managing materials and hatches; and the application settings of the editor. Parts defined here (connectors, wires, cables, terminals, protective coverings, leading parts, assemblies, accessories, 2D elements, tools) are consumed by the harness design workspace (3D documents, nailboards, cable drawings, reports), which is specified elsewhere. The editor can link to the Seized Schematic parts management / master data database so that schematic and harness projects share one part dataset.

## Concepts and data model

### Library, connection, category, part
| Entity | Attributes / rules |
|---|---|
| Library | Container of parts. Provider is either a file-system library (stored as files, no extra software, large categories list slowly) or a database library on Microsoft SQL Server (performance independent of size). Optional password (file-system libraries). Either provider may be linked to Seized Schematic master data. Only one library is open in the editor at a time; opening another closes the current one after prompting to save. |
| Connection | A small file describing how to reach a library (provider, location, credentials policy). Stored by default in a per-version connections directory. Created automatically when a library is created or opened locally for the first time. |
| Category | A level in the library hierarchy grouping parts of the same type. Parts of different types can never share a category, but several categories can hold the same part type. Renaming a parent category to the name of an existing sibling merges the two. |
| Part | Unit of library content. Consists of: global properties (identical for all types); additional info (description, designations, tags, user-defined properties, free properties); master-data properties (editable list, only for synchronized libraries); type-specific properties; function definitions (pin function definitions); accessories (parts that could, should or must accompany this part); 3D window (3D model); 2D window (schematic drawing used for 2D output). |
| Revision | Hidden counter on every part, incremented by one each time the part is saved again. |
| Version / variant | Parts support versioning and variants; in a library connected to master data a new minor version cannot be created, but variants synchronize from master data. |

### Part types and groups
Part types are organised in groups; every type has a text-import keyword (see HLIB-014).
- Electrical components: wire, cable, prefabricated cable, ribbon cable; connector, connectable object, terminal; and the device-like types: motor, PLC, valve, heater, brake, coupling, modulator, transformer, rectifier, inductor, semiconductor, logic item, power switchgear, terminator/filter, amplifier/controller, field distribution device, voltage source/generator, converter, transmission path, measuring instrument/test device, protection device, signal device, relay/contactor and sensor/switch/pushbutton.
- Special electrical components: splice, capacitor, resistor, fuse, light.
- Parts / connector components: part, connector housing, backshell, hook-up, lock system.
- Leading parts: leading part, clip, grommet.
- Assemblies and devices: assembly, device.
- Attached parts and accessories: crimp applicator, wire terminal, cavity seal, multiple seal, cavity plug, label, user-defined accessory, cable tie, accessory list.
- Surface protections: loom, wrap tape, flexible tubing, braided sleeve, shrink tubing, generic surface protection.
- 2D elements: drawing border, drawing header, nail, 2D symbol, wire symbol.
- Tools: crimp applicator and tool.
- Unsupported parts: parts arriving from master data whose category the editor does not recognise. They are read-only, may be deleted or recategorised to a supported category, are never exported, and are also omitted from accessory lists and from accessory relations of other items.

### Global properties (all part types)
Part number (mandatory), category (mandatory), family, ERP number, number (external number) with number type (internal / supplier / manufacturer / cross-reference) and company, part status (work in progress, approved, released, under appraisal, active, obsolete, stipulated), creator, last editor, version, use in bill of materials (boolean), cost per item or per unit (item for connectors etc., unit length for wires/cables), weight per item or per unit, lead time, temperature range, variant, product color, quantity per packaging, creation date, modification date (dates use the operating system format). Additional-info properties: description, designation 1 to 3, tags, user-defined properties, free properties.

### Part validity
A part may be saved while invalid only if its issues are warnings (not errors) and the Save-invalid-parts option is on. Invalid parts are shown red in lists, are visible in the library and in the part navigator of the workspace, but cannot be placed in the workspace. Opening an invalid part always puts it in edited state and highlights the offending fields in red.

### Part display colors in lists
Blue: locked by another user. Red: invalid. Gray: not yet synchronized with master data. Orange: created under an unsupported license.

### Placement of geometry (shared by all 3D creation commands)
Every 3D creation command supports a mouse mode, a command-bar mode (typed coordinates confirmed with OK, optionally a distance mode with length value and mouse-defined direction) and combinations of both. After finishing, the command can be repeated with the space bar or by pressing the command button again. Placement can follow one of the design aids (free, key point, surface, plane, axis lock, plane lock) and aids can be combined, e.g. a plane first, then a key point on it (HLIB-043).

### Shared 2D creation behavior
Every 2D creation command works with mouse, command bar (X/Y coordinates confirmed with OK, optionally a distance mode with length and angle) or both, and repeats via space bar or by pressing the command button again. Key points can be snapped to other objects according to the active global grid mode (HLIB-059).

## Requirements

### HLIB-001 Deployment and unattended installation of the harness design module `[later]`
**Shall:** Seized Schematic shall install the harness design module (component library editor and harness design workspace) through an interactive setup and through an unattended command-line setup with equivalent options.
**Details:**
- Interactive setup: administrator rights required on Windows; the user picks "standard" (choose language and products; prerequisites such as license client, C++ runtime and .NET runtime are installed automatically, possibly requiring a restart and a re-launch) or "custom" installation.
- Custom installation selects features (it is possible to install only selected features without the main application, in which case the Next button becomes Install) and these values: GUI language (must be covered by the license, otherwise reinstall may be needed); program directory; default directories for projects, project templates, display configurations, libraries, library connections and HTML export; whether to install the demo project/library; whether to install plugins that transfer wire-harness and cable-unit data to the schematic product; and the master-data synchronizer mode.
- Synchronizer modes: integrated (starts automatically while a synchronizable library is in use and stops otherwise; TCP port and interval configurable); background (user starts/stops it in the controller); service (recommended for servers; asks for the service account credentials); none (installed deactivated, for the case where a server-side service synchronizes or no synchronization is needed). When a service is installed, other synchronizer instances should be installed as background/none and not started. Synchronization works only with Seized Schematic schematic/panel/lifecycle master data of the same major version installed.
- On interrupted setup, the user can export a time-stamped diagnostic log archive.
- Unattended setup options: quiet mode; product selection (harness module, cable module, both; default both); installation directory; log file location and keep-log flag (the log is deleted after success unless kept; it is always kept on failure); settings import files for the library editor and for the workspace; whether to install and auto-register integration plugins (default yes); GUI language by number or name (German, English, French, Italian, Spanish, Russian, Japanese, Korean, Simplified Chinese, Turkish; default English); demo data on/off (default on); synchronizer mode integrated / background / deactivated (service mode cannot be chosen unattended; default integrated); custom user-data directories; a help switch writing usage to the log.
- Imported settings act as new defaults (resetting settings restores the imported values), exclude GUI language (which falls back to English unless given), and are overridden by explicit path options.
- A separate small configuration tool can change language and the project, display-configuration, template, connection, library and HTML-export paths for all users, with optional log path and keep-log flag.
- Updates: via download manager or installer; update options are help, product, quiet, log path, keep-log; installed products older than the package are always updated, and a selected product that is not installed is newly installed at the updated version. Uninstall (unattended) takes a product selector (harness, cable, all), quiet, log path, keep-log; available only from a specific earlier release onward.
- Service packs and updates install over the same major version.
**Acceptance:** Run the unattended installer with quiet mode, French language, background synchronizer and custom directories and verify the resulting configuration and default values for omitted options.

### HLIB-002 Version compatibility and one-way library upgrade `[later]`
**Shall:** Seized Schematic shall protect data when a library or exchange file was produced by a different application version.
**Details:**
- Project data may be incompatible with earlier versions; back up projects and databases before opening in a new version. Exchange files from earlier versions should be re-created.
- Once a library has been upgraded by a newer editor it cannot be opened by older ones: opening such a library in an older editor is refused.
- A library last opened by an older editor prompts the user to upgrade; the upgrade is irreversible and must not be interrupted (interruption can lose data), so a backup is recommended (built-in backup function, file-system backups or database-server backups).
- A library that is more than one format generation old must be upgraded stepwise through an intermediate editor version that can read it, then upgraded again in the target version.
- Database libraries in the legacy format cannot be opened by newer editors; the data must be exported to a library export file in a compatible version and imported into a new library.
**Acceptance:** Open a library flagged as written by a newer version and verify it is refused; open an older one and verify the upgrade prompt and backup recommendation.

### HLIB-003 Module overview and relationship between library editor and workspace `[later]`
**Shall:** Seized Schematic shall provide a component library editor that defines and manages all part types needed for wire-harness design, independent of the harness design workspace.
**Details:**
- Capabilities: define or import all parts (connectors, wires, cables, wire terminals, looms, etc.) including non-graphical properties; part versioning; part status, cost, weight and cross-reference data; import of most objects from external sources such as PDM systems; exchange of objects between libraries; fully user-definable hierarchical category structure; content-based search and filtering.
- Libraries are interchangeable between the harness-design product and the companion cable-assembly product; a library created in one is fully usable and manageable in the other.
- The module works from imported 3D MCAD geometry and from wire lists imported from an electrical CAD system so harness design does not depend on a mechanical prototype (workspace behavior is specified elsewhere).
**Acceptance:** Open a library created by the cable-assembly variant and edit one part.

### HLIB-004 Default keyboard shortcuts of the library editor `[later]`
**Shall:** Seized Schematic shall ship the default key bindings listed below, flag duplicate bindings, and allow all bindings to be changed (HLIB-070).
**Details:**
- Commands without a default binding are reachable through settings only. Duplicate shortcuts are shown in red.
- Global/both windows: copy Ctrl+C, cut Ctrl+X, paste Ctrl+V, delete Delete (2D and 3D windows); select all Ctrl+A; undo Ctrl+Z; redo Ctrl+Y; repeat last action Space (2D and 3D windows); save Ctrl+S; save all Ctrl+Shift+S; new part Ctrl+N; insert new item Insert (tables, lists); add a 2D window to a part Ctrl+F2; remove active 2D window Ctrl+Shift+F2; cancel Esc; reload categories F5 (library view); hide H; hide all but selected Ctrl+H; show S; show all Alt+H; fit all objects 0 (numpad); front view 1 (numpad, 2D and 3D); zoom Z.
- 3D window only: home view numpad dot; save current view as home Ctrl+numpad dot; rear view 3; left view 4; ISO view 5; right view 6; top view 7; bottom view 9; rotate view clockwise 8; counter-clockwise 2 (numpad); lock axis X/Y/Z while placing X, Y, Z; lock XY/XZ/YZ plane while placing Shift+Z, Shift+Y, Shift+X. Z is therefore bound both to zoom and to axis-Z lock (a flagged duplicate).
- 2D and 3D: create group Ctrl+G; delete group Ctrl+Shift+G; move M; rotate R; adjust scale Ctrl+Alt+S.
- 3D only: create control point (in leading part and grommet 3D windows) period key; select free point J; select key point K; select plane P; select surface L (3D window and properties panel).
**UI:** A table of command, point of access, key combination.
**Acceptance:** Press the listed key in the 3D window and verify the matching command runs; duplicate Z entries show red in keyboard settings.

### HLIB-005 Library, connection and category management concepts `[ext]`
**Shall:** Seized Schematic shall model libraries as part containers reachable through connection files and organised into categories, as defined in the data model.
**Details:**
- A library is either a file-system library or a database library; either can be synchronized with master data.
- Connection files are stored in the per-version connections directory (default configurable, HLIB-066) and created automatically on library creation and on first local open.
- Part content areas are listed in the data model (global properties, additional info, master-data properties for synchronized libraries only, type-specific properties, function definitions, accessories, 3D window, 2D window).
- Categories associate parts of the same type; mixed-type categories are prohibited.
**Acceptance:** Create a library, verify a connection file appears in the connections directory and that a category cannot hold two part types.

### HLIB-006 Create a new library `[ext]`
**Shall:** Seized Schematic shall let the user create a new file-system or database library through a wizard.
**Details:**
- Entry: File > New, choose the library provider.
- File-system library: choose the storage folder, enter the library name (shown in the editor title bar and as the active library in the workspace), optionally set a password, then decide whether to link to a master-data link file (adding or removing this link is possible later in current-library settings, HLIB-074).
- Database library: prerequisite is an existing empty database on the server. Fields: authentication details (optionally Windows authentication; "remember password" so the editor does not re-check at each start), server name or address, database name for the new library.
- Server requirements and hints: database roles needed are DDL admin, data reader and data writer; mixed-mode (Windows and SQL) authentication recommended; the user needs rights to create tables and databases; named instances need the full SERVER\INSTANCE name; if only TCP/IP is available a port can be appended after a comma (default 1433); starting the SQL Server Agent can help with connection problems; named pipes require stored OS credentials; ask the administrator whether Windows authentication is applicable.
- All newly created database libraries can be used for master-data synchronization. A platform license may be required (and prompted) while the database is created; parts management may need additional server configuration.
- If the target database was created by the schematic product it lacks harness tables; the creation steps add them using the existing database name, and a backup is strongly recommended if the database already holds data.
**Acceptance:** Create a password-protected file-system library and reopen it with and without the password.

### HLIB-007 Open existing, recent and command-line libraries `[ext]`
**Shall:** Seized Schematic shall open existing libraries from several entry points and enforce single-library operation.
**Details:**
- Only one library is open; opening another closes the current one after offering to save unsaved work.
- File > Open > Connect to library: choose provider, follow the wizard to the library file; password-protected libraries ask for the password, with a "remember password" checkbox. An existing connection file can be added via an Add button that opens the connections folder.
- File > Open > Recent libraries: list of recently opened libraries; popup menu pins an entry; Delete removes the selected entry from the list with no confirmation prompt.
- A library can be opened from the command line by passing the executable the full path of the connection file (quoting recommended).
- Version scenarios: see HLIB-002.
**Acceptance:** Pin a recent library, restart, verify pinned entry persists; delete entry and verify no prompt.

### HLIB-008 Multi-user operation and locking `[ext]`
**Shall:** Seized Schematic shall serialize concurrent access to libraries.
**Details:**
- Non-synchronizable libraries (file system or database): first-come first-served. The first user opens read-write, later users open read-only; when the first user closes the library, the waiting user gains full control.
- Synchronizable libraries allow simultaneous work; each part can be edited by only one person: opening a part locks it for all other users and the lock is released when the part tab is closed.
- Part colors in the list indicate state (data model: blue locked, red invalid, gray awaiting synchronization, orange unsupported license).
**Acceptance:** Open the same part from two sessions on a synchronizable library; second sees it blue and cannot edit.

### HLIB-009 Import library data from a library export file `[ext]`
**Shall:** Seized Schematic shall import previously exported library, category or part data into the open library, resolving conflicts.
**Details:**
- Entry: File > Import > Library > Import library; choose the export file. Whatever was exported (whole library, category, selected parts), the data is imported as parts with their category structure.
- A conflict occurs when the same component exists in both. Resolutions: Overwrite (available only when the library holds exactly one variant of that part), Keep both (retains the old part and adds a new one with a numeric index in brackets; always creates a new part, never a variant), Skip. A checkbox applies the choice to all later conflicts in this import.
- Afterwards an Import result dialog shows messages; the Import result dialog's list of rejected parts offers popup commands to save it to a file or copy it to the clipboard.
- On a synchronized library both harness data and master data are imported at once; if the file lacks the master-data part (e.g. exported from a file-system library) a warning appears in the messages, and the part is created in master data at the next synchronization with only the harness data available.
**Acceptance:** Import a file containing an existing part, pick Keep both, verify the copy carries a bracketed index.

### HLIB-010 Export library data `[ext]`
**Shall:** Seized Schematic shall export a whole library, a category or selected parts to a library export file including 2D and 3D shapes.
**Details:**
- Whole library: File > Export > Library > Export library. Category: context menu Export category in the Categories panel (library view). Parts: context menu Export parts on one or several selected parts in the parts list.
- Choose location and file name; the extension is assigned automatically. The file contains all information, including 2D and 3D shapes, as saved at export time; use it for backup or data exchange.
- On a library connected to master data, harness and master data are exported together and imported together into another master-data database.
- Unsupported parts are never exported (data model).
**Acceptance:** Export a category, import into an empty library and compare part counts.

### HLIB-011 Compress / repair library `[ext]`
**Shall:** Seized Schematic shall provide a Compress / repair command that shrinks library files and fixes some inconsistencies.
**Details:**
- Prerequisite: library open; all open library items saved and closed first.
- Entry: File > Info > Compress / repair; it runs automatically without further input.
**Acceptance:** Delete many parts, run the command, and verify the file shrinks.

### HLIB-012 Library statistics `[ext]`
**Shall:** Seized Schematic shall display statistics of the open library.
**Details:**
- File > Info > Statistics shows total parts per category and general information such as database version, provider type and (for file-system libraries linked to master data) the master-data file name row, which appears only when linked.
- The table refreshes whenever the tab opens and counts only saved changes.
**Acceptance:** Add an unsaved part and verify it is not counted.

### HLIB-013 External data import wizard (text/CSV) `[ext]`
**Shall:** Seized Schematic shall import library parts from text or CSV files via a multi-step wizard.
**Details:**
- Entry: File > Import > Library > Import external data. Source formats: plain text and CSV, UTF-8 encoded for special characters. Files created by hand or exported from electrical CAD systems.
- File structure: a [head] section naming the component type keyword; a [columns] section mapping a display name (optionally with a unit written between slashes, e.g. "Cavity size /mm/") to a property keyword, one property per line; a [data] section with one row per part and one column per declared property. With a header file, the data file may contain only [data]; different data files can then share one header per component type.
- Header files hold [head] and [columns], can be saved from the "define properties" step; template files hold the separator choice and the existing-part handling and are saved in the last step (separate file kind).
- Wizard steps: (1) pick the data file, optional header file, optional template file; (2) choose the type (defaults to the head section) and edit the property table with Add, Edit, Mandatory (adds all mandatory properties) and Delete, plus a "save header file" link; (3) choose a predefined separator or "other" with custom character, a character that marks ignored rows, and column and row ranges to use; (4) a preview parts table and the existing-parts policy: Overwrite existing, Do not change, or Delete existing (no import: existing parts are deleted and nothing is imported); a "save settings" link stores the template.
- A row whose first cell starts with the ignore character is skipped (the example marks the header-like first data row with a hash).
- Demo import samples and the list of supported units ship in the demo folder.
- Example: importing cavity plugs with part number, category, number, company, cavity size in millimetres, variant.
**UI:** Wizard dialog with file pickers, type drop-down, property table, separator group, ignore-rows field, columns/rows fields, existing-parts drop-down, preview table.
**Acceptance:** Import a CSV with a header file and ignore-prefix row and verify parts are created with units applied.

### HLIB-014 Import component type keywords `[ext]`
**Shall:** Seized Schematic shall recognise one case-insensitive keyword per part type in the import head section, plus legacy aliases.
**Details:**
- Current keywords by group: Electrical: Connector, ConnectableObject, Terminal, SensorSwitchPushbutton, RelayContactor, SignalDevice, ProtectionDevice, Converter, TransmissionPath, MeasuringInstrumentTestDevice, LogicItem, Transformer, Rectifier, AmplifierController, Brake, Coupling, Modulator, FieldDistributionDevice, Heater, PowerSwitchgear, TerminatorFilter, Valve, VoltageSourceAndGenerator, PLC, Motor, Inductor, Semiconductor, Wire, Cable, PrefabricatedCable, FlatCable (ribbon cable). Special: Splice, Capacitor, Resistor, Fuse, Light. Parts: Part, Housing, Backshell, HookUp, LockSystem. Leading: LeadingPart, Clip, Grommet. Assemblies: Assembly, Device. Attached: CavitySeal, MultiplePinSeal, CavityPlug, Label, CustomAccessory, Tie, WireTerminal, Applicator (crimp applicator), AccessoryList, Tool. Surface protection: Loom, WrapTape, FlexTube, BraidedSleeve, ShrinkTube, SurfaceProtection. 2D elements: Border, DrawingHeader, Nail, Symbol2D, WireSymbol.
- Legacy upper-case keywords remain accepted for backward compatibility (for example FLAT_CABLE, CONNECTABLEOBJECT, HEATING for heaters, HOOKUP, LOCKSYSTEMS, GROMMET_LD, CAVITY_SEAL, MULTIPLEPIN_SEAL, CAVITY_PLUG, CUSTOMACCESSORY, WRAP_TAPE, FLEXTUBING, BRAIDED_SLEEVE, SHRINK_TUBING, SURFACEPROTECTION, BORDER, DRAWING_HEADER, SYMBOL_2D, APPLICATOR, LEADING_PART); most other legacy aliases are simply the type name in capitals without separators.
- Types missing from the legacy list (for example accessory lists) are importable only through the current keywords.
**Acceptance:** Import the same file once with a current and once with a legacy keyword and get identical parts.

### HLIB-015 Import: global properties and additional info keywords `[ext]`
**Shall:** Seized Schematic shall map import columns to the global and additional-info properties of any part.
**Details:**
- Global keywords: part number (mandatory), category (mandatory; for example special or electrical components, with backslash separating levels), family, ERP number, number, number type (internal, supplier, manufacturer, cross-reference), company, part status (work in progress, approved, released, under appraisal, active, obsolete, stipulated), creator, version, use in bill of materials (true/false), cost (per item or per unit depending on type: item for connectors, unit for wires/cables), weight (same rule), lead time, temperature range, variant, product color, quantity per packaging, creation date, modification date (operating-system date format). Additional info: description, designation 1 to 3.
- Optional units on values. Currencies: the symbols for dollar, euro, yen and pound plus ISO codes (EUR, USD, GBP, JPY, CNY, CHF, KRW, INR, BRL, TRY, RUB, ILS, ZAR, HKD, CZK, PLN, HUF, SEK, SKK). Weight: gram, kilogram, tonne, pound. Lead time: milliseconds up to weeks (ms, s/sec, m/min, h, d, w). Temperature: degrees C, degrees F, K. When omitted, default units apply.
**Acceptance:** Import a part with cost "12 EUR" and weight in lb and verify the stored values and units.

### HLIB-016 Import: free (custom) property types `[ext]`
**Shall:** Seized Schematic shall import typed free properties into the additional-info tab of any part.
**Details:**
- A free property column is declared with the CUSTOM label followed by a type keyword and a column name. Units are assigned from the type; some units come from units settings (HLIB-071), others are fixed SI/derived units.
- Types: acceleration (m/s²), angle (degree, radian, gradian), area (mm²), boolean (true/false creating a checked/unchecked box), color (name or #rrggbb), conductivity (S), currency, current (A, kA, mA), date (OS format), density (g/cm³), double, flow (m³/s), force (N), inertia (kg·m²), length-related density (kg/m, kg/km, lb/ft), length (mm, m, inch, ft, cm, km), mass (g, kg, t, lb), moment (Nm), power (W), pressure (Pa), resistance per length (Ohm/m, Ohm/km), temperature, text, time, velocity (m/s), viscosity (Pa·s), voltage (V, kV, mV, µV), volume (m³), work (J).
- Example: a part with name and category columns plus boolean, color, force, moment and pressure free properties.
- When a part with free properties replaces an existing one, three outcomes exist: free properties created in the library editor and later edited by the user are kept; free properties added in the workspace are added to the new part's list; a set created in the editor but never edited is overwritten when the new part has the same set and removed when it does not.
**Acceptance:** Import a boolean and a color free property and verify checkbox and color display.

### HLIB-017 Import: electrical component specific properties `[ext]`
**Shall:** Seized Schematic shall import the type-specific properties of connectable objects, wires, cables, prefabricated cables and ribbon cables.
**Details:**
- Connectable objects (connector, connectable object, terminal and sensor/relay/signal/etc.): gender (none, female, male; connectors only), required options (cavity seals, cavity plugs, wire terminals, wire terminals on pin, multiple seals; only one option may be imported per part), fixed extra length, preferred coating, stripping length, cavity size.
- Wire: cross-section (mandatory), outside diameter (mandatory), bending radius, material code, max resistance, max voltage, max current, electrical class, color (name or #rrggbb), imprint, strands, insulation (true/false), stripe color.
- Cable and prefabricated cable: outside diameter (mandatory), bending radius, max voltage, fixed length. Connectors of prefabricated cables cannot be imported by this feature.
- Ribbon cable: height (mandatory), width (mandatory), bending radius, max voltage, fixed lengths only (true/false), color.
**Acceptance:** Import a wire lacking outside diameter and verify the row is rejected as invalid.

### HLIB-018 Import: special electrical component properties `[ext]`
**Shall:** Seized Schematic shall import type-specific properties of splices, capacitors, resistors, fuses and lights.
**Details:**
- All five: size/diameter (mandatory), the required-options keyword (one option per part), color, fixed extra length, preferred coating, stripping length, cavity size (splice and the others share these connectable-object extras).
- Splice: embedded length, splice type (abutting, overlapping).
- Capacitor: capacity, max voltage. Resistor: resistance, power dissipation. Fuse: time to respond, rated current. Light: power consumption, rated current.
- Default sizes come from default settings (HLIB-072).
**Acceptance:** Import a fuse without size and verify rejection.

### HLIB-019 Import: types with only global properties `[ext]`
**Shall:** Seized Schematic shall import parts, connector housings, backshells, leading parts, clips, grommets, assemblies, devices and 2D elements using only global properties and the description.
**Details:**
- No type-specific import properties exist for parts/connector components (part, housing, backshell), leading parts (leading part, clip, grommet), assemblies and devices, and 2D elements (drawing border, drawing header, nail, 2D symbol, wire symbol), likewise for multiple seals and user-defined accessories (see HLIB-020).
- Assemblies and devices import through the same external-data wizard.
**Acceptance:** Import a backshell row with part number, category and description only.

### HLIB-020 Import: attached parts and accessories `[ext]`
**Shall:** Seized Schematic shall import crimp applicators, wire terminals, cavity seals, multiple seals, cavity plugs, labels, user-defined accessories and cable ties.
**Details:**
- Crimp applicator: applicator ID, crimp force, tool options.
- Wire terminal: cross-sections (mandatory, range value such as 0.5-1.2), diameters (mandatory, range), fixed extra length, stripping length, base material, coating, gender (none, male, female), with protection (true/false), pull-off force, insulation crimp required (true/false).
- Cavity seal: cavity size (mandatory), diameters (mandatory, range). Cavity plug: cavity size (mandatory). Multiple seal and user-defined accessory: global properties only.
- Label: label text, with label variables such as name or pin placeholders in dollar signs.
- Cable tie: max bundle diameter (mandatory), width (mandatory), color.
**Acceptance:** Import a wire terminal with a scalar cross-section and verify it is rejected (range required).

### HLIB-021 Import: surface protections `[ext]`
**Shall:** Seized Schematic shall import the six surface-protection types (loom, wrap tape, flexible tubing, braided sleeve, shrink tubing and the generic kind).
**Details:**
- Loom: max diameter (mandatory), wall thickness (mandatory), color.
- Wrap tape: width (mandatory), thickness, overlap, color.
- Flexible tubing: inside diameter (mandatory), outside diameter (mandatory), min bending radius, max fill ratio, color.
- Braided sleeve: diameter (mandatory, range), knitted density, braid crossings per inch, length correction, color.
- Shrink tubing: diameter before shrinking (mandatory), shrunk diameter, length correction, color.
- Generic surface protection: color.
**Acceptance:** Import a loom and a shrink tube and verify mandatory enforcement.

### HLIB-022 User-defined properties editor `[ext]`
**Shall:** Seized Schematic shall provide a per-library editor for user-defined property definitions that parts can carry.
**Details:**
- Entry: File > Settings > User-defined properties. The list is library-based; each library exposes only its own definitions. Identifying names are unique and consist of dot-separated levels shown as a tree.
- Create: button "Create new user-defined property definition" opens a dialog with identifying name, type (determines storable values) and a "Part reference" checkbox (also usable as a part-reference property). Name rules: must not start or end with a period; must contain at least one period; only letters, digits, period, underscore, hyphen, ampersand and hash; a platform-reserved word may not be used as a level (a similar name with extra characters is fine). Options chosen at creation cannot be changed afterwards. Changes persist only when the editor is closed with OK.
- Manage: select a node to see and modify the other settings of the property (same settings as the platform's property configuration).
- Remove: mark the property "Do not use anymore" and use the button that removes all such definitions; those still assigned to parts are not removed and a dialog reports them. Confirm with OK to persist.
- User-defined properties synchronize with those of other Seized Schematic products (the former free properties of the schematic product are separate and have their own tab and browser).
**Acceptance:** Create "a.b" and try ".a", "ab" and a name ending in a period to see validation errors; mark a used property for removal and see it retained.

### HLIB-023 Connection to the parts master data database: overview `[later]`
**Shall:** Seized Schematic shall allow the library editor to be connected to an existing Seized Schematic master data database or create one, for file-system and database libraries.
**Details:**
- Synchronization is real-time between both sides; Reload categories in the category tree refreshes the view. Database libraries need a common database on one server; file-system libraries link their library file to a master-data link file.
- Categories cannot be assigned manually while connected: they are derived from the external-numbers table and the master-data manufacturer. A component with no data in the external-numbers table appears directly under its type (and also under a "Not set" category if present). Default category tree is Type > Supplier (see conflict note in HLIB-066).
- A new minor version cannot be created while connected, but variants synchronize from master data.
- Master-data parts without all mandatory harness properties appear red in the editor, can be edited to complete them, and appear in the workspace part navigator but cannot be placed.
- The master-data side offers a tool to migrate legacy free properties; the harness module supports free properties only, so the "delete" action must not be chosen when migrating.
- Update connected databases only with the library editor to avoid data loss.
- Usual classification: the wiring-related electrical types (connector, cable, ribbon cable, wire, splice, terminal, assembly, device, wire terminal) land in the electrical engineering generic group under a matching product group and subgroup, falling back to subgroup "undefined"; motors and PLCs map to connectable objects; parts, leading parts, accessories, attached parts and surface protections go to the mechanics group; 2D elements go to the "undefined" group.
**Acceptance:** Create a part in the editor and see it in master data; clear mandatory fields on the master side and see it red in the editor.

### HLIB-024 Master data synchronizer: deployment and operation `[later]`
**Shall:** Seized Schematic shall keep the harness library and master data in step with a synchronizer available as application (integrated or background) or as a server service.
**Details:**
- Three deployments with the same function: integrated application, background application, service. Applications can run on every workstation; if several try to sync the same database only the first works and others wait, taking over when it stops. The service runs permanently on one designated Windows host even with no user logged in (recommended for large central deployments).
- Process: periodically scan the database for changed, modified or deleted parts on either side and apply changes to the other side; if both sides changed the same part the last change wins. While a part waits for synchronization it is shown light gray but remains editable and usable.
- Integrated mode: enabled by a general setting (HLIB-066); only the active synchronizable library is synchronized; switching to another synchronizable library adds it to the list; switching to a non-synchronizable one stops syncing; best for small teams. A status icon in the status bars shows green (idle/initializing), orange (in progress or inspecting), red (error, see log), gray (not running). Icon visible only for a synchronizable library with integrated mode on.
- Background mode: user adds libraries manually to the controller list, starts and stops sync manually; workflow: open editor, connect a synchronizable library, open controller, ensure library is listed, start, edit and save, check history, open log on trouble, stop when done.
- Service mode: chosen only at installation; library must be in the controller list; service account configurable in the OS service manager (needed when an account prompt appears); the account needs: license server access on its TCP port (a platform application must first be run once with a license selected and "always use" option), read access to the common data and master-data macros directories, read/write on the harness data directory, and either Windows-authenticated read/write on the SQL server or an SQL login with read/write on the database matching the sync account. When a service exists, other instances should be background/none and not started.
- Requires a supported Seized Schematic schematic/panel/lifecycle product of the same major version.
**Acceptance:** Start two background synchronizers and verify only one syncs.

### HLIB-025 Synchronizer controller and sync verification `[later]`
**Shall:** Seized Schematic shall provide a controller UI to configure and monitor the synchronizer.
**Details:**
- Tabs: Synchronizer (status, start/stop, shows controlled process name; service start/stop needs administrator rights), History (last 25 updates; button to open full log), Settings, About (version, copyright).
- Settings: start controller after login; start synchronizer after login (disabled when the service is installed); local TCP port (leave default; communication is machine-local only); synchronization interval in seconds; platform system configuration to reuse its data paths; library list (databases are synchronized sequentially and one failing database does not stop others; Add opens an open-library dialog, Remove deletes the selected entry).
- How to tell whether a library is synchronized: for file-system libraries a valid master-data file path in current-library settings (also shown in statistics); presence in the controller list; library name leading recent history entries and timestamps in the full log; part colors in the list for a closed saved part (extended unsynchronized state suggests a problem); status icon not red or gray.
**Acceptance:** Edit a part, close it, and see a history entry for the library within one interval.

### HLIB-026 Part category mapping between harness library and master data `[later]`
**Shall:** Seized Schematic shall map harness part types to master-data classifications (generic group / product group / product subgroup) in both directions.
**Details:**
- Parts without a counterpart on the other side should be created where fully supported (wire terminals in the library, enclosures in parts management).
- Electrical: amplifier/controller, brake, converter, coupling, field distribution device, heater, inductor, logic item, terminator/filter, transformer, valve, modulator, power switchgear, rectifier, semiconductor map to a same-named electrical group with subgroup "undefined" (default) or "general". Connector maps to plugs with subgroups undefined/general plus female insert and male insert; cable to cables general; ribbon cable and prefabricated cable to the corresponding cable subgroups; wire to connections; terminal to terminals (undefined/general/terminal); PLC to PLC including analog/digital input/output card subgroups; motor to motors; connectable object to general / miscellaneous / special items; sensor/switch/pushbutton to sensor groups including analog, digital, level, light barrier, limit switch, proximity, switch/pushbutton; relay/contactor to relays incl. auxiliary block and contactors; signal device incl. data recorder, display, acoustic and lamp; protection device incl. circuit breaker, ground-fault current/voltage breakers, motor overload, overload, safety switch; transmission path; measuring instrument; voltage source/generator.
- Special: splice to connection splicer / line connector; light; capacitor; resistor; fuse to protection devices > safety fuse; logic item.
- Parts group: part to the mechanics classifications (general, 19-inch, busbars, enclosure, housing and accessories, mounting panels) and certain electrical accessory classifications (covers, end clamps, rails, partitions, switching locks, terminators, plug housings, cross-connectors, tools); backshell to the cover classifications; connector housing to plug housing classifications; leading part, clip, grommet to routing-accessories cable/tubing clamp; cable tie to routing accessories tie; user-defined accessory and label, crimp applicator, cavity plug/seal, multiple seal to mechanics undefined; wire terminal to plugs crimp contact; surface protections (all six kinds) to routing-accessories protection; 2D elements to undefined.
- Master-data classifications with no harness counterpart (cable source/target parts, plug accessories and labels, busbar systems, cable ducts, hook-up, lock systems, routing accessories/path/point, user-defined rails etc.) are treated as unsupported parts.
- Assemblies and devices comprise any object with pins from the electrical group (not wires, cables, special components); on the master side they live under assembly > plugs and function definitions are summed up through the "sum up function templates" action.
**Acceptance:** Synchronize a master-data motor and see a connectable object; a busbar system appears as unsupported read-only.

### HLIB-027 Master data property mapping: global, weight, tags `[later]`
**Shall:** Seized Schematic shall map global library properties to master-data fields during synchronization.
**Details:**
- Part number, creation date, creator, last editor, modification date, ERP number, manufacturer company, description, designation 1 to 3, quantity per packaging and cost per item/unit map to the equally named master-data general / properties / prices fields (cost uses the purchase price per price unit in the first currency).
- Part status "obsolete" maps to the master-data "discontinued" checkbox; other statuses are not synchronized. Clearing the discontinued checkbox restores the status the part had before it became obsolete (or before the checkbox was set).
- The external-numbers table (number, type, company columns) maps to the schematic type number, manufacturer (property and value), order number, supplier (property and value).
- Weight: cable weight and wire weight map to master-data weight per length; weight per item to mounting-data weight. Tags map to attributes.
- A connectable object created in master data without a 3D macro is shown as a cuboid with pins in the library 3D window, sized from master-data weight, width and height (mounting-data tab); if the cuboid is deleted it must be recreated manually. (Which values give the size is open; weight is not a dimension, so implementers should clarify.)
**Acceptance:** Set obsolete in the editor, verify master-data discontinued; clear it and verify the previous status returns.

### HLIB-028 Master data property mapping: wires, cables, ribbon cables `[later]`
**Shall:** Seized Schematic shall map wire, cable, prefabricated cable and ribbon cable properties, including colors and cross-sections.
**Details:**
- Wire: description; minimum bending radius factor; cross-section (function-template connection cross-section/diameter; same rules as cable wires); outside diameter; max voltage; color and stripe color (function-template connection color/number); supported function definitions: conductor/wire and general connection.
- Bending radius is stored as a dimensionless factor in the harness module and as a length in master data: master value = outside diameter x factor; factor = master radius / outside diameter.
- Color abbreviations (also for stripe, shield and cable wires), IEC style: WH white, BK black, RD red, GN green, YE yellow, BU blue, BN brown, OG orange, VT violet, GY gray, PK pink, GD gold, TQ turquoise, SR silver; other colors as hexadecimal such as #00bfff. A two-color wire is stored as concatenated abbreviations (e.g. green-yellow) and creating it in master data sets color and stripe color in the library automatically.
- Cable and prefabricated cable: wire name and wire product color, bending radius factor, outside diameter, wire cross-section, max voltage, number of wires (one function-template row per wire). Supported definitions for wires and shields: conductor/wire and general connection. A shield is recognised when the "shielded by" entry names a supported definition. A shield created in the library gets a cable-definition function plus a conductor of potential type SH. An empty cross-section means a non-conductive shield (Conductive unchecked). Wires of cables created in master data get Insulation activated.
- Prefabricated cable extra conditions: fixed length must be filled in or the part is invalid after sync. Only the first two module rows are considered for connectable objects (quantity and length ignored); each connectable object needs an identifier in either of two designation properties, used for conductor start and end; the function-template connection definitions of start and end must point at pins correctly, using either designation property or the row numbers of the function-definition list.
- Ribbon cable: same fields; supported definitions additionally include a shield / cable-definition entry; wires get Insulation activated.
- Cross-section rules (cables and ribbon cable wires): outside diameter is derived from cross-section; values in units not set in the library settings are converted to the library units; a value with area units is the cross-section; a value with length units is the outside diameter and the cross-section is computed; a value with no unit uses the unit field of the master record, and "as in project" there means the library unit settings; if the function-template entry is empty and the record's cross-section field has no unit, that value is the cross-section.
**Acceptance:** Create a green/yellow wire in master data and verify green color plus yellow stripe in the library; verify the bend-radius conversion both ways.

### HLIB-029 Master data property mapping: connectors, splices, terminals, connectable objects `[later]`
**Shall:** Seized Schematic shall map pin designations and function definitions of connectable object types.
**Details:**
- Connector gender maps to plug definitions: not set to male-and-female pin definition, female to female pin definition, male to male pin definition. Pin designation and connection point designations come from function templates. Supported definitions: plug definitions and 2-connection-point pins. Full pin name format: pin designation, separator, connection point designation(s).
- To keep multi-valued connection-point designations (e.g. A, B, C stored together) in master data while using several library pins: give all pins the same pin designation and give each pin its single value in the connection-pin-designations field.
- Splice: connection point designations; supported definitions are 3-point splicer, 4-point splicer, variable splicer and 2-point line connector. Full pin name: connection point designations only.
- Terminal: terminal designation, connection point designations, level. Same multi-pin technique applies with identical terminal designation and/or level. Supported definitions: variable terminals, terminals with saddle jumper, standard terminals with various numbers of connection points. Full pin name: terminal designation, separator, connection point designations, plus a " - Level n" suffix automatically when a level is used.
- Motor and PLC (as connectable objects): plug designation (PLC only in master data) and connection point designations; same multi-pin technique (motors have no plug designation, leave it empty). Supported definitions: pin / device connection points of all variants (general, N, PE, SH, 2-point, variable) and motor definitions (with PE 3/4 points, without PE, stepper, variable) and PLC definitions (box, I/O point, card power, network/bus cable, power supply, variable).
- Supported definitions for sensors/switches/pushbuttons (analog, digital, level detector, light barrier, mechanical limit switch, proximity, switch/pushbutton), relays/contactors (changeover, coil, NC, NO, protective circuit) and signal devices (data recorder, display, measuring instrument, acoustic, lamp).
- Pins created in the library are individual pins by default; grouped pins can also be used.
**Acceptance:** Synchronize a terminal with a level and see the " - Level" suffix in its full pin name.

### HLIB-030 Recategorizing parts in synchronizable libraries `[later]`
**Shall:** Seized Schematic shall let the user change a part's category in a synchronized library, keeping compatible data.
**Details:**
- Change through the Category field of the part view. Any master-data supported category is allowed.
- Global properties, additional info and accessories are always retained.
- Within a compatibility family the 2D and 3D windows, patterns, assigned protection materials, function definitions and special properties are also preserved, provided both types define them; across families the user must fill data again.
- Families: special electrical (splice, fuse, light, capacitor, resistor); connectable electrical types (every electrical type of the data model that has pins, i.e. all except wire, cable, prefabricated cable and ribbon cable); 2D elements (wire symbol, 2D symbol, nail, drawing header, drawing border); surface protections (generic protection, wrap tape, shrink tubing, braided sleeve, loom, flexible tubing); assemblies (assembly, device); parts (part, housing, backshell, hook-up, lock system).
**Acceptance:** Recategorize a motor to PLC and keep the 3D model; to a loom and lose it.

### HLIB-031 Importing 3D macros and connection point patterns from master data `[later]`
**Shall:** Seized Schematic shall import 3D geometry and connection-point patterns from master-data parts.
**Details:**
- Prerequisites: the part type supports 3D graphics; the part exists in both master data and the library; the master record has a graphical macro in its mounting data; an up-to-date Seized Schematic schematic/panel/lifecycle product, each connected to a synchronized library, is installed.
- The 3D macro is imported automatically on sync and shown as a STEP-based geometry. If contained, also imported: local connection point pattern, handles, mounting points, width handles, connection point cross-section. Pin size comes from the connection point cross-section (checked in the local pattern, then the pattern); if neither has it, the 3D settings default pin size is used.
- Later changes to the macro do not overwrite the imported geometry; manual re-import: in the 3D window, Edit > platform integration > Import 3D macro (updates local pattern, handles, width handles, mounting points).
- Connection point pattern: tells where pins go on the model; without one, pins form a default arrangement around the origin. Pins with empty names in the pattern are assigned in order (first position to first pin, etc.); named positions not matching library pins, or surplus pins, go to the default arrangement. Positions are relative to the part's handle, which may be offset from the global origin, so coordinates may change after import.
- Manual pattern refresh: Edit > platform integration > Update connection point pattern; pins deleted in a 3D document are not restored and must be re-inserted manually. A local pattern in the macro always wins over an assigned pattern.
- Also imported with the pattern: additional length becomes the pin's fixed extra length detail with Customize checked; stripping length becomes the pin's stripping length with Customize checked for each pin with a value; local pattern values take precedence.
**Acceptance:** Import a macro with named positions, then change the master pattern and verify nothing changes until Update is run.

### HLIB-032 Library batch actions `[ext]`
**Shall:** Seized Schematic shall provide a batch action wizard for mass-editing library parts (Tools > Batch actions).
**Details:**
- Increment part version: processor option to add 1 to the revision counter of each part.
- Update connection point pattern: for synchronizable libraries only; refresh patterns of all parts from master data.
- Import 3D macros from master data: for synchronizable libraries only; imports macros for parts that have a graphical macro in mounting data. Parts whose 3D was already imported are unaffected and must be updated manually.
**Acceptance:** Run the revision increment and see all revisions go up by one.

### HLIB-033 Library view user interface `[ext]`
**Shall:** Seized Schematic shall provide a library view for browsing and managing the open library alongside a part view for editing one part.
**Details:**
- The part view shows while a part is being edited or newly created; the library view shows when the library tab itself is chosen.
- Categories panel: top of the left sidebar by default; full category tree; selecting a category lists its parts; context menu creates new parts, renames and deletes categories, exports the category; renaming a parent to an existing name merges. Keys +/- expand/collapse a node, * expands node with all subnodes, / collapses all.
- Parts list: centre; shows the selected category or query result. Right-click on a column header opens Select visible properties: pick part type, check/uncheck columns, reorder with Move buttons; settings are per type. Change category popup command moves all selected parts. Ctrl+C copies visible rows and columns as text (e.g. for CSV); Ctrl+A selects all; Ctrl+F opens a find panel that quickly filters the list.
- Part info sidebar (right by default) for the selection: preview (user-chosen graphic from additional info; 3D preview for types with 3D, 2D drawing for 2D objects); general information (select several parts and click a value such as supplier, status or family to edit it for all, confirm with Accept value); mandatory type-specific properties; tags; user-defined properties; free properties.
- Query panel, query command bar and part number search drop-down in the top right (HLIB-036/037).
- Save changes dialog on saving invalid parts or closing unsaved part tabs: lists parts with a validity indicator (savable / unsavable), reasons as child nodes, issue kinds warning vs error; options save, close without saving, cancel; Save invalid parts checkbox makes warning-only parts savable but never error parts (the checkbox mirrors the same setting in common settings).
- Invalid-part behavior as in the data model.
**Acceptance:** Select three parts, change status via part info, verify all three update.

### HLIB-034 Library actions `[ext]`
**Shall:** Seized Schematic shall provide actions on parts in the main menu, ribbon and parts-list context menu.
**Details:**
- Edit part opens the selected item in the part environment. New part creates a part and does not depend on the selection. Copy part(s) creates copies opened immediately for editing, named like the original with a "Copy" addition. Delete part(s) removes the selection; an open part cannot be deleted. Export part(s) writes selected parts to a library export file (HLIB-010). Also Where used (HLIB-036) and Change category.
**Acceptance:** Copy a part and check the "Copy" name; try deleting an open part and see refusal.

### HLIB-035 Accessory lists `[ext]`
**Shall:** Seized Schematic shall provide accessory lists: non-graphical parts grouping other parts and attachable as accessory to a part.
**Details:**
- Placing a part with an accessory list in the harness workspace or workdesk places every listed part as an individual accessory.
- Create: Accessory lists tab of the library view > Create > Accessory list; the name in the part number field must not exceed 40 characters; add members in the Accessories tab.
- Accessory lists from master data may reference non-existing parts; these are imported and flagged with an icon but not placed.
- Accessories tab of a part view also has a "place graphically" column whose value defaults the placement method in the accessory placement dialog when the part is placed (can be overridden per placement).
**Acceptance:** Create a list with a 41-character name and see rejection.

### HLIB-036 Queries `[ext]`
**Shall:** Seized Schematic shall provide stored property-based queries over the library.
**Details:**
- Query toolbar commands: clear, open selected, update/save, delete, start, stop. Predefined queries drop-down holds saved queries and is also where a name is typed. Types filter narrows results to checked part types. The query table has one condition per row: property name, comparison, value; operators depend on property. All conditions and the types filter are combined with AND.
- Comparisons: equals (case-insensitive exact), not equals (case-insensitive), less, less or equal, greater, greater or equal (numeric only), contains (case-insensitive substring), like, not like (pattern), exactly equals (case-sensitive).
- Like patterns: asterisk any run, question mark one character, character sets [a-c], negated sets [!aqt]. Examples: *123*, ???, [a-c]*, [!aqt]*, not like FES*.
- An outside diameter condition matches items with a range (special components, cavity seals, wire terminals, braided sleeves) and items with a single value (wires, cable ties, cables, flexible tubing, looms).
- Linked-parts condition finds items whose linked parts (accessories, wire terminals, crimp applicators) meet the condition; the reverse "Where used" context command lists items referencing the selected part.
- Queries may use user-defined and master-data properties.
- Create: set conditions, name, types filter, Update/save, Start. Edit: open, change, Save; editing the name creates a new query. Delete: removes the stored query but the conditions stay in the table. Use: Start shows results in category browser and parts list; Stop restores everything.
**Acceptance:** Run outside diameter <= 2 and see both ranged and scalar items; edit a query name and see a second query.

### HLIB-037 Query command bar and quick search `[ext]`
**Shall:** Seized Schematic shall allow filtering through the ribbon query bar and a quick search.
**Details:**
- Query command bar: choose a saved query on the left (starts automatically) and optionally a tag on the right to filter by tag; Stop cancels all filters.
- Quick search accesses ribbon commands; inside the library and workspace documents it additionally matches against part number, the three designations, description, family, ERP number, and both the names and the values of free properties. In the library it runs a query of the quick-search condition with the contains comparison; the tree and list stay filtered until Stop is pressed in the library ribbon.
- A part number search drop-down finds parts whose number contains a string.
- The global search field at the top right of 2D/3D environments finds commands or selects items whose part number or properties contain the string.
**Acceptance:** Quick search a designation substring, see the filtered list persist until Stop.

### HLIB-038 Material editor and style library `[later]`
**Shall:** Seized Schematic shall provide a material editor and a style library of reusable materials.
**Details:**
- Materials can be assigned to every surface-protection type, and through the properties panel to imported 3D geometry and to the library primitives (cuboid, cone, torus, sphere, cylinder, tube, extrusion, revolved extrusion); in 3D documents also to bundles, parts, backshells, connector housings and imported 3D files. Colors and textures render according to the current view. Reset removes an assignment.
- Create: Style library > Create > Material; enter a name; live preview. Fields: diffuse color (base), ambient color, emissive color, specular color and specular exponent (spot size), transparency; textures list with Browse (add image) and Delete; diffuse map (main surface color) and either normal map (fake bumps) or reflection map. OK saves, Cancel discards.
- Style library tab lists materials; right-click Edit (opens editor), Copy (duplicates), Delete or Del key.
**Acceptance:** Create a transparent material with a texture and apply to a cylinder.

### HLIB-039 Hatch editor `[later]`
**Shall:** Seized Schematic shall provide a hatch editor and style-library management of hatches usable on surface protections, bundles and cables in nailboards and cable drawings.
**Details:**
- Create: Style library > Create > Hatch; name; live preview with a rectangle standing for the path. Outline checkbox enables a shape drop-down; fields: shape, distance between shapes, width, height, thickness, offset from path; Baseline draws a line between shape and path. Two hatch lines each with first line, angle, distance, thickness, offset; giving both an offset makes two parallel hatches. Reset removes an assignment; OK/Cancel.
- Style library tab: Edit, Copy, Delete (menu or Del).
**Acceptance:** Create a hatch with outline and baseline and see it in the preview.

### HLIB-040 3D environment layout and navigation `[ext]`
**Shall:** Seized Schematic shall provide a 3D environment for building the 3D model of a library part.
**Details:**
- Components: 3D navigation panel (tree of window content, left sidebar by default; Ctrl and Shift multi-select; +, -, *, / expand/collapse), 3D working window (centre, under the part tab; supports 3D mouse devices), 3D properties panel (right; reopened via View > Panels > Show properties), menus and ribbons, global search field.
- Navigation cube (top right): click sets nearest view; Shift+click sets the exact standard view; home button applies the home view from settings; Shift+home saves a user home view. Rotation arrows rotate the view by 90 degrees either way.
- Models are reused in the harness workspace.
**Acceptance:** Shift+click the cube face and verify exact standard orientation.

### HLIB-041 3D object control, selection, grouping `[ext]`
**Shall:** Seized Schematic shall provide select, move, rotate, scale, group and highlight commands for 3D objects.
**Details:**
- Selection pointer: click, Ctrl-click multi-select, drag rectangle. Middle-drag rotates around the camera target (default view centre; temporarily the bounding-sphere centre of an object under the cursor); Shift-click moves the target to the clicked object's bounding-sphere centre. Alt-click opens an object-selection dialog listing the object's sub-parts, selectable, with Show all toggling visibility.
- Move and Rotate: operate in global or the object's local coordinate system (switch in command bar; rotation around X and Y only in local); Position field with Move/Rotate buttons applies exact values around/along an axis; drag axis handles; drag handle planes to move freely; finish with Cancel or Esc. Movable: objects, leading path control points, objects relative to a coordinate system placed on them, multiple objects.
- Scale: uniform with a scale handler.
- Enable highlighting toggle: hover highlights and tooltips (e.g. wire ends, length, pin count); View > Options; tree-view hover highlighting works even when off and can be disabled in settings; per-object Highlightable property excludes an object.
- Group: needs at least two selected objects (and groups); members remain selectable in the navigation panel; Ungroup keeps contents and subgroups.
**Acceptance:** Group two cuboids, scale the group, ungroup and verify members keep their scaled state.

### HLIB-042 3D view commands, predefined views and render mode `[ext]`
**Shall:** Seized Schematic shall provide fit/zoom commands, predefined camera views and render modes.
**Details:**
- View ribbon: Fit (all objects), Zoom to (selection; also popup), Zoom to area (drag rectangle).
- Predefined views: ISO, top, bottom, right, left, front, rear via View > Predefined views or numeric-keypad keys, which always work in 3D documents.
- Render mode switch: solid, solid plus wire, wire.
**Acceptance:** Press numpad 7 and see the top view; switch to wire mode.

### HLIB-043 Design aids for placing and creating objects `[ext]`
**Shall:** Seized Schematic shall offer design aids in the command bar when creating or placing objects in 3D.
**Details:**
- Free: key points anywhere; no existing key points shown. Key points: snap to key points of existing objects, or place anywhere. Surface: pick a flat surface of an existing object, then place within its plane. Plane: pick a reference or auxiliary plane, then place within it. Lock axis: place control points only along a locked axis. Lock plane: only within a locked plane.
- Aids can be chained (plane then key point on it).
**Acceptance:** Select Plane aid, choose an auxiliary plane, and verify a placed pin lies in that plane.

### HLIB-044 Alignment commands `[ext]`
**Shall:** Seized Schematic shall provide surface-on-surface, point-on-point and edge-on-edge alignment between a source and a target object.
**Details:**
- Source moves to target; applies to all user-created objects except annotations; reference planes can be targets only; no relationship is stored.
- Surface on surface (Edit > Alignment > Surfaces): offset in command bar (zero places surfaces in contact, nonzero parallel at offset); pick source then target surface; not usable in wire render mode.
- Point on point (Edit > Alignment > Key points): original rotation retained. Edge on edge (Edit > Alignment > Edges).
- Elements are picked by left-clicking the highlighted face/point/edge.
**Acceptance:** Align a box face to a plane with offset 5 and verify parallel gap.

### HLIB-045 Distance measuring (2D and 3D) `[ext]`
**Shall:** Seized Schematic shall provide temporary distance measuring in both environments.
**Details:**
- Edit > Tools > Measure distance. Types: linear (start and end) and continued (chain of links, total shown at end of chain; right click ends). In 3D choose Free, Key point or Surface mode in the command bar.
- Measurements vanish on Delete or when another command starts. They are for checking only; permanent dimensions use the dimension object.
**Acceptance:** Chain three links and see the total.

### HLIB-046 Pattern (array) creation in 3D `[ext]`
**Shall:** Seized Schematic shall create arrays of 3D geometry, pins and groups.
**Details:**
- Edit > Tools > Create pattern: distance offsets per axis (negative reverses), odd-row offset, number of copies per axis, naming pattern (name prefix, separator, starting index for suffix), live preview, rotation handle, OK.
- Grouped pins cannot be patterned (a connectable object can have only one grouped pin). Patterning a group copies group and members and creates group nodes in the tree. Several selected objects can be patterned together.
**Acceptance:** Pattern a pin 3x2 and verify names with suffixes from the starting index.

### HLIB-047 3D mouse (six-degree-of-freedom device) support `[later]`
**Shall:** Seized Schematic shall support 3Dconnexion SpaceMouse devices for navigation in 3D/2D documents and library windows.
**Details:**
- Sensitivity, button programming and macros are configured in the device driver. Two display toggles exist, one per input device, for a rotation-center marker (a black dot that stays visible whatever the opacity of selected objects); located in application 3D settings and workspace environment settings.
- Center of rotation: bounding boxes of selected objects, or all scene items when nothing is selected. Avoid the driver's automatic center setting; do not use mouse and SpaceMouse for rotation simultaneously.
- Any command that can have a keyboard shortcut can be mapped to a device button, including menu buttons; commands do nothing outside their environment. Prefer mapping the application's view commands over the driver's predefined ones. Driver version at least 10.6.5 is required; devices older than about 2013 may be unsupported.
**Acceptance:** Map the ISO view command to a button and trigger it in a 3D window.

### HLIB-048 3D primitives (cuboid, cone, torus, sphere, cylinder, tube) `[ext]`
**Shall:** Seized Schematic shall create six solid primitives with mouse or command bar.
**Details:**
- Entry: Place > Primitives > <shape>. Placement options per data model.
- Cuboid: four clicks - first corner, width, depth, height; command bar: X/Y(/Z) of first point, then second point or distance (length of first segment), etc.
- Cone (circular base, apex above): center, radius, height; the mouse sets orientation. Cylinder: center, radius, height with orientation. Tube (hollow cylinder): center, inner radius, outer radius, length with orientation.
- Torus: center, main radius, secondary radius. Sphere: center, radius.
- Command-bar mode accepts typed radius or a click for each value.
- Edit afterwards in the properties panel (HLIB-056).
**Acceptance:** Create a tube with inner radius 2 and outer 3 and check properties.

### HLIB-049 Extrusions and revolved extrusions `[ext]`
**Shall:** Seized Schematic shall create extrusions (prisms from a polygon base) and revolved extrusions.
**Details:**
- Extrusion: Place > Extrusions > Extrusion; click base points, right-click (or Finish in command bar) closes the base; then set orientation and height (typed height, mouse orientation).
- Revolved extrusion: base as above; then pick an axis of revolution (draw a line, select an existing edge, or enter X/Y); then the end angle by click or typed value.
- Distance mode allows segment lengths with mouse-defined direction.
**Acceptance:** Revolve a triangle 180 degrees.

### HLIB-050 Pins, grouped pins, ribbon grouped pins and connection pins `[ext]`
**Shall:** Seized Schematic shall create the pin objects of connectable-object models.
**Details:**
- Pin: area where a wire attaches; Place > Pins > Pin; click or enter X, Y, Z and radius. A connectable object (connector, connectable object, terminal) cannot combine single pins with a grouped pin. Wire-connection pin properties are set in the owner's properties (detail pin settings).
- Grouped pin: a container holding all pins of a connectable object; required for connecting a cable; one per object, not combinable with pins or ribbon grouped pins; creating one converts existing pins. Property Number of pins is linked to detail pin settings. Place > Pins > Grouped pin.
- Ribbon grouped pin: same container concept for ribbon cables; one per object; creating converts existing pins; dimensions width, height, length; Inline checkbox - a ribbon cable cannot end on an inline pin but must pass through it, so the object can only be placed between cable ends.
- Connection pin: auxiliary pin only in assemblies and devices; pins (including grouped) of contained connectable objects can be mapped to it so all wires attach to one point and detail wiring follows the mapping automatically; one connection pin per assembly/device; only available in the assembly and device 3D window. Mapping opens from the Edit button in the pin's general section: a dialog lists contained connectable objects; check single pins or a whole object.
**Acceptance:** Create a second grouped pin and see refusal or conversion per rule; map two connector pins to one connection pin.

### HLIB-051 Auxiliary 3D objects `[ext]`
**Shall:** Seized Schematic shall provide auxiliary planes, grids, radial grids, annotations and coordinate systems in the 3D environment.
**Details:**
- Auxiliary planes, grids and radial grids exist only in the library, not in the workspace, and are used for placement. Plane: Place > Auxiliary > Plane; three points (origin, width, height) by mouse or typed.
- Grid: Place > Auxiliary > Grid; choose a design aid; start point; Input mode Point (X,Y,Z of first, second, last point; cell width and height) or Distance (length, cell width and height) or mouse placement; terminates at the last shape point; size and cell count editable later in the Advanced section.
- Radial grid: Place > Auxiliary > Radial grid; center; radius (typed or dragged); No. of rays; circle distance.
- Annotation: Place > Auxiliary > Annotation; free or anchored to a key point with a connecting line; in command bar set font, font properties and text first, press Enter, then position.
- Coordinate system: Place > Handles > Coordinate system; center, X axis vector, rotation around X (or typed center and X/Y/Z rotation); used to align objects in the workspace and to place objects in the library.
**Acceptance:** Place a radial grid with 8 rays and snap a pin to a ray intersection.

### HLIB-052 Leading part objects: leading path, control point, clip point `[ext]`
**Shall:** Seized Schematic shall create the geometry of leading parts.
**Details:**
- Only available while creating a leading part. Leading path: Place > Auxiliary > Leading path: click points, right-click to finish; command bar: min bending radius, path diameter, first point; those two values persist as defaults across parts until changed.
- Path properties: diameter, length (computed), min bending radius, highlight bends (bends tighter than the minimum are highlighted), max diameter and min diameter of bundles allowed (also on path end points). Compliance of bundle diameters is checked in the 3D document tasks panel.
- Control point: mouse only; Place > Auxiliary > Control point; click on the path to make it flexible; also movable.
- Clip point: Place > Auxiliary > Clip point; center then radius; properties radius, max diameter, min diameter; often the center of a larger holding structure; compliance checked in workspace tasks.
**Acceptance:** Make a path with a tight bend and see it highlighted.

### HLIB-053 Inserting library items inside 3D models `[ext]`
**Shall:** Seized Schematic shall allow assemblies and devices to include other library items.
**Details:**
- Commands: Place connectable object (connectors, connectable objects, terminals), Place part (parts, connector housings, backshells), Place leading part (leading parts, clips, grommets), Add non-graphical accessory (any item type placed without 3D representation, shown only in tree view, used for reports in the workspace).
- Procedure: Place > Parts > category; choose from the part navigator, OK; click location or enter X,Y,Z. Non-graphical parts need no location.
**Acceptance:** Add a non-graphical label to a device and see it only in the tree.

### HLIB-054 Handles, main handle and mounting points `[ext]`
**Shall:** Seized Schematic shall support handles, main handles and mounting points for alignment and stacked placement.
**Details:**
- Main handle: alternative origin; only one per part; when imported with a macro always at the origin; the cursor attaches to it when placing the part; Place > Handles > Main handle. Its list of named mounting points (case-insensitive) is edited in the properties panel with an Add-filter-item dialog and delete button; during placement the G key cycles through listed named handles (all handles if no list exists).
- Handle: Place > Handles > Handle; aligns with handles of other parts. Mounting point: Place > Handles > Mounting point; a point onto which other parts attach by their main handle.
- These objects are available on connectors, connectable objects, terminals, assemblies, devices and mechanical parts such as end clamps, covers and busbars.
- Defaults for name prefix, color and size in 3D settings; library prefixes do not rename imported ones.
- Workspace placement onto mounting points: with a base part holding mounting points, enable Toggle placing on mounting points; the new part snaps to the first mounting point; arrow keys switch; click or Enter completes; "single slot placement" skips occupied points.
- Naming convention for a well-designed part: main handle G1; handles V1-V4, M1-M4 and C; optional width handle W, generated automatically when the width in master-data mounting data is smaller than the distance between M2 and M4 so terminals in a generated strip are spaced M2 to W. Deviation not recommended, especially for G1 and W.
**Acceptance:** Define mounting points MP1, MP2 and press G while placing to cycle.

### HLIB-055 3D model export and import `[ext]`
**Shall:** Seized Schematic shall export the 3D window content and import external 3D geometry.
**Details:**
- Export (Edit > Export > 3D model): STEP (AP203 ed.2, AP214 ed.1, AP242 ed.1-3; default AP242; set in data exchange settings), 3MF 1.2.3, ACIS 5.0 (SAB, SAT), IGES 5.1, JT 8.1/9.5/10.0, Parasolid 14.0 (X_T), PRC, STL, Universal 3D, VRML 1.0/2.0, Wavefront OBJ. File extensions STP, STEP, STPZ, 3MF, SAB, SAT, IGS, IGES, JT, X_T, PRC, STL, U3D, VRML, OBJ.
- Import (Edit > Import > External geometry), multi-file selection: ACIS up to 2023, AutoCAD 3D (DWG up to 2024), 3D Studio, Inventor (to 2026), CATIA V4/V5/V6 (3DXML), Collada, Creo/Pro-E, glTF 2.0 (GLTF, GLB), I-deas, IFC (IFC2 to 2.3.0.1, IFC4 to 4.3, IFCZIP), IGES 5.1-5.3, JT up to 10.9, Parasolid up to 37.1, PRC, Revit 2015-2025, Rhino 4-8, Solid Edge, SolidWorks 97-2025, STEP (AP203, AP214, AP242), STEP/XML, STL (tessellation only, no structure), U3D, Unigraphics-NX, VRML, Wavefront OBJ. Best results with boundary-representation sources.
- Imported objects appear in window and tree as imported file, top node, assembly or part nodes; geometry, appearance and properties are editable in the properties panel. Custom properties of source parts and assemblies are imported as user-defined properties.
**Acceptance:** Export to STEP AP242 and re-import; import an STL and confirm no tree structure.

### HLIB-056 3D object properties panel `[ext]`
**Shall:** Seized Schematic shall show and edit the properties of selected 3D objects grouped in sections.
**Details:**
- General: name, highlightable, selectable (clicking selects). Display: color. Advanced: object-specific fields (radius, lengths...). Position: position relative to the origin of the reference planes; rotation (initially 0). Free properties: custom name/value pairs. Pin properties (only for grouped pins): number of pins and, for ribbon grouped pins, the inline flag.
- Material assignment (HLIB-038) is also exposed here for imported files and primitives.
**Acceptance:** Clear Selectable on a cuboid and verify it cannot be picked.

### HLIB-057 2D environment layout `[ext]`
**Shall:** Seized Schematic shall provide a 2D environment for drawing the schematic representation of a library part used in nailboards.
**Details:**
- 2D navigation panel (tree; +, -, *, / keys), 2D working window, 2D properties panel, menus/ribbons, global search field. A part can have more than one 2D window (add/remove via Ctrl+F2 / Ctrl+Shift+F2).
**Acceptance:** Add a second 2D window to a part.

### HLIB-058 2D object control commands `[ext]`
**Shall:** Seized Schematic shall provide select/move/rotate/scale, grouping, flip, z-order, view and highlight commands in 2D.
**Details:**
- Selection pointer: click, Ctrl-click, rectangle; Shift multi-select in the tree; drag to move or arrow keys (hold to repeat); drag object handlers to reshape (needs highlighting enabled; behavior depends on object type); choosing the pointer terminates a running command.
- Move: free drag, drag handler along an axis, arrow buttons, typed X/Y. Rotate: drag handler, clockwise/counter-clockwise buttons, typed angle with OK. Scale: proportional with scale handler. Shortcuts as in HLIB-004.
- Group (at least two objects) / Ungroup (retains members and subgroups); changes to a group affect all members; groups appear in the tree; groups have no specific properties.
- Flip horizontal (mirror about vertical axis) and flip vertical (about horizontal axis) for objects such as splines and polygons, groups and imported drawings; texts can never be flipped.
- Z order: bring to front, bring forward, send backward, send to back.
- View: Fit, Fit to background (the area defined by drawing borders), Zoom to, Zoom to area.
- Enable highlighting and per-object Highlightable as in 3D.
**Acceptance:** Flip a group horizontally and verify text inside is not mirrored.

### HLIB-059 2D environment elements: background, global grid, grid modes `[ext]`
**Shall:** Seized Schematic shall provide a fixed background and global grid with five drawing modes.
**Details:**
- Background: exists in every 2D environment; shows scale and origin (0,0 at its lower-left corner); cannot be added or removed, only shown or hidden; selectable only in the tree under Environment; not stored with the object so absent in the nailboard; size from preset A4 to A0 or user-defined width and height.
- Global grid: exists in every 2D environment, hidden by default; selectable only in the tree; distance settable separately in X and Y; setting both to zero hides it and frees movement; a value above zero re-enables.
- Modes (buttons under the properties panel; shared with the workspace): free drawing (grid hidden, no snapping), key points (snap to other objects' key points only), invisible grid (hidden, snapping), free grid (shown, no snapping), visible grid (shown, snapping).
**Acceptance:** Set grid distance to zero and verify the grid disappears and snapping stops.

### HLIB-060 2D primitives `[ext]`
**Shall:** Seized Schematic shall create basic 2D shapes with mouse or command bar.
**Details:**
- Line (Shapes > Line > Line): two points or length+angle. Polyline: several points, right-click or Finish. Spline: control points, right-click or Finish. Point: dimensionless. Rectangle (Shapes > Rectangular > Rectangle): first point, width point, height (fourth completed automatically). Polygon: closed with 3+ sides; right-click anchors last point; Finish in command bar. Grid (Shapes > Rectangular > Grid): two points define width, third click completes like a rectangle; command bar adds rows, columns and length.
- Circle (Shapes > Circular > Circle): center and radius; circle through 3 points. Arc: center, start point, end/angle (arc between second and third points; command bar uses radius and angle); arc through 3 points (arc between first and second points, defined once the third is set). Ellipse: center of major axis, end of major axis, minor axis by third click; command bar: length and angle of major axis and minor half-axis; ellipse through 3 points starts at one major-axis end.
**Acceptance:** Create an arc through three points and check the arc spans the first two.

### HLIB-061 2D annotations, dimensions and texts `[ext]`
**Shall:** Seized Schematic shall provide annotation, dimension and text objects.
**Details:**
- Annotation (Shapes > Auxiliary > Annotation): first click places the base, second the note; free or key-point linked; command bar: base X,Y, font properties, text, Apply or position with OK (or distance length+angle).
- Dimension (Shapes > Auxiliary > Dimension): first leader start (optionally key-point anchored), second leader start, then text position; command bar: coordinates or length+angle, font and position; usable in nailboard and cable drawing; has its own user-defined properties in the panel.
- Text (Shapes > Auxiliary > Text): click to place or set text properties then Apply and drag; editable alignment, font, position by X,Y. A text can display project/document properties through the formula editor (double-click the text value in the General section).
**Acceptance:** Make a text bound to a document property via the formula editor.

### HLIB-062 2D tables `[ext]`
**Shall:** Seized Schematic shall create editable tables in the 2D window.
**Details:**
- Shapes > Auxiliary > Table opens Table settings: use title (above), use note (below), use header (first-row column headers, thick border), auto size text (fit text to cell; off uses the font group values; applies only in the 2D window, not in the dialog), number of columns and rows, title and note text fields, table editor for cell text (double-click), numeric sorting (else alphabetical), font options for title, header, content and note plus border and inner lines.
- Import from file: text, CSV or XML; steps - pick file, choose separators (predefined or other), ignore lines starting with a character, columns and rows ranges (for example columns 5-10, rows 7-11).
- After OK, click top-left then bottom-right corner (also typed in command bar). Advanced properties in the panel; tables can be moved with the pointer.
**Acceptance:** Import a CSV range into a table with header and note.

### HLIB-063 2D drawing import and export `[ext]`
**Shall:** Seized Schematic shall import DXF/DWG drawings and export the whole 2D window.
**Details:**
- Import: Edit > Import > Drawing; DXF and DWG; click to place; imported objects have no specific properties but support the common ones.
- Export: Edit > Export > Drawing to DXF or DWG (2010 format; the source text says "DWF 2010" for one of them, presumably a typo for DXF).
**Acceptance:** Export and reimport a drawing and compare entity counts.

### HLIB-064 2D object properties panel `[ext]`
**Shall:** Seized Schematic shall show and edit 2D object properties.
**Details:**
- General: name, highlightable, selectable. Display (type-dependent): color, line type (continuous, dashed, dotted, ...), line thickness, enable fill (color and style), alignment (relative to the text handle), font (font, size, style). Advanced: object specific. Position: relative to lower-left [0,0] of the working window frame; the rotation/position center depends on object type (visible when Move or Rotate is active); rotation (initially 0); scale (initially 1).
**Acceptance:** Change scale of a rectangle to 2 and verify size doubles.

### HLIB-065 Settings dialog; export and import of settings `[later]`
**Shall:** Seized Schematic shall provide a settings dialog with filtering, and export/import of settings between the library editor and the workspace.
**Details:**
- File > Settings. Sections: general, 3D environment, 2D environment, data exchange, keyboard, units, defaults, plugins (and current-library settings). A filter field searches node names, setting names and current values.
- Export/import excludes the GUI language. Export via the Export button: choose settings by checkbox; project-specific and document-specific settings need an open project/document (e.g. open a 3D document, ensure its node is visible); application-node settings are always exportable, including conditionally visible ones. Sensitive settings carry a warning icon.
- Import via Import button: first page can create a backup (made after the dialog finishes; usable later as an import file); second page selects settings to import.
- Export files can be fed to the installer (HLIB-001).
**Acceptance:** Export, change a value, import with backup, verify value restored and backup file created.

### HLIB-066 Common settings `[later]`
**Shall:** Seized Schematic shall expose these common settings.
**Details:**
- Language (next launch; falls back to installation default when unlicensed). Override identity (text used for creator and last editor; default is the OS account name). UI color scheme (light/dark). Panel tab appearance (names, icons or both). Handler size (move/rotate/scale handlers). No. of undo steps. Key point radius. Key point display time (visibility after mouse-over highlight). 3D model width handle name (given to the width handle on import/re-import; changing it may need re-import; keep identical in library editor and workspace). Check for new version on launch. Do not expand tree view on selection change. Suppress tree view highlighting (no object highlight when hovering tree). Invert mouse zoom. Integrated synchronization with master data (starts the synchronizer while a synchronizable library is active; takes effect after restart; otherwise service/app needed). Save invalid parts (mirrors the checkbox of the Save changes dialog). Enable caching of remotely stored files locally. Ignore multi-language strings (master-data libraries only: single language-neutral value across GUI languages, otherwise per-language values with free-property names never empty and showing the last-filled language). Code of preferred language for multi-language strings (fixed language for all multilingual strings, or "current application language" as first option; input goes into that language).
- Separators: name/index separator in tree, full pin name separator (plug, pin, terminal designation), connection point designation separator.
- Paths: default paths for projects, display configurations, templates, libraries, library connections, HTML export; platform system configuration name; paths to platform data, platform documents (needed so parts keep attached-document links) and platform macros; a button loads these from a locally installed platform product. Using system configurations requires the schematic product to be started with administrator rights and the configuration parameter.
- Category tree: two lists (unused and in-use categories); defaults Type and Manufacturer in use (the synchronization overview states Type then Supplier - conflicting wording to be resolved by product decision); Add/Remove object buttons; the Type category cannot be removed; Move up / down / to beginning / to end set the level order.
**Acceptance:** Reorder the category tree and see the library tree rebuild.

### HLIB-067 3D environment settings `[later]`
**Shall:** Seized Schematic shall expose these 3D settings.
**Details:**
- General: color for selected objects; color for highlighted objects; default object color; reference planes visible by default; reference plane size; axis triad visible; background colors for dark and light schemes (two colors for a gradient, same for solid); mouse and SpaceMouse center of rotation visible; navigation cube visible (also hides home button and rotation controls), size, home button view; up direction axis.
- Pins: pin name prefix (shown in tree and connector properties), pin color, pin size (diameter), connection pin color, grouped pin color, ribbon grouped pin size, ribbon grouped pin notch color.
- Graphics: driver Direct3D (default) or OpenGL (may misbehave over remote desktop); preset best performance / balanced / best quality / user-defined (enables antialiasing, shading model flat / Gouraud / Phong / Gooch, pixel culling threshold, backface culling, alternate transparency); constant frame rate (enabled; raises culling up to the threshold when the frame rate drops, hiding small objects while moving the view); geometry quality (important for rounded objects).
- Grids: cell height and width for new grids; radial circle distance; number of rays (default 7, minimum 4, maximum 360).
- Handles / mounting points: name prefix, color, size for main handle, handle and mounting point; prefixes apply to items placed in the library, imported ones keep their names.
- Measuring: font, size, style. Paths: path end point color. Preview: preview layout (which 3D view is the item's preview). Texts: font for new annotations.
**Acceptance:** Set rays minimum below 4 and see rejection.

### HLIB-068 2D environment settings `[later]`
**Shall:** Seized Schematic shall expose these 2D settings.
**Details:**
- Background color; color for selected objects; color for highlighted objects; background size (presets or user-defined width/height, and orientation); grip size; 2D pin shape (square or round).
- Graphics: driver Direct3D (default), OpenGL, GDI; antialiasing; text greeking limit (texts displayed smaller than the limit, including in annotations, tables, dimensions, render as blocks; performance aid).
- Grids: cell height and width of the new global grid. Measuring: font. Preview: preview layout. Texts: font for texts, annotations, tables, dimensions.
**Acceptance:** Raise the greeking limit and see small texts render as blocks.

### HLIB-069 Data exchange settings `[later]`
**Shall:** Seized Schematic shall expose import and export tuning for 3D and DXF/DWG data.
**Details:**
- Import: tessellation quality for parametric formats; unit for VRML; default names for products, solids, surfaces; recognize multi-body solids (split into separate sub-parts such as Solid:1, Solid:2); import surfaces (extra nodes); import coordinate systems (from Creo, SolidWorks, Solid Edge, Inventor) with size and unit; import planes (auxiliary planes).
- Export: convert multiline-text colors to the older indexed color scale for DXF compatibility; export paths as one solid object; reference model geometry (each distinct geometry written once and referenced, smaller files, may cause problems in some formats; disable if so); JT file version; STEP file version.
**Acceptance:** Toggle reference model geometry and compare export file sizes.

### HLIB-070 Keyboard settings `[later]`
**Shall:** Seized Schematic shall let users view and edit shortcuts for global, workspace, workdesk, nailboard, cable drawing, 2D and 3D scopes.
**Details:**
- Select a shortcut node in the tree, double-click to open the edit field, press the combination (displayed joined by plus signs), click Create. If already assigned elsewhere the field turns red and the user decides to keep or choose another. Delete and Reset-to-default buttons exist.
**Acceptance:** Assign an existing combination and see the red warning.

### HLIB-071 Units settings `[later]`
**Shall:** Seized Schematic shall let users choose display units and significant figures for the library.
**Details:**
- Units selectable for: length, area, angle, mass, weight/length, voltage, current, resistance, temperature, currency, time, capacity, power, resistivity. Changing units (not the figures) does not affect existing objects.
- Significant figures: number of digits displayed; counts only digits after the decimal separator (e.g. 1252.9875 with 3 gives 1252.988; 1252 stays).
**Acceptance:** Set 3 and display 1252.9875.

### HLIB-072 Default settings `[later]`
**Shall:** Seized Schematic shall provide defaults for new items.
**Details:**
- Special components created in the editor or imported from schematic data default to 10 mm size; overridable.
- Connections: insulation color, shield color, wire color, default twist factor.
- Per special component type (capacitor, fuse, light, resistor, splice): Size, i.e. diameter used when no custom diameter was saved.
**Acceptance:** Change fuse size and create a fuse without a diameter.

### HLIB-073 Plugins `[later]`
**Shall:** Seized Schematic shall load third-party plugin libraries into the library editor and workspace.
**Details:**
- Plugins are built with the module's API and packed in dynamic libraries (several plugins per file) with one or more target modules (library editor, workspace, a document type); they appear in the Plugins menu of those areas.
- Add plugins file (local storage only, not network shares; available after restart) and Remove plugins file. File properties: enabled, name, version, modules.
- Automatic registration through OS registry keys under the product key: per add-on name and version, a string that enables auto-registration and a path to an installation XML that must contain the version and application-modifier values.
- If a plugin was built for another API version the user is told to contact the plugin creator.
**Acceptance:** Add a plugin file from a network share and see it refused.

### HLIB-074 Current library settings: master data link `[later]`
**Shall:** Seized Schematic shall store library-bound settings inside the library file.
**Details:**
- Synchronization node (file-system libraries only): master data file field linking exactly one master-data link file; without it the library cannot be synchronized.
**Acceptance:** Link a file and verify the Master data row appears in statistics.

### HLIB-075 Placement of accessories and property unification changes `[later]`
**Shall:** Seized Schematic shall support graphical placement of accessories and keep user-defined and free properties separate.
**Details:**
- Part accessories can be placed graphically in the workspace; the Place graphically column in the part's Accessories tab seeds the default in the accessories placement dialog, which can be changed per placement.
- User-defined properties of the harness module correspond to user-defined properties of the schematic product (previously synchronized with its free properties). A separate Free properties tab and browser exist for legacy free properties.
**Acceptance:** Set the column on, place the part, and see the dialog default.

### HLIB-076 Data rules from known support questions `[later]`
**Shall:** Seized Schematic shall document and enforce the following rules.
**Details:**
- A master-data part marked for deletion can be deleted in the harness module only if all components of the part are marked.
- Assemblies must use unique pin names; identical connectors with identical pin names cannot be told apart, so wires may attach to wrong pins.
- Parts not in the bill of materials show an empty balloon in drawings; enable the BOM flag on the library part to fix.
- Length calculation of objects routed through loops was changed in a past version to match the graphics.
- Wire colors in nailboards/cable drawings may be adjusted automatically to contrast with the background.
- Cable drawings use the whole cable unit and ignore electrical configurations.
**Acceptance:** Verify the BOM flag toggles the balloon.
