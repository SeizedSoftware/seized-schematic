# Configurator: Modules (Basic, Text, Schematic, 3D)

## Overview
The Seized Schematic configurator is a model-based generation facility: a modular-system developer builds a model out of libraries (components, parameters, formulas, resources, actions), and a project engineer instantiates and parameterizes that model to generate complete project documents automatically (schematic pages, 3D panel layouts, text and office documents, parts lists, PLC code). This area specifies the configurator modules that sit on top of the formula language and the configurator workbench: the basic module (library/project/unit organization, component types, parameters, placeholders and extension points, disablers, resources, data sources, media sources, model exchange, project-change files, authorization), the text module (template-driven text documents), the schematic module (generation of schematic pages, macros and project properties) and the 3D module (generation of 3D panel layouts: enclosures, mounting panels, rails, ducts, busbars, devices, cutouts). Formula-language syntax, the generic project-data model and the individual output editors are covered in other areas; this area defines how the configurator models are organized, parameterized, searched, maintained, exchanged and turned into output.

## Concepts and data model

**Assembly.** A library or a project; the dependency graph of assemblies (project -> modular-system libraries -> architecture libraries -> system libraries) is shown in an "imported libraries" view. Names of assemblies and all model objects must be unique within their container.

| Entity | Purpose / key attributes |
|---|---|
| Library | Container for units, components, parameters, interfaces, commands, actions, images, image registers. Imports other libraries (transitively). |
| System library | Built-in library supplying base object types. Set: base engineering objects, schematic, 3D panel layout, PLC (generic plus per-vendor variants), data source, document, graph, job server, media source, office, text discipline, word processing. A new library must import the system libraries whose object types it will specialize. |
| Project | Assembly holding instances (project components) of library components plus parameter values. Has a unique name, imported libraries, optional units (sub-projects), one mechatronic root and one root per discipline. |
| Unit | Folder-like structuring node in libraries and projects. Name unique within its parent unit. A project unit has its own mechatronic root and discipline roots. |
| Mechatronic component | Component type with: name, optional image, super class, abstract flag, comment, level configuration (top-level flag, permitted sub-components), installed (pre-instantiated) components, parameters, interfaces, methods. Concrete ones derive from an abstract/architecture component and inherit all attributes. |
| Architecture component | Abstract mechatronic component carrying only a functional level hierarchy. |
| Discipline component | Mechatronic-like component that references a resource (e.g. macro file, template). Abstract discipline components carry no resource and serve as super classes. |
| Placeholder | Slot inside a component with: name, permitted type, multiplicity, disabler formula; may be flagged as extension point. |
| Extension point | Placeholder bound to an interface; filled with components from variant libraries. |
| Parameter | Typed library object (own type, comment); is attached to components with per-component value/default/standardized flag. |
| Interface | Named set of parameters (name starts with capital I by convention), may extend other interfaces; components may implement several. |
| Data source | Object granting formula access to CSV or relational data. |
| Media source objects | Image, image register, image-register extension. |
| Action / Command | UI-bound operation (action) and atomic executable step (command). |
| Project-change file | Semicolon-separated text snapshot of a project's instances and values. |
| Model exchange file | Portable file containing selected assemblies for exchange/archival. |

**Name rule.** New object names must not contain any of the characters `( ) { } [ ] . : , ; - / \ § $ % & # ~ < > | =` so that names stay file-system-safe and usable inside formulas. A name field with an invalid or missing name is highlighted in red and the object is not created; creation happens when the editor is saved.

**Parameter slot fields (component's parameter page).** Value (entered value or formula), Default (inherited from the library; empty at library level), Result (project level only; computed from Value, falling back to Default), Standardized (true/false; a standardized parameter is greyed out in projects but remains overridable), Type, Declared in (object that declares the parameter), Comment.

**Resource states.** A discipline component is in one of: no resource (abstract), external resource (path only), internal resource (content stored in model). Transitions: internalize, externalize, import new resource, export. Per-discipline model variables decide whether new resources are internalized by default (schematic, media, word processing, each PLC variant); text disciplines have this as a checkbox on their configuration.

## Requirements

### ECM-001 Model organization: libraries, assemblies, system libraries `[later]`
**Shall:** Seized Schematic shall let developers organize configurator models as libraries (holding units, components, parameters, interfaces, commands, actions, images and image registers) combined with system libraries and project libraries into assemblies.
**Details:**
- A modular system is stored in a library; additional system libraries are imported depending on the disciplines needed.
- The available system libraries cover: base engineering types, schematic, 3D panel layout, three PLC families plus generic PLC, data sources, documents, graphical configuration (1D graphs), job server, media sources, generic office, word processing, text documents.
- An assembly is the configuration formed by system library + modular-system library + project library.
- A library catalog and a project catalog list all assemblies; creation is done from these.
**Acceptance:** Create a library importing a schematic system library; the imported-libraries view shows the dependency edge and the schematic object types become available for derivation.

### ECM-002 Switching the model data file `[later]`
**Shall:** Seized Schematic shall allow the user to choose which model data file backs the configurator and to switch between previously used ones.
**Details:**
- At first start the user selects a data file; subsequent starts reuse it.
- A menu entry "switch back-end" opens a list of previously used files; selecting one switches the data model immediately. "Select" opens a file chooser to add a new file, which then appears in the history list.
**UI:** Dialog "choose new backend" with file picker and OK; history list.
**Acceptance:** Switch from file A to file B and verify the library catalog now shows B's content; the history list contains both.

### ECM-003 Units (folders for structuring) `[later]`
**Shall:** Seized Schematic shall provide units as nestable folder-like nodes in libraries and projects.
**Details:**
- Created via the context menu of a library or unit (New > Unit); fields: name (validated per the name rule, unique within the parent), optional comment; saved with the editor.
- In libraries, units structure components, parameters etc.; mechatronic components are stored under units like folders.
- In projects, units split large projects into any number of sub-projects; each unit contains its own mechatronic root and discipline roots.
**Acceptance:** Create a unit in a project, add a mechatronic component beneath it, and verify the unit has its own mechatronic root.

### ECM-004 Creating libraries and importing libraries `[later]`
**Shall:** Seized Schematic shall provide a library-creation wizard and an imported-libraries editor page for managing library dependencies.
**Details:**
- Wizard: library name; optional selection of all system libraries, individual favorite system libraries, individual system libraries, all self-created libraries, individual self-created libraries. Selecting a self-created library automatically marks every library it depends on. OK adds the library to the catalog.
- Specific objects (e.g. architecture components) are derived from system objects, hence the matching system library must be imported.
- Existing libraries (and projects) manage imports on an "Imported libraries" page: an add-library action opens a library finder; after selection a graph of relations between libraries is drawn; a toggle shows only directly imported assemblies. For projects, all necessary system libraries are imported automatically.
**UI:** New-library wizard; library finder dialog; graph view with "hide indirect" toggle.
**Acceptance:** Create a library importing two others, toggle "directly imported only" and verify transitive libraries disappear from the graph.

### ECM-005 Creating and opening projects `[later]`
**Shall:** Seized Schematic shall create projects through a wizard or editor and open them in a dedicated project perspective.
**Details:**
- Created via context menu of the project catalog (New > Project) or toolbar symbol; wizard asks for name and libraries to import; alternative: project editor with three pages, default page Attributes holding the unique project name (applied on save), plus imported libraries.
- Name must be unique and respect the name rule.
- A project can be opened in the project perspective, e.g. in a new window, via its context menu.
**Acceptance:** Creating a second project with an existing name is rejected.

### ECM-006 Import wizard for tabular and structured files `[later]`
**Shall:** Seized Schematic shall import projects, libraries/components and parameter values from Excel (xls, xlsx, xlsm), CSV, IMX and XML files through a wizard and equivalent commands.
**Details:**
- The wizard can add new libraries, components and projects, and set parameter values; separate commands exist for forceful model-file import, CSV, Excel, IMX, IMX with template, project-change file, library and XML import.
- Needed inputs depend on format: a scheme file (transformation) and optionally a template file. Scheme file choices: customer-supplied file, built-in key/value scheme, built-in parameter-value scheme. A template may contain the components and values every project shares while the imported file adds project-specific ones.
- Wizard fields: source file name; scheme (dropdown; if "customer scheme" a scheme file name is required); template file name; checkbox "create new project" with new project name; if unchecked, an existing project must be selected as target.
- Name collision for a new project: an index is appended (Project, Project2, Project3 ...). The source help also claims same-named projects are replaced; implement the indexing behavior and require explicit confirmation for any overwrite.
**UI:** Two-step wizard (select import type under Project > Import; then the file page).
**Acceptance:** Import an Excel file with the key/value scheme into a new project named "P" twice; second import yields project "P2".

### ECM-007 Built-in key/value and parameter schemes for CSV/Excel `[later]`
**Shall:** Seized Schematic shall ship two built-in transformation schemes for two-column CSV/Excel files.
**Details:**
- Both first convert the file into a neutral table form (rows of numbered columns; for Excel additionally a sheet level, default sheet name "Table1"). Missing cells become empty strings. CSV separator is semicolon; a row such as "GripperC;;" yields an empty second column.
- Key/value scheme: all rows are stored as a map (key = first column, value = second, both strings) into the project parameter named for the map; parameter must already exist.
- Parameter scheme: first column is parameter name, second the value; the existing project parameter of that name receives the value as a string formula (e.g. `='1'`, empty -> `=''`); no parameter is created, it must already exist in the project.
**Acceptance:** Import "GripperA;1" with the parameter scheme: parameter GripperA gets value formula `='1'` of type String.

### ECM-008 Architecture and mechatronic components `[later]`
**Shall:** Seized Schematic shall let developers create abstract architecture components and concrete mechatronic components with level configuration.
**Details:**
- Architecture component: abstract component with functional construction hierarchy. Created from library/unit context menu (New > Mechatronic component, or generic New > Object choosing a discipline-component type). Fields: name, optional image, super class (changeable), Abstract checkbox, comment; "Level configuration" page: Top-level element checkbox and a list of permitted subordinate components chosen with a finder.
- Mechatronic component: same fields; may be created directly or derived from an architecture/other mechatronic component (context menu New > Mechatronic > <name>), inheriting image, level configuration and all attributes so they need not be re-entered. Derived creation asks for name, abstract flag and comment only.
- Name unique within a unit; invalid name highlighted red; creation upon save.
**Acceptance:** Derive a component from an architecture component and verify it inherits the level configuration.

### ECM-009 Discipline components and model-from-resources import `[later]`
**Shall:** Seized Schematic shall create discipline components individually or in bulk from resource files.
**Details:**
- Concrete discipline components reference a resource; abstract ones have none and act as super classes whose parameters, methods etc. are inherited by derived ones.
- Individual creation: New > <discipline> > component; "Import..." chooses a resource and pre-fills the name from it; optional comment (for a schematic macro with a description, the description is written into a marked area of the comment); saved on editor save. Abstract creation: name, optional image, optional different super class, Abstract option, comment.
- Bulk creation ("create model from resources") on a library/unit: choose source folder; next page lists all resources below it with columns Path, Unit (target unit), Name, Class, Existing (yes/no whether a component already exists). Finish creates components named after resources, reproducing the folder structure as units. A "for selection only" option restricts to chosen rows. A "search and replace selection" area lets the user change the class for selected rows via a Class field and a Change button before finishing.
- Condition for bulk mapping: resource names and their folder layout correspond to the intended component names and units.
**UI:** Wizard with source field + browse, table above, option "for selection only", class change area.
**Acceptance:** Point the wizard at a folder with 5 macro files in 2 subfolders and verify 5 components in 2 units.

### ECM-010 Resource management: external, internal, synchronize, edit `[later]`
**Shall:** Seized Schematic shall manage discipline resources as external paths or internalized content, keep component data synchronized with changed resources and allow editing resources in place.
**Details:**
- Resource path validation: invalid path = error inside editors, warning elsewhere (e.g. model import).
- Internalization allows versioning of resources together with components; consistent versioning requires that all external resources are internalized.
- Transitions: external -> internal (internalize), internal -> external (externalize), import of a new resource for an existing component, export of resource to file system (both states). Abstract components have no resource.
- Library-view action "internalize external resources" works on a whole library or selected items; "externalize internal resources" (file menu) exports resources of selected components, a unit or a library into the discipline's resource folder and links the components to them.
- Storage location shown on the Attributes page.
- Synchronization: when the resource changed externally (e.g. new parameter), a "synchronize" action on library/unit/component (external) or "update and synchronize" (internal: first replaces internal copy from the external file, then synchronizes) opens a synchronization view listing changed components; opening one shows a comparison of parameters before/after: unchanged greyed, removed struck-through, added normal; for schematic macros the macro description before/after; saving applies. For schematic components the view shows the absolute name, which can be copied to locate the component in the catalog.
- Edit-resource action on a component opens the resource in the editor associated to its file type; when done and the interface changed, the synchronization view opens automatically. File-type to editor mapping is configurable (content types and file associations); internal editors preferred; using a non-template internal editor skips synchronization with an error notice; external editors are launched via the operating system's association only (as a child process so completion can be detected).
**Acceptance:** Add a parameter to an external macro, run synchronize, verify the new parameter shows as added and is applied on save.

### ECM-011 Placeholders, extension points and nesting `[later]`
**Shall:** Seized Schematic shall support placeholders, extension points and pre-installed (nested) components in mechatronic components.
**Details:**
- Level configuration predefines hierarchies; placeholders mark positions where the engineer may insert components.
- Creating a placeholder in the Components area of a component: choose "placeholder" object, optional name, Type (type of components that may be inserted), Multiplicity, Disabled (formula to deactivate under conditions).
- Nesting: closed units made of a component with further components pre-installed; the Components area offers add component/placeholder/extension point, duplicate selected installed component, replace selected installed component with another. Instantiating the outer component creates the whole nested structure (e.g. an Axis containing cylinder, valve and four positions). Disablers deactivate installed components depending on project type.
**Acceptance:** Instantiate a component with 6 installed children and verify all 6 appear in the project structure.

### ECM-012 Parameter definition, types and values `[later]`
**Shall:** Seized Schematic shall provide typed parameters defined once per library and attached to components with default values, validity checks and selection lists.
**Details:**
- Created via New > Parameter in library/unit; fields: name, type (typed or chosen via picker), comment.
- A value that does not conform to the parameter type turns the result field red and logs a message.
- Default value: fixed value or formula in the Value field on the Formula page. Validity check: a boolean formula (e.g. between 50 and 100 exclusive) plus a Warning text; failing values turn the result yellow and log the warning text. Conditions are evaluated only if the "observe conditions when checking formula results" setting is on.
- Selection values: table on the Formula page with one row per allowed value; clipboard shortcuts are unavailable there (context menu only).
- Parameter insertion into components: Parameters page of a component, via parameter finder or drag and drop.
- Parameter attributes on components: see data model. Library-level Value acts as the default for projects; project-level Value overrides it; formulas allowed in Value; the Result column shows the computed value.
- A discipline resource may contain placeholders (e.g. a project-ID token) that are replaced by a parameter value at generation.
**Acceptance:** Define a validity formula `value > 50 and value < 100` and verify 120 yields a yellow result and a log entry.

### ECM-013 Parameter type catalogue (core types) `[later]`
**Shall:** Seized Schematic shall support the following general data types for parameters.
**Details:**
- Collections: Bag (unordered, duplicates allowed), List (ordered, duplicates allowed, nestable), Set (unordered, unique), Map (unique keys), OrderedMap (keys ordered by insertion), BidiMap (bi-directional lookup, each value at most once).
- Scalars: Boolean (true/false), Integer (32-bit signed), Double (64-bit float), String.
- Modularization: Socket (named reference point which plugs attach to; multiple plugs per socket allowed; a plug attaches to one socket; sockets also serve as positional reference points on a schematic page; written in page text as a token of the form socket:name) and Plug (parameter on a discipline component or macro linking it to a socket by equal parameter value; token form plug:name).
- Literal syntax in formulas uses "=" prefix, e.g. `=List{1,2}`, `=Map{Pair{'k','v'}}`, `=Set{...}`, `=Bag{...}`.
**Acceptance:** A Set literal with duplicates keeps one instance; a List keeps both.

### ECM-014 3D-layout parameter types `[later]`
**Shall:** Seized Schematic shall provide parameter types that drive 3D panel layout generation.
**Details:**
- Dimension (list) and DimensionMap: meaning depends on component class: enclosure, enclosure part, mounting panel, free mounting panel, plane: height, width, depth; area: height, width, angle; busbar, mounting rail, wire duct: length, angle; cutout, device: angle. Map keys: height, width, depth, angle, length.
- PartNumber (catalog part number), ArticleVariant (variant name must match parts database), DrillingPatternVariant (name must match the part definition's drilling pattern), DeviceTag (must be given fully for 3D parts; not assembled from structure identifiers), Id (identifies a mounting surface), BusBarId.
- Coordinate (list x,y) and CoordinateMap (map x,y).
- Macro3D: directly places a 3D macro instead of a catalog part; macro-variant string parameter (parameter name registered in the model variables for the macro-variant name).
- Mate (list: source mate, destination mate, distance), MateMap (src, dest, dx, dy, dz, angle) and MateMarker (names a placement target object).
- Property map: component property number -> text; description maps for layout space and enclosure; supplementary-field/indexed-property map where the value is either an ordered list (must start at 1, empty entries explicit) or a key/value map by index; indexed properties are allowed only on busbar system, cutout, device, enclosure, enclosure part, layout space, mounting rail, wire duct.
- Grid (list placing a part on a named mounting grid cell).
- SupplementaryMap for extra placement information: busbar holders (count, start offset, end offset) and area type (1 = placement-barred area, 2 = drilling-barred area).
**Acceptance:** A DimensionMap on a mounting rail with keys length and angle sets rail size and rotation.

### ECM-015 PLC data types `[later]`
**Shall:** Seized Schematic shall support a set of PLC-oriented parameter types.
**Details:**
- Bit/bytes/words: BOOL, BYTE, WORD, DWORD, LWORD (hex/dual notations), SINT, INT, DINT, USINT, UINT, UDINT, ULINT, REAL, LREAL, CHAR, STRING (max 254 chars), POINTER, ANY pointer.
- Time and date: DATE (1990-01-01..2168-12-31), TIME (ms steps, +-24d20h31m23s648ms), TIME_OF_DAY/TOD (ms steps, to 23:59:59.999), DT/DATE_AND_TIME (1990..2089), S5TIME (10 ms steps up to 2h46m30s), COUNTER (16-bit, 0..999 BCD-style), TIMER.
- I/O address types: input bit, byte, word, double word; output bit, byte, word, double word with the usual unsigned/signed ranges (byte 0..255, word 0..65535 or -32768..32767, double word 32-bit).
- Data-block declaration types: as data block, as function block, as function, as system data block.
**Acceptance:** A USINT value of 300 is rejected as out of range.

### ECM-016 Parameterizing library, project and discipline components and formulas `[later]`
**Shall:** Seized Schematic shall allow parameter values to be set as fixed values or formulas at library and project levels and support developing formulas interactively.
**Details:**
- Parameters describe component properties (power, speed, option available, device tag, PLC address ...), implement variants, and keep meaning identical across components.
- A project component inherits library values into its Default field; the project-specific Value overrides; result shown.
- Formula development: edit in the Value cell, a formula-editor view or a modal formula editor, with syntax highlighting, content assist, matching-bracket highlight for ( ), [ ], { }; modal editor additionally supports search/replace; undo/redo.
- Promotion of working formulas: from project component to library component ("move formula to library component"); from a pre-installed library component to its superordinate library component, leaving an interface formula (typically a reference to the enclosing component's parameter) behind; from a pre-installed project component to the installed library component.
- The project-component parameter editor must be saved for changes to take effect. An optional start/stop toggle for formula recalculation can be enabled by a runtime option; when stopped, editing a formula does not recalculate dependent parameters and previous results are reused.
**Acceptance:** Move a project formula to the library and verify the project value becomes empty/default-derived.

### ECM-017 Inserting and deleting mechatronic components in projects `[later]`
**Shall:** Seized Schematic shall insert components into projects by drag and drop, a component-selector view or context menus, and delete them from projects or libraries.
**Details:**
- Drag and drop from the library onto the project, the mechatronic root or a placeholder. Selection formulas of placeholders/extension points are not evaluated during drag and drop (they are for selection dialogs), but extension points in the dropped component are evaluated.
- Component selector view: lists all components derived from a chosen abstract library component, with its parameter values as columns; a filter row (one value per column); drag from the list to project explorer or a form UI.
- Context menu: on an empty project, Add > Mechatronic lists permissible levels (e.g. station level); then a finder allows multi-selection. With an existing structure the mechatronic root's context menu has Add.
- Delete in project: context menu; all sub-elements are deleted; multi-object deletion asks per object for confirmation.
- Delete in library: deletes the library component and all project components of that type; asks per object.
**Acceptance:** Delete a library component used in two projects; both instances disappear.

### ECM-018 Generating project documents and discipline structures `[later]`
**Shall:** Seized Schematic shall generate project documents by assembling discipline components per configuration and shall allow isolating a discipline's structure.
**Details:**
- Generators are system-specific; actions for schematic, I/O, PLC and text disciplines are in their own areas.
- Output location: `<workspace>/<project name>/<discipline name>/<generated data>`. For a web-server deployment an extra folder named by the session ID (web session + internal session) sits between project and discipline, so concurrent users do not collide. Obsolete files should be cleaned before regenerating.
- Linking: a discipline component can be assigned to a mechatronic component (done on the library component, by drag and drop) so each instance contributes its own part, e.g. every station gets its own components list. Configuration of discipline components resembles mechatronic ones (e.g. document body plus chapters and fragments; a heading parameter given a fixed or computed value is passed to the document).
- Structure generator (from the mechatronic root's context menu): collects the discipline components scattered across the mechatronic configuration into one discipline structure shown at the bottom of the project catalog; this structure feeds the actual document. Bi-directional navigation (go to mechatronic / go to discipline structure).
- A project with discipline components can be built by drag and drop (e.g. a BOM discipline).
**Acceptance:** Generate a text parts list for a project with 3 stations; each station contributes its section and the output file lands in the discipline folder.

### ECM-019 Navigation and search in the model `[later]`
**Shall:** Seized Schematic shall provide hyperlink-like navigation and a family of searches over the model.
**Details:**
- Navigation: modifier-click on an object follows: project component -> library component; used parameter -> parameter definition; object in formula result -> object definition (a collection result opens all).
- Searches: text, failed-formula-results, formula, disabler, file, unused objects. Text search can start globally (toolbar, menu, hotkey) or from a selection in the explorer (scope: whole workspace vs selected objects), limited to object types (parameters, interfaces, mechatronic components, discipline components, any combination), and result categories.
- Failed formula search: scope workspace or selection; may be limited to parameters, disablers, extension points.
- Formula search: finds formulas containing text; result also shows the declaring parameter and component; offers search/replace with the usual options on found formulas.
- Disabler search: formulas in disabler conditions only.
- Unused objects search: finds parameters, interfaces, mechatronic components and discipline components that can never be installed from top-level components, pre-installed components and extension points. Projects and instances are ignored; if a component is installable its super types, parameters and implemented interfaces count as installable too. Search starts from top-level mechatronic components. Objects that only use each other are unused. Excluded: objects with class methods not defined in system libraries; abstract components with no own/inherited methods, no used subtypes and not used as an extension-point type limit. The model is validated first and the search aborts on validation errors (missing-resource warnings do not abort). Cancelable, but no partial result. Result columns: name, absolute name, installed (yes/no for parameters), comment.
- Result list behavior (all searches): table; double-click or Open opens the object; Delete key / "remove selected match" deletes the object from the model and list; "remove all matches" deletes all.
**Acceptance:** Run unused-objects search on a model with one unreachable parameter; it is listed with Installed = No.

### ECM-020 Model maintenance actions `[later]`
**Shall:** Seized Schematic shall provide maintenance actions that normalize model data.
**Details:**
- Set mechatronic root names to the current language's word for "Mechatronic" (all projects).
- Set project library names to the current locale.
- Maintain copy sources: a class copy remembers its original by a move-resistant reference; this action refreshes those references and drops notes to invalid classes.
- Maintain absolute type names in formulas: updates absolute component names that formulas use (rmos, mos, type, ref ...) which are normally robust against moves but can break after delete/recreate-with-same-name; recommended before any model export.
- Convert object names to file-system-compliant ones across the whole model.
- Check native method contributions: verifies the plug-in implementing each native method is loaded.
**Acceptance:** Run "convert names" on an object named `a:b` and verify the new name is name-rule compliant.

### ECM-021 Relation analysis and formula inspector `[later]`
**Shall:** Seized Schematic shall show relations of components/parameters and let users inspect formula evaluation.
**Details:**
- Analysis relations: containment (component of), extension (extended by / extended), implementation (implemented by / implements), copy and original, super class and sub class, type-for-placeholder, parameter-of, used-for, and caller. Shown as a tree in an analysis view, each relation with its own symbol; opened from context menu "show in analysis" or user key binding.
- Formula inspector (context menu on a formula result): tree table with columns Expression, Result, Execution time, Calculation time; expand all, expand only the error path; maximum expandable depth configurable.
**Acceptance:** Inspect a formula with an error; "expand error path" opens exactly the failing branch.

### ECM-022 Message log and project data check `[later]`
**Shall:** Seized Schematic shall log user actions and messages hierarchically and provide a project data check.
**Details:**
- Message log: every user action and resulting messages are recorded hierarchically (actions with sub-actions); unread items bold; severity decorators; message/description column; status line shows the offending object; clicking navigates to it; toolbar: expand/collapse, mark all read/unread, filters Error/Warning/Info/Other.
- Settings: number of retained activities (oldest dropped first when exceeded) and retention time in hours (empty/null = unlimited); time-based pruning only happens when new messages arrive.
- Project data check (Project data > Check project data): checks that set selection values are actually possible ones. Scope: workspace or selected object; restrict to parameters, disablers, extension points; option "check for constraint violation" finds values outside value limits. Disabled objects are skipped; formula cache is on during the check (memory-hungry, may need a higher memory limit). Results table behaves like other searches.
**Acceptance:** Set the log retention to 100 actions; after 101 actions the oldest is gone.

### ECM-023 Disablers `[later]`
**Shall:** Seized Schematic shall support disabling installed mechatronic and discipline components via formulas.
**Details:**
- Maximum-configuration template approach: components not needed are disabled (not deleted) by a boolean disabler formula on each installed component, typically driven by option parameters.
- Disabled components stay in the model but are excluded from formula evaluation (e.g. from collection queries over components), which costs performance on large models; consider extension points instead.
- A model variable switches all disabler formulas from negative logic (true disables) to positive logic (true enables).
- A static (explicit-update) mode exists in which disabled instances are only removed/re-instantiated on explicit update.
**Acceptance:** A feeder with an optional inspection unit and option=false produces a structure without the unit.

### ECM-024 Extension points, multiplicity, selection formulas `[later]`
**Shall:** Seized Schematic shall support variant management via extension points filled from separate variant libraries.
**Details:**
- Instead of one base library containing all variants, each variant lives in its own library and is attached to the base through interfaces at extension points; usable on mechatronic and discipline components; a disabler may also apply. Extension-point properties are defined on the class. Created as placeholder with the extension-point attribute; behave like placeholders in a project; multiplicity is validated on model validation, not at instantiation; recursion is not checked.
- Actions "update extensions" (remove invalid, add new valid, keep rest) and "remove extensions" (remove all placed components), each scopable to whole structure, below a component, or a single extension point; never automatic; also available as commands.
- Library restructuring recipe: keep libraries without projects; define one interface per variant position; delete fixed variants (note classes) and rebuild as extension points; reverse the import direction (variant libraries import the base); set the interfaces on the noted classes.
- Interface view of the editor lists implemented and extended interfaces with a Declared in column, own interfaces before inherited ones.
- Multiplicity: `start..end` or `*`; e.g. 0..4, 2..2, `*`.
- Selection formula (placeholders/extension points): decides which library components get instantiated at project creation/update; result boolean (true: each candidate once/kept; false: none/deleted) or integer (count per matching type, per derived type if the type is generic). If the count exceeds multiplicity: manual update refuses with an error; automatic update during project creation instantiates anyway (validate afterwards). Evaluated in the context of the candidate instance (its parameters and the enclosing component are visible; its own children are not). With formula cache on, expressions used must not depend on objects placed at extension points (else repeat update or switch cache off). Non-boolean results or errors: candidates are instantiated and the result is shown on the parameter page for analysis; an undeterminable result behaves like no formula. A model variable sets the candidate-count threshold above which a performance warning is issued.
**Acceptance:** Selection formula `mc.$X.name.startsWith('A')` instantiates only candidates for which it is true.

### ECM-025 Data sources `[later]`
**Shall:** Seized Schematic shall provide data-source objects giving formulas access to CSV and relational data.
**Details:**
- Base data source specializes into CSV source and relational source; relational splits into generic database and a specific office-database file source. The data-source system library must be imported.
- CSV source: first non-comment line is the column header; configurable separator, line-comment character and file encoding (including Unicode); intended for small data.
- Database source: connection via connection URL (driver-specific string), separate user and password fields (password stored encrypted, never visible); credentials embedded in the URL appear in clear text in logs and must be discouraged. Option to convert column types to Integer, Double, Boolean (default: all results are strings); success depends on driver type mapping (e.g. a boolean column reported as character will not convert).
- URL forms: SQL Server (new driver: server, port, database name; user/password in fields; integrated Windows sign-in option; encrypted by default with TLS 1.2, option to disable encryption; legacy driver: TLS 1.0/1.1 only, supports instance names and NTLMv2), in-memory/server Java DB, Oracle thin, PostgreSQL. Instance of SQL Express requires TCP/IP enabled, browser service running, mixed authentication. URL without credentials needs no trailing semicolon. Unicode only with native drivers. Entries for URL, default table, user and password can be overridden by startup arguments.
- Identifier case rules per database: HSQL-style stores upper case unless quoted (user and password must be upper case; column names in results are case-sensitive as stored); Oracle upper-cases unquoted identifiers (access columns upper case) or is case-sensitive if quoted; SQL Server/Access case-insensitive, result columns spelled as in the statement (as stored for `*`); PostgreSQL lower-cases unquoted identifiers, quoting needed for mixed case, result names as in table definition. Recommendation: use upper-case-only identifiers, or always quote, when portability is wanted; if only Microsoft products are in play nothing special is needed.
- Office-database source: behaves like the HSQL-style database; the office suite quick-starter must be closed while editing (prompt, can be disabled in settings).
**Acceptance:** Query a mixed-case table on a PostgreSQL source without quotes fails; with quotes succeeds.

### ECM-026 Data sources as managed resources and connection pool `[later]`
**Shall:** Seized Schematic shall manage file-based data sources like discipline resources and pool database connections.
**Details:**
- All data sources except URL-based database sources are managed like a discipline: editable with registered editors, internalizable, editable via edit-resource (open connections auto-closed), default resource folder in settings.
- Connection pool settings (default): initial size 1; minimum 0; maximum 3; growth increment 2; max idle time 300 s; max connection age 28800 s (0 disables age limit); retry attempts 5 (0 = retry forever); pause between attempts 1000 ms. Initial should lie between minimum and maximum.
**Acceptance:** With maximum 3 and four concurrent queries, the fourth waits or triggers growth per the increment rule.

### ECM-027 Media sources: images, image registers and extensions `[later]`
**Shall:** Seized Schematic shall allow images to be internalized in the model and referenced through image objects and image registers.
**Details:**
- Supported formats: JPG, GIF (not animated), PNG, BMP, ICO. Resource folder configurable (relative to installation or a global resource path variable, or absolute). Model variable decides whether new images are internalized immediately (default no). Images can be mass-imported like other resources.
- Image object: wraps an image; Attributes page with import and resource path; internalize/externalize buttons; Preview page. Formula methods: image, and disabledImage (grayscale rendition for inactive look; source unchanged).
- Image register: table mapping component classes to an image object for the library component and optionally another for the project component (default: same). Lookup with a key object: find assignment for the key's class (or the key if it is a class), else walk up super types, else null. If key is class-level use library image; if instance-level use the project-component image if defined else library image.
- Register extension: additional assignment table extending a register; searched before the register so it can override; requests always go to the register which discovers extensions automatically. Only extensions in libraries visible from the key object are considered; a two-parameter form (context object, key object) lets callers supply a context when the key lives in a lower-level library. Several eligible extensions: import order of the context library/project decides; two extensions in the same library with conflicting entries -> arbitrary choice with no validation error.
- UI: New > Media sources > Image / Image register / Image register extension; assignment page chooses object type, library image and project image; extension selects the register to extend.
**Acceptance:** An extension overrides the register image for class X; querying with a key of class X returns the extension's image.

### ECM-028 Interfaces, methods, commands and actions `[later]`
**Shall:** Seized Schematic shall provide interfaces, methods, commands and UI-bound actions as model objects.
**Details:**
- Interfaces specify a set of parameters independent of implementation; multiple interface implementation and interface inheritance; used for classification queries (all components having parameters A and B), faster component queries limited by interface (and index), marker interfaces e.g. for fieldbus controller/coupler/terminal detection. Name starts with capital I.
- Methods: name, arguments (e.g. list of selected objects), return type optional; implementation by script, native plug-in code (typed, remotely debuggable), or a sequence.
- Commands: objects with exactly one execute method; atomic operations (enable/disable formula cache, save) composed into sequences; fine granularity allows reuse of caches.
- Action: connects UI to logic. Selection action attributes: image (menu and optionally project-explorer toolbar), selected object type (where shown), visible in library / in projects, number of selected objects (e.g. 1, 1..2, 3..6, +), popup path (slash separated), displayed name, occurs in project toolbar (needs reopening the view). Executing a menu entry with Ctrl navigates to its action definition.
- Sequence selection action: table of commands executed in order (compiled into a script); connections to commands are navigable; an abort-on-error command stops subsequent ones.
- Roots: discipline root and mechatronic root are model objects created automatically for new projects/structures and can host actions.
**Acceptance:** Define a sequence action with 3 commands where the 2nd fails; the 3rd does not run after an abort-on-error command.

### ECM-029 Built-in commands `[later]`
**Shall:** Seized Schematic shall provide the following base commands.
**Details:**
- Abort-if-error; clear all parameter values of mechatronic structure (restoring library values/formulas); export model file of selected assemblies; new project; open object by absolute or relative name; remove extensions; save changes; start/stop formula cache (cache stores results for speed; must be stopped when data used by formulas changed, e.g. between generating a schematic structure and wiring because page numbering depends on it); update extensions; update static disablers (only for projects using explicit variant update, setting in preferences and project).
**Acceptance:** Start cache, change a parameter, stop cache, re-evaluate: new value shown.

### ECM-030 Model exchange files and import modes `[later]`
**Shall:** Seized Schematic shall export assemblies to a model exchange file and import them with three modes.
**Details:**
- Export via wizard (File > Export > model data) or command: file name/browse, select libraries/projects (checked = selected, square = dependency auto-included).
- Import via wizard (File > Import > model data): choose file, select assemblies, choose mode:
  - Add: new assemblies are added; nothing overwritten or deleted.
  - Overwrite: same-name assemblies are replaced; objects absent from the incoming ones are deleted (can restore a saved state).
  - Add/overwrite (three-way merge): compares incoming, current and a common back-end (shared origin); a common back-end must be chosen. New classes from the other side are added; classes deleted by the other side are deleted; classes deleted locally stay deleted; classes changed on both sides require a decision.
- The synchronize view shows incoming changes: plus (component missing locally, will be added), minus (extra locally, will be removed), red double arrow (needs user decision); when nothing needs decisions the changes can be applied. The console logs absolute names of added, deleted and modified components and parameters.
- Behavior examples: Adding GripperB removal vs Overwriting vs Merge outcomes (merge recognizes via the base which side added/deleted; add/overwrite alone cannot distinguish and needs coordination); concurrent comment edits produce a value conflict in Add and Merge modes but a plain replace in Overwrite; delete-class-with-existing-instance produces a relational conflict (cannot delete class while an instance exists); same-name-different-type produces a relational conflict. Conflicts on attributes should be solved before class-level conflicts. Deleted classes: the class goes during the merge, instances go after the project is regenerated; reconsider deletion if other instances exist (keep class, or delete and recreate before re-running).
- Synchronize again: if a conflict must be solved in the workspace, abort, fix, re-export the file under the same name/folder, then "synchronize with last configuration" re-runs the import without the wizard.
- Strategies: system strategy "select value" applies to value conflicts, with radio choice source file / internal model / merge manually, and a "use as global strategy" checkbox for all conflicts of that kind; manual strategy applies to one conflict: edit the merged value in the internal-model column and save; relational conflicts need manual resolution, with a link jumping to the offending component in the internal model. Choose system strategies first to reduce the list.
**UI:** Export wizard, import wizard (file, assembly tree, mode radio, common back-end), synchronize view with change symbols, conflict detail with strategy radio buttons.
**Acceptance:** Two users change the same comment differently; merge-mode import raises a conflict resolvable by choosing either value.

### ECM-031 Shared common model (publish, fetch, discard) `[later]`
**Shall:** Seized Schematic shall support collaborative development through a shared common model.
**Details:**
- The common model is a model exchange file accessible to all developers.
- Publish (file menu): dialog with change comment; adds an entry to the history view.
- Fetch and apply changes: retrieve others' publications and merge into the working model; non-conflicting changes apply silently; conflicts open the synchronize view.
- Discard local changes: dialog "unpublished changes" with Discard; reverts to the state of the last fetch. Developers should fetch before changing.
**Acceptance:** Publish with a comment and verify it appears in the history; fetch from another working copy.

### ECM-032 Project-change files `[later]`
**Shall:** Seized Schematic shall export a project's instances and parameter values to a semicolon-separated project-change file and re-import it.
**Details:**
- Export: from File > Export or the project context menu; fields: file name, project selection, checkbox "including extension points". Checked: components on extension points are exported and extension points are not updated on import (smaller file when empty, explicit update needed). Unchecked: extension-point components not exported; extension points are updated at import and components already placed cannot be removed via import.
- Parameter values are written without annotations. Because it is plain CSV it can be edited (e.g. in a spreadsheet) to configure a new machine by import alone.
- Import: File > Import > Project > configuration result. Either into the existing project of the same name or into a new project (option "create project" + name). If the file contains several projects, importing into a new project is not possible.
- Renaming library components after an export causes import conflicts; fix by editing the file manually or by update plug-ins.
**Acceptance:** Export, edit a value in the CSV, import into a new project; the value is reflected.

### ECM-033 Project-change file updating via plug-ins `[later]`
**Shall:** Seized Schematic shall allow archived project-change files to be migrated to newer modular-system versions by version-targeted update plug-ins.
**Details:**
- Modular systems carry a version string parameter of form `<optional text>V<number>.<number>`; its path is configured by a startup setting. The update also considers the model file name.
- An update plug-in declares: target version, optional name, optional description, optional model ID (restrict to one model; empty = all).
- Plug-in operations (API): replace part of absolute paths of project components; replace exact absolute path; replace class path (returns whether replaced); replace placeholder path (returns whether replaced); add/delete library import for a project; rename a project component (project, old path, class path, new name); add component (parent path, class path, placeholder path, name, placed-on-extension flag); delete component (parent path, class path, name, delete-parameters flag, delete-all-instances flag; returns whether any deleted); add/delete/update parameter by absolute path; delete a list of parameters under a prefix (null prefix = by name only); delete all parameters of a component; get a parameter value; add a 1D graph document (parent, document-definition class, name, content) or 3D graph document (parent, name, content). Empty/null path arguments raise an exception.
- Plug-ins are deployed by copying into the installation's drop-in folder.
**Acceptance:** A plug-in renaming class C to B lets an old file import without conflict.

### ECM-034 Authorization `[later]`
**Shall:** Seized Schematic shall provide role-based user management for the configurator.
**Details:**
- Predefined roles: Administrator (all rights), Developer (create/manage libraries and projects), Configurator/project planner (projects only). A predefined Administrator user always has all rights; additional users get one or more roles.
- Rules are permissions or prohibitions on object sets, e.g. may edit projects whose names start with 230; may not edit those starting with 240.
- Administrator should set a password; authorization is active once another user exists, then a login panel appears at start. Authorization data lives in the model exchange file but is ignored by synchronization; it is imported on first load into a relational database.
**Acceptance:** With a second user created, the login panel shows at startup.

### ECM-035 Text module: concept, level configuration and output types `[later]`
**Shall:** Seized Schematic shall provide a text module for generating arbitrary text-based documents (folders, template files, plain files and fragments) from discipline components, with parameter placeholders replaced by calculated values.
**Details:**
- A text discipline is defined entirely as model objects in a library (a configuration object, a root, a top-level component, a parser configuration, commands and actions) instead of a special configuration view; the library must import the text-discipline system library.
- Discipline structures are hierarchical; a level configuration is needed per text discipline just like the mechatronic one (for HTML: body, tables, rows, cells). The level editor creates the top-level component and lets the developer declare permissible sub-levels on a sub-level page.
- Level components may already carry resources and parameters and can be used directly as modular-system components. To prevent direct use (instantiation), set Abstract.
- Each text component declares one output type: folder, file, template file or fragment. Files and template files are created inside the top-level folders; the names of those folders and template files equal the discipline names, computable through the model variable naming the parameter used for names in discipline structures. A "file" output is passed through unchanged except that its name may be given by a formula (extension retained).
- The earlier option "one document per component vs one per configuration" is obsolete and replaced by combinations of output types.
**Acceptance:** Define folder -> template file -> fragment levels and generate; the output tree has one folder with one file in which fragments are expanded.

### ECM-036 Parameter sequences and parser configuration (text) `[later]`
**Shall:** Seized Schematic shall recognize parameter sequences in text resources and create/assign parameters from them according to a per-discipline parser configuration.
**Details:**
- Sequence form: start token, optional type, type/name separator, parameter name, assignment token, default value, comment token, comment, end token. Default tokens: start `#{`, type-name separator `:`, assignment `=`, comment start `//`, end `}`. Example shape: `#{String:Location='St01Insert'//InstallationSite}`.
- Type, default and comment are individually optional and only evaluated when the parameter does not yet exist at read time; missing parts default to type String, empty default, empty comment.
- On assigning or editing and then saving a resource, its content is parsed; missing parameters are created (in the discipline's parameter unit) and every named parameter (new or existing) is assigned to the document or fragment being read.
- Parser configuration object (named after the discipline): image/icon field and token fields for start, type-name separator, assignment, comment identifier, end.
**Acceptance:** Resource containing `#{Integer:N=3}` creates an Integer parameter N with default 3 assigned to that component.

### ECM-037 Creating and configuring a text discipline `[later]`
**Shall:** Seized Schematic shall create a complete set of configuration objects when a new text discipline is added and expose its central settings.
**Details:**
- Creation (New > text discipline) with a discipline name generates named objects: structure-generation command, code-generation command, open-in-editor commands (internal editor and operating system default), discipline configuration, component (top level), root, parser configuration, and three actions (generate structure; generate code; generate structure + code + open in one step). Actions are suggestions and editable.
- Discipline configuration page fields: discipline root reference; top-level discipline component reference (all discipline components derive from it); parameter unit (where parameters are auto-created); resource storage location (folder of external resources); parser configuration reference; structure generator mode (plug/socket by name or by parameter only: when "names do not define sockets" is selected only socket-typed parameters act as sockets); code generator mode (all resource contents in a single file vs. one file per resource, e.g. multi-page documentation with hyperlinks); display name used in popup menus; whether new resources are stored internally; icon of the root and displayed root name editable; commands list the disciplines they apply to.
- Hyperlinks in generated documentation navigate to referenced components.
**Acceptance:** Create discipline "Report" and verify all listed objects exist with the name embedded.

### ECM-038 Text discipline commands and actions `[later]`
**Shall:** Seized Schematic shall provide generic text-discipline commands for generating files and opening components.
**Details:**
- Generate text files (viewable in the file navigator); open a text component with the internal editor; open with the operating-system editor. Triggered from context-menu actions.
**Acceptance:** Run "generate code" and see the files in the workspace folder.

### ECM-039 Schematic module: prerequisites and object classes `[later]`
**Shall:** Seized Schematic shall provide a schematic module whose discipline components generate schematic fragments (page macros and window macros) and a full schematic project.
**Details:**
- A schematic system library supplies basic classes and methods and must be imported; optionally a UI helper library supplies ready-made commands for structure and schematic generation.
- Four super classes define a schematic project: Schematic (wiring diagram; resource: basic project template containing all project properties and master data such as symbol libraries, plot frames, forms, but no graphics), Chapter (no resource; pure structuring, usually unnecessary), Page (resource: page macro), Fragment (resource: symbol or window macro).
- Structure identifiers (e.g. function, location designations) place pages and objects in the structure; the model variables map each structure identifier to a parameter name that Schematic and Page objects must declare; parameter values decide the classification.
- A Schematic or Page or Fragment can be saved only with a resource assigned or marked Abstract. Abstract objects define classification levels from which derived objects inherit properties and formulas.
- Best practice: wrap schematic discipline components inside own mechatronic components so values are computed at mechatronic level (before the discipline structure exists) and formulas survive resource synchronization; the discipline component takes values via `mc.$<param>` formulas; an "add interface parameters" action creates these for all selected parameters.
- Direct instantiation of schematic objects into a project (Add > schematic via finder creating the discipline root plus a schematic instance; pages/fragments via context menu or drag and drop) is supported for tests/learning; the recommended route is via mechatronic components with automatic structure derivation.
- Deleting from a project removes all structurally subordinate objects after confirmation; deleting from a library removes the library object and all project instances after confirmation.
**Acceptance:** Saving a Page without resource and without Abstract is rejected.

### ECM-040 Schematic resources: project template, pages, fragments, chapters `[later]`
**Shall:** Seized Schematic shall attach project templates, page macros and window macros as resources and import their parameter interfaces.
**Details:**
- Schematic: resource is a project template (or a saved project); the file is used when the whole schematic or one page is opened from the configurator and carries master data and settings. Name defaults to the resource file name (editable, unique in the unit). Parameters corresponding to structure identifiers must be added.
- Page: resource is a window macro (page macro type also usable but without variant support). Page properties (other than structure identifiers and page names) can be calculated if held in a placeholder object inside that macro. Complete schematics can be built from one schematic and any number of pages without fragments; variants are different pages enabled/disabled with disablers.
- Chapter: no resource; creates a structure level inside the schematic into which pages are sorted and numbered by rule (e.g. sensor pages begin at 200).
- Fragment: window macro resource; page properties make no sense in a fragment; exactly one plug per fragment; any number of sockets to dock further fragments.
- Abstract page/fragment: common basis and shared formulas for derived ones; saved without resource.
**Acceptance:** Derive two pages from an abstract page; they inherit its formulas.

### ECM-041 Project and page properties from parameters `[later]`
**Shall:** Seized Schematic shall let configurator parameters set schematic project and page properties at generation time.
**Details:**
- Each settable property is identified by its numeric property identifier in the schematic engine; a parameter named with a model-wide configurable prefix plus the property number (e.g. prefix + number) mirrors it. Assign such parameters to the Schematic object; values are transferred automatically at generation. Properties with name-based (non numeric) identifiers cannot be driven this way. Properties not editable in the UI may still be settable via the API.
- Normal properties take a String; indexed properties take List (or Map from index to value, index starting at 1; range is validated before access), e.g. revision history entries.
- Supplementary fields: Map parameter with key = field index and value = text. User-defined supplementary fields: either a Map parameter (name set in a model variable) whose keys are field names, or a String parameter named with prefix + identifier of the field; if both are used, the model-variable parameter wins.
- PropertyMap-type parameter: key = property number; value = either a list (position = index), a map (index -> value) or a plain string for non-indexed properties.
- The connection-point designations of a macro are driven by a placeholder variable for the "connection point designations (all)" property; value is a semicolon-separated string, e.g. `='A3;A4'` giving a symbol with points A3 and A4.
**Acceptance:** Map parameter {1:'110 VAC',2:'230 VAC'} yields supplementary fields 1 and 2 in the generated project.

### ECM-042 Page-structure properties and numbering concepts `[later]`
**Shall:** Seized Schematic shall allow schematic pages to adapt to different page-structure (numbering) concepts via formulas, with the concept defined by the project template.
**Details:**
- All page structure properties known to the schematic engine are exposed as model variables naming their representative parameters (e.g. the parameter for page number, for location designation).
- Whether a property is used is decided by the template (e.g. if it defines higher-level function plus location, only those are used). Properties of the template are adopted into the schematic object by synchronizing with the external template resource, producing parameters according to the model variables.
- A page decides numbering by testing whether the schematic object has a given parameter (e.g. `if dc.parameter('Location').isNull() then ... else ... endif`); parameter values do not matter for that test. The former global setting for page structure no longer exists.
- Identifier syntax checks of the template also apply to generated pages (e.g. restricting to digits and capitals makes `St01` fail).
- Detached (split) substructure display: if the engine's page tree shows sub-identifiers on separate levels, the template must be recreated with this setting and re-assigned (or only synchronized if the name is unchanged); location values then follow the chosen separator (e.g. `HK1.UK1.UUK1`) and the location parameter name must be registered in the model variables.
**Acceptance:** With a template using location designation, a page formula branches to the location-based numbering.

### ECM-043 Macro modularization, placeholders and parameter syntax `[later]`
**Shall:** Seized Schematic shall support splitting pages into partial circuits (window macros) with parameters defined via placeholder objects and text tokens.
**Details:**
- Partial circuits are saved as window macros in the schematic editor; the decision page vs fragment is made in the configurator only.
- A placeholder object in the macro defines variables that become parameters (type String) of the discipline object on import; typical targets: terminal designations, device tags, technical data, page numbers. Several placeholder objects per macro are fine. The placeholder must be part of the macro content and positioned near the affected graphic. Variables can be defined only for properties captured by the placeholder (not symbol variant or main function).
- Variable naming: free, but reuse the same name for the same purpose across macros. A name prefixed with `hidden_` hides the value in the generated schematic while remaining available for calculations.
- Optional parameter details in text objects: `<Type:Name=Default//Comment>` with each part optional; evaluated only if the parameter does not exist yet; defaults String/empty/empty; created and assigned to the text object's resource on read.
- Syntax `#<Name>` is reserved for plugs and sockets (free texts outside placeholders but included in the macro graphic).
- Value sets: a placeholder name of the form `#<Name>` with one parameter only; the value set (variant table) named like the parameter produces a parameter with selection values from the table; a missing or case-mismatched value set aborts generation with an error. At generation the `#<>` portion is removed from the placeholder name. A model variable can store the macro parameter structure as a list of maps (including value set names) in a named parameter. Settings keep or remove macro boxes (separately for window and symbol macros, default removed) and removal of generated placeholder objects.
- Window macro variants: representation type (e.g. neutral, single-line, multi-line, graphic) and variant (A, B, ...) are imported as parameters, with selection values per variant; one discipline component with one resource suffices; the same parameters should exist in all variants (formulas referring to missing ones abort generation); synchronization collects parameters of all variants without error for differences; at generation the model variables naming the representation-type and variant parameters choose the variant, and if they are unset generation stops with an error.
**Acceptance:** Macro with `hidden_Order` placeholder variable produces a schematic where the value exists but is invisible.

### ECM-044 Plug-socket concept in schematics `[later]`
**Shall:** Seized Schematic shall use the plug-socket concept to logically structure the schematic discipline and to position fragments graphically.
**Details:**
- Logical placement: a page's socket can be referenced by plugs of different objects; the discipline structure is built from these links.
- Graphical placement: sockets are placeholders for fragments; a fragment's plug is its handle; when generating, the extension points of the socket and plug free texts are aligned so partial circuits sit exactly relative to each other; connections are created by the engine's auto-connect.
- Rules: no plug on a page; exactly one plug per fragment; any number of sockets on pages and fragments; each socket name must be unique within the component.
- Tokens: `#<Plug:Name>` and `#<Socket:Name>` free texts inside the macro (not in the placeholder); on import they become parameters of type Plug/Socket; actual plug and socket identifiers come from the parameter values, not names. Plug value = socket value places it (e.g. plug EP set to Lamp1).
- Alignment depends on the position of extension points only; text alignment irrelevant. Place all sockets in the full circuit and derive individual macros by copying.
- Values calculated in the mechatronic structure can differ from the discipline structure (e.g. self-reference), so index lookups may give -1 (not found) in the discipline.
**Acceptance:** A fragment whose plug equals a page socket value is placed at the socket anchor.

### ECM-045 Worked example: variable-lamp page `[later]`
**Shall:** Seized Schematic shall support the lamp-page modular schematic pattern as a reference scenario.
**Details:**
- A base circuit (fuse, contact) macro is saved with a placeholder defining required parameters and one socket per possible lamp (up to 5, Lamp1..Lamp5/6). The lamp is two window macros with the same object name but variants A (T-piece connections) and B (angle connection for the last lamp); each lamp has a plug (e.g. EP) and an anchor placeholder defining Terminal1, Terminal2 and device tag. Variant rule via if-then-else formula (lamps 1-4 variant A, lamp 5 variant B). Values such as page number, lamp index and device tag filled per project; mechatronic components compute them and the discipline components adopt them. Library parameter formulas such as index of this component in the discipline component collection plus one are allowed.
**Acceptance:** Page with 5 lamps generates 4 variant-A lamps and one variant-B.

### ECM-046 Macro resources: assignment, editing, navigation `[later]`
**Shall:** Seized Schematic shall link window macros to schematic objects, allow editing, and navigate between generated macros and their components.
**Details:**
- Import of the macro file on the Attributes page (folder set in settings, stored externally first); Internalize saves content in the model and the external file can then be deleted; only external files can be overwritten from the schematic editor and then need a manual "synchronize external resources". Imported placeholder variables become String parameters; plug/socket texts become Plug/Socket parameters, shown on the Parameters page. Resource states and transitions as in the resource-management requirement; versioning demands internal resources.
- Edit macro: from context menu of page/fragment, opens the macro in the schematic editor (internal or external storage); the temporary page must stay open and the editor is closed to save. Added/changed/deleted parameters trigger a synchronization dialog with two columns (before / after); saving applies; a transfer button can add unused parameters manually.
- Model variable "edit macros only externally" greys out (not hides) the edit-macro menu entry.
- Navigation from schematic to component: a toolbar command "open component in configurator" (via an integration service and with "delete placeholders after generation" disabled) opens the discipline component of the selected macro; with several configurator instances, only the first one is addressed.
**Acceptance:** Set the model variable and check that Edit Macro is greyed out.

### ECM-047 Parameterizing schematic objects `[later]`
**Shall:** Seized Schematic shall support parameterizing schematic objects at library and project levels.
**Details:**
- Library: fixed values (e.g. Lamp1) or formulas (e.g. `=dc.dos.indexOf(this)+1`) in Value; project: constants applied, formulas calculated; values not given by the library are set per project.
- Schematic parameters are available in the schematic structure via the `droot.<Parameter>` formula.
- Plugs/sockets: see plug-socket requirement; variant A/B computed with conditional formula.
**Acceptance:** A constant defined on the Schematic is read by pages via the root accessor.

### ECM-048 Generating schematic projects: commands, actions, scripts `[later]`
**Shall:** Seized Schematic shall generate the schematic discipline structure and schematic projects through commands that can be combined in sequence actions.
**Details:**
- Commands: generate structure; generate project; open project; update pages; generate-and-open component; generate-and-open pages; open all project diagrams; generate code; generate a data package; generate an instruction XML plus macro files in a folder. Signatures accept the mechatronic root, the schematic root, or lists.
- Action recipes: (1) structure + project + open for the mechatronic root, each generation step wrapped as start cache / command / stop cache / abort-if-error / save; (2) structure + project; (3) generate schematic: root -> whole schematic; list of pages/fragments -> deletes all pages and recreates the selected ones; (4) update schematic: list input; affected pages are fully regenerated (even if only a fragment changed), others untouched; (5) open schematic: any selected object; error if project not yet generated; (6) data package for root (all schematic objects), result is file name.
- Generated pages carry an "automatically created" marker property so reruns modify/overwrite only generated pages; pages not generated by the configurator are replaced only when explicitly requested. If a project is open in the schematic editor, refreshing it shows changes; the editor must not open projects exclusively.
- Optional post-generation script execution: schematic objects hold a parameter with the script's absolute path (names configurable) and an optional map parameter of arguments. The script has an entry method; argument types string and int; assigned by parameter name, order irrelevant; an optional "refresh file system" argument synchronizes the internal file system afterward.
- Engine restart counter: a configuration entry sets after how many data-creation calls the schematic engine is restarted (on next call) to avoid hangs.
- Data package: contains specifications to create macros; generation does not need the schematic engine installed (needed only for creating macros later); prerequisites: a part-data XML (can come from the text discipline) given as argument, a part image file, a script whose path/args come from model variables, and the package-related model variables.
**Acceptance:** Run update-schematic with a list containing one fragment: its page is regenerated, others keep timestamps.

### ECM-049 Structure identifier ordering `[later]`
**Shall:** Seized Schematic shall control the order of structure identifiers when generating schematic projects.
**Details:**
- Order of identifiers (e.g. function designation "=", location designation "+") decides page order (navigator, print, export) and object order (device, terminal strip, plug, PLC, cable navigators; also logic such as source/target of cables). Pages and objects can carry identifiers independently. New identifiers are always appended to the central list.
- Manipulation: before generation (create the ordered identifiers first in an empty project; later creations sort accordingly) or after (reorder/describe in a populated project). Assigning all identifiers to devices can take time on large projects.
- Model variables name a parameter per list kind: function designation order, equipment number, installation site, user-defined, document kind, location designation, functional assignment. Value: a list of designations or a list of designation/description pairs (description can be multilingual, `de_DE@text;en_US@text;`).
- When generation adds identifiers to existing ones, the two orders are merged; non-contradicting partial orders merge, ambiguous pairs may come out either way (e.g. template 'B','C' and request 'A','C' yields 'A','B','C' or 'B','A','C').
**Acceptance:** Parameter list ['A','B','C'] produces identifiers in that order in an empty project.

### ECM-050 Parts data harvesting `[later]`
**Shall:** Seized Schematic shall read parts data into a parameter and mirror it into an SQL database.
**Details:**
- A customizing library provides commands/actions. Parameters of Map type: parts-data (result) and parts-data filter (property name -> value, e.g. manufacturer, product group, description). "Get parts data" action on a component runs an export script with the filter, stores the result in an intermediate XML and loads it into the map. Should run once on a top-level component, others read from that map via formulas.
- SQL variant (much faster than direct parts database queries): needs an empty SQL database, a data source object, a table mapping file, the customizing library imported, and adapting the action's script (data source absolute name, install path). Actions can run manually from any mechatronic component or regularly through the job server (get-parts-data command and synchronize-XML-to-database command).
**Acceptance:** Filter by manufacturer returns only matching parts in the map.

### ECM-052 3D module: prerequisites, component classes and logical structure `[later]`
**Shall:** Seized Schematic shall provide a 3D panel-layout generation module whose discipline components describe enclosures and everything mounted in or on them, placed inside a layout space.
**Details:**
- Preconditions: the 3D system library is imported (supplies base discipline classes, methods and the parameter types of the 3D parameter-type requirement); the schematic engine with its 3D layout capability is available; a project template of the "macro project" kind is configured for macro generation; the wiring-diagram component carries a basic project template of the current version.
- Component classes: LayoutSpace (3D installation volume holding the cabinet; exportable as a 3D graphics macro), Enclosure, EnclosurePart (e.g. a door), Plane (a mounting surface such as the outer side of a door), MountingPanel (inside an enclosure), FreeMountingPanel (panel without enclosure), Area (locked area for cutouts or device placement), Cutout (cut-out, drill hole or threaded hole), WireDuct and MountingRail (sold by the meter), BusBarSystem, Device (terminal, etc.). Lowest-level components may nest within one another.
- Plug-socket concept: the logical (discipline) structure may differ from the mechatronic structure; an object with a socket accepts objects with a plug of the same value anywhere in the model (e.g. a mounting rail socket and device plugs of equal name). Plugs and sockets are string values; the typical chain is layout space -> enclosure -> door/panel -> plane -> parts, each child's plug equal to a parent's socket.
- Placement order inside one level is given by an integer or string Position parameter; recommended whenever a placement refers to a previously placed object.
**Acceptance:** A device whose plug equals a rail's socket value appears under that rail in the generated structure.

### ECM-053 3D parameters: units, angles, macro variants, indexed properties `[later]`
**Shall:** Seized Schematic shall interpret 3D placement parameters with consistent units, angle conventions and macro-variant handling.
**Details:**
- All lengths, heights and widths use the length unit configured for the 3D layout engine; angles are either degrees or radians, project-wide consistent (a project setting selects the angle unit). Angles for surface placements are counter-clockwise with respect to the mounting surface; angle values given for enclosures are absolute, not relative to the previous enclosure.
- A device tag must be specified in full for 3D components (not composed from structure identifiers).
- Macro variants: a parameter whose name is registered in the model variable for the window-macro variant name selects the variant of a 3D macro or enclosure; value is any string/number but must match an existing variant; default variant is the one named "1"; omit the parameter (or leave empty) to get the default. Alphabetical variants need quoted strings, numeric ones may be numbers.
- Part-variant (article variant) and drilling-pattern variant parameters select a variant of a catalog part and its drilling pattern by name.
- Property maps and indexed properties as described in the 3D parameter-type requirement.
**Acceptance:** A macro-variant parameter with value 'B' loads variant B; no parameter loads the default.

### ECM-054 Mates (handles), MateMap, MateMarker and Mate lists `[later]`
**Shall:** Seized Schematic shall provide mounting points (handles/mates) and parameters that place objects relative to them.
**Details:**
- Handles are used for manual and generic positioning. Default handles of 3D objects: mounting points named M2 (right edge of the parent as target), M4 (left edge as source); a child device without coordinates is positioned with its M4 on its parent's M2. A special handle G1 (not present by default) is for devices whose retaining clip is off-centre: it must be moved to the left edge at the clip's centre. Mounting panels, enclosures (unplaced: C1..C4; placed: CUB1..CUB4) and mounting surfaces (e.g. V1 as origin point, C as part reference point) have their own handle sets; the user may define custom mounting points on macros (e.g. an attachment point).
- MateMap: map with keys src (source handle), dest (destination handle, optionally qualified as `<object or plane or marker>:<handle>`), dx, dy, dz offsets, angle (single rotation) or angleX/angleY/angleZ, and optional use-destination-coordinate-system flag; for parts src and dest may be null meaning defaults. Enclosure form uses angle only and permits dx, dy, dz.
- MateMarker: arbitrary unique string on an already placed object, referenced from MateMap/Mate as `Marker:handle`. Marker owners must appear in the model before objects referencing them. An object with a MateMap but no matching marker attaches to its superior object.
- Mate list (positional): `[src, dest]` (no gap), `+offset x`, `+offset y`, `+offset z`, then with angle inserted before the offsets, then with three angles and three offsets; surfaces add an optional trailing use-destination-coordinate-system flag. Exact element orders: for devices on a surface: handle, plane:mate, then variants with (x), (x,y), (x,y,z), (angle,x,y,z), (angleX,angleY,angleZ,x,y,z); for rails/ducts: same plus optional trailing flag after the offsets.
- Not every start/target handle combination is allowed because it could cause collisions; not all coordinate values are valid.
- Multiple enclosures at one level in one layout space: use a conditional formula yielding no MateMap for the first enclosure (index 0) and a MateMap (e.g. attach C4 to the previous CUB3 at fixed offsets and a given absolute angle) for the rest.
**Acceptance:** A MateMap from handle C to the surface origin with dx=100, dy=150 places the part's reference point 100/150 from the origin.

### ECM-055 Planes and layout spaces `[later]`
**Shall:** Seized Schematic shall support mounting-surface identification and layout-space macro export.
**Details:**
- Parts are always placed on a plane. A component such as a door may have several planes (outside, inside); each is a Plane component with an identification (Id) parameter naming which surface it is. The id is read from the layout engine: create a layout space, insert the cabinet/device, open the properties of the plane's "part placement" tab and copy the item-ID relative to macro.
- Layout space export: a LayoutSpace component can export itself with all contents as a 3D graphics or 3D symbol macro at generation time using parameters: export macro description (string, optional, multilingual `lang@text;` list ending with semicolon), export macro full path (absolute file name; no value = no macro), export macro variables (map of free properties, optional), export macro variant (optional). Several layout spaces with a valid path are exported as separate macros. An item description (property map entry for the description property) can be added.
**Acceptance:** Layout space with a full path set generates exactly one macro file at that path.

### ECM-056 Placing enclosures `[later]`
**Shall:** Seized Schematic shall place enclosures in a layout space.
**Details:**
- Specification options (parameters): 3D macro (direct macro path, absolute or relative to the global resource path) instead of a part; part number; macro variant; MateMap (without distance/angle; with angle only; with distance and angle); plug; socket; position.
- Typical enclosure line-up: each further enclosure attaches handle C4 to handle CUB3 of its predecessor with angle chosen relative to absolute orientation (0, 90, 180, 270) so that walls abut; the angle is absolute, not cumulative.
- A pre-populated enclosure may be stored for reuse, either as a modified part or as a 3D macro.
- Example scenario: six identical enclosures arranged in a rectangle by chaining sockets S1..S6 with angles 90, 90, 180, 270, 270.
**Acceptance:** Two enclosures with MateMap C4->CUB3, angle 90 abut wall to wall.

### ECM-057 Placing enclosure parts and mounting panels `[later]`
**Shall:** Seized Schematic shall let devices be placed on enclosure parts and mounting panels.
**Details:**
- Placed enclosures are normally complete. To place devices on a part of it, model that part as EnclosurePart or MountingPanel type. Mounting panels may be part of an enclosure or placed directly in a layout space (as MountingPanel).
- Parameters: mounting surface identification (Id; each surface of a door, flange plate or mounting panel has its own id: front/rear or outside/inside), plug, position, socket.
**Acceptance:** A device with plug equal to the panel-front socket is placed on the front surface.

### ECM-058 Locked areas `[later]`
**Shall:** Seized Schematic shall support rectangular locked areas on mounting surfaces.
**Details:**
- Two kinds: locked for placement (type 1) and locked for cutouts (type 2) via the additional-specifications map. Always rectangles.
- Parameters: dimension (width, height), coordinate (x,y on the surface), plug, position; may also be located relative to a placed object via MateMap (src M1, dest M3 style).
**Acceptance:** Locked-for-cutout area rejects/flags a cutout placed inside it (behavior as in the layout engine).

### ECM-059 Placing cutouts `[later]`
**Shall:** Seized Schematic shall place cutouts, drill holes and threaded holes on any mounting surface.
**Details:**
- Placement: coordinate list (x,y), Mate list (handle, plane:mate, angle, x, y), or MateMap (dest MateMarker:handle, src handle, dx, dy, angle); plug; position.
- Shape by additional-specifications map `type`: 1 drill hole (diameter or width), 2 threaded hole (diameter of a regular metric thread), 3 rectangle (width, height; optional radius for rounded corners or chamfer distance for chamfered corners), 4 slotted hole (length, height), 5 hexagon (edge length), 6 octagon (edge length), 7 user-defined (pattern file path), 8 drilling pattern (pattern name).
- Parts with drilling-pattern variants: add a drilling-pattern-variant parameter to the discipline component with the variant name.
- Cutouts accompany devices (e.g. switches, indicator lights, HMI on a door) sharing the same reference point mate; all positioned relative to the surface origin.
**Acceptance:** Rectangle cutout with width 50.2, height 20.5, radius 1.5 yields a rounded rectangle.

### ECM-060 Placing devices on mounting surfaces `[later]`
**Shall:** Seized Schematic shall place devices on mounting surfaces using several equivalent addressing forms.
**Details:**
- Reference is generally the surface's origin mounting point; coordinates may be offsets to another base point.
- Parameters: part number (catalog), coordinate (x,y), Mate list (see mate requirement), MateMap (relative to mounting point of a panel, to a MateMarker, to an already placed device, optionally using the destination coordinate system), plug, position.
- Equivalent destination references: surface origin, MateMarker on the surface, plane component by name, surface Id, previously placed part.
- Examples: placing relative to the door's origin with offsets; relative to a marker; relative to a previously placed HMI.
**Acceptance:** Same part placed via coordinate, marker and surface-id references ends up at the same location.

### ECM-061 Placing mounting rails and wire ducts `[later]`
**Shall:** Seized Schematic shall place by-the-meter parts (mounting rails, wire ducts) with length, position and angle.
**Details:**
- Parameters: part number; dimension list (length); coordinate; Mate lists of 2 to 9 elements (handle, plane:mate, optional x, y, z offsets, optional angle(s), optional trailing use-destination-coordinate-system flag); MateMap (to panel mounting point, to marker, to already placed rail/duct with dx, dy, optionally dz, angle); plug; position; rails also socket.
- Chaining examples: second rail placed with handle V1 at handle V1 of the first with dy offset; ducts chained at handles V3/V1 with angles 270 and V4/V2 with 180; a later duct may copy the dimension of an earlier sibling by formula. Position values order the placement.
**Acceptance:** Second rail with MateMap V1->V1, dy 200 sits 200 above the first.

### ECM-062 Placing busbar systems `[later]`
**Shall:** Seized Schematic shall place busbar systems with holders on mounting surfaces.
**Details:**
- A busbar system has at least two holders and two bars. Parameters: part number; dimension list (length, angle); coordinate; plug/position/socket; additional-specifications map with holder count, startoffset, endoffset (end offset is a negative number because it is measured from the end). Remaining holders are evenly distributed.
- Parts placed on a busbar sit flush with the first holder; see busbar-part requirement.
**Acceptance:** Holder count 3 with offsets 20 and -20 gives holders at 20 mm from both ends and one in the middle.

### ECM-063 Placing parts on mounting rails `[later]`
**Shall:** Seized Schematic shall line up parts on a mounting rail automatically.
**Details:**
- Default: first part's M4 at the rail's left edge centre; each next part's M4 at the predecessor's M2 without a gap. Order via Position.
- Offset from rail start: Coordinate (x) or CoordinateMap (x; y ignored). Gap or add-on spacing relative to predecessor: Mate list (src, dest, x-offset); e.g. symmetrical to symmetrical `[M4,M2]`; asymmetrical part to symmetrical predecessor `[G1,M2]`; with distance `[M4,M2,20.0]`; add-on spacing equals add-on width.
- Parts with off-centre clip need handle G1 (left edge at clip centre).
- MateMarker on a part lets later parts refer to it: `Marker:M2`. Add-ons (e.g. auxiliary contacts) can use MateMap with src G1, dest M4 to attach to the side of a contactor (macro adjusted: placement area moved to the side, G1 handle added).
- Parameters also include plug and socket.
**Acceptance:** Five terminals with ascending Position values sit gaplessly after an end bracket placed 20 mm from the rail start.

### ECM-064 Placing parts on parts and 3D macros `[later]`
**Shall:** Seized Schematic shall place a part on another part and place 3D macros the same way as devices.
**Details:**
- Parts offering attachment points (shown in a macro project; tooltip gives name) are targets via MateMap dest; when target and source are in different branches, give the target a MateMarker and reference `Marker:handle`. Example: a rotary knob on a door referencing a shaft point of a switch on a rail.
- Parameters: part number; coordinate; coordinate map; Mate lists (gapless, with x offset, with angle + dx, dx,dy, dx,dy,dz, full angles + offsets); MateMap (src handle, dest `<object>:<handle>`, dx, dy, dz, angleX/Y/Z); MateMarker; plug; position; socket.
- 3D macros: placed like devices; optional handle, surface id, coordinates and angles; currently only copper items of individual shape/route as macros; they are inserted below copper bundles in the layout-space tree. Rotation: clockwise for macros and grid, counter-clockwise for surfaces; Seized Schematic shall define one convention and document it.
**Acceptance:** A knob placed with dest `Q1:SHAFT` follows the switch's marker even though it lies under another enclosure branch.

### ECM-065 Placing parts on busbar systems `[later]`
**Shall:** Seized Schematic shall place parts on busbar rails.
**Details:**
- Parts reference the bar surface via the BusBarId parameter (id of the bar's mounting surface; upper/middle/lower bars differ). The first and following parts line up gaplessly from the first holder; parts that no longer fit between two holders continue from the next holder.
- To line up holders as parts (so the parts abut a modeled holder), model the holders as components and give a bus-bar id prefixed with a plus sign.
- With explicit offsets in x/y/z the part is displaced accordingly while subsequent parts are flush with their predecessor without inheriting the displacement; mount-point specifications are ignored.
- Parameters: plug, socket, position, BusBarId, coordinate (x from bar start), coordinate map (y ignored), dimension (length), Mate list (gapless / with offset), MateMarker, MateMap, part number, additional specifications (holders).
- Parts on adapters: model adapter rails as components with their own plane and place parts on them at the rail's M4.
**Acceptance:** The fifth adapter that does not fit before the middle holder is placed flush against that holder.

### ECM-066 Placing on a mounting grid `[later]`
**Shall:** Seized Schematic shall place parts on a named mounting grid of an enclosure surface.
**Details:**
- A parameter of type Grid holds a list: optional handle (default G1), `<grid name>:x:y` grid cell, optional rotation (clockwise).
- Four forms: handle + grid + rotation, handle + grid, grid + rotation, grid only.
**Acceptance:** `['M4','MGR1:1:20',90]` places the part's M4 at cell (1,20) of grid MGR1 rotated 90 degrees.
