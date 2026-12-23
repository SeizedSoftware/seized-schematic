# Configurator: Worked Examples and Tutorials

## Overview
This area describes the guided, end-to-end worked examples that accompany the Seized Schematic configurator: a model-based engineering facility in which a machine or plant is described once as a reusable, rule- and formula-driven modular system, and concrete projects (configurations) plus their discipline documents (component lists, schematics, 3D panel layouts, office documents) are generated from it. The examples are built around a small demonstration machine (a "feeder") and introduce, in order: the architecture model, the mechatronic modular system, variants via disablers and parameters, text-based and CAD-based disciplines, the plug/socket placement principle, extension points with interfaces, import-driven project generation, and unattended generation on a job server. Because the walkthroughs exercise nearly every configurator capability, this section also captures the features and behaviours they reveal, including the user scripting facility (script methods and native plug-in methods with debugging). The sample content shipped with Seized Schematic should let a user start at any chapter and compare the result with a reference solution.

## Concepts and data model

**Library and unit structure**
- A *library* is a named container of model objects. A library may *import* other libraries (explicit import list); libraries pulled in only because of dependencies are shown differently from those the user ticked manually. System libraries (base engineering types, text discipline types, CAD discipline types) are always available and are imported by user libraries that need them.
- A library contains *units* (folders, nestable). A dot is used as the separator between unit names in qualified names (e.g. `Library.Unit.Subunit.Object`), and folder names in a mass import map to units.
- Library objects live on the *class level*; project objects live on the *instance level*. The UI shows them with different colours (class level = blue, instance level = orange).

**Components**
- *Architecture component* (level component): an abstract component in an architecture library that defines a hierarchy level (e.g. station, function group, function unit, actuator, sensor). Attributes: name, image/icon, abstract flag, top-level flag (may be the root of a configuration), allowed sublevels (the "is a permitted sublevel of" relation). Rules are inherited by every derived component.
- *Mechatronic component*: a concrete (instantiable) component derived from exactly one architecture component through a *super class* link; inherits sublevel rules, image, parameters and installed components of its super class. A component flagged *abstract* cannot be instantiated.
- *Installed component* (composition, "is contained in"): a component placed inside another component's definition. Each has a name unique within its parent (a second install of the same type gets a numeric suffix and may be renamed), its own per-install parameter values, an ordering position among siblings, and a *disabler* formula.
- *Instance*: when a library component is added to a project it is instantiated; the project object only references the library class. Instantiating a component recursively instantiates its installed components (except disabled ones, which are hidden when the project filter hides them). Classes and instances may share a name; the *absolute name* (path through trees from library/project root) is the unambiguous identifier, e.g. `Library.Unit.Sub.Class` for a class and `Project.Root.Name` for an instance.
- A configuration has a *root object* (for the mechatronic model, a root node) beneath which only components flagged top-level in the architecture may be dropped. Multiple instances of an allowed top-level component are permitted. Illegal drop targets are signalled with a "not allowed" pointer.

**Variants**
- *Maximum principle*: the library contains every possible element; a variant is obtained by switching elements off.
- *Disabler*: boolean formula on an installed component; true means the component is disabled and absent from the effective structure. A disabled component is displayed or hidden according to the project catalog filter ("disabled components" filter option).
- *Parameter*: a named, typed value object (types seen: Boolean, String, Integer, Double, Collection, Map, Plug, Socket, plus CAD-specific types such as device tag, coordinate, dimension, mate, id, part number). A parameter is assigned to a component, may have a default value (constant or formula) in the parameter definition, and the component or an installed component may override it. Values are edited in a parameter editor with a value column; a drop-down is offered for Boolean.
- *Selection*: which variant applies is decided when the component is used, by setting parameter values on the instance.

**Placeholders, extension points and interfaces**
- *Placeholder*: a named slot in a component with a type, a cardinality ("number", e.g. `0..1` or `*`), and an optional *extension point* flag. A component of the slot type can be placed into it by hand or by import. While the slot is empty, elements conditioned on it (e.g. a disabled neighbour) stay inactive.
- *Interface*: a named, parameterless-or-parameterized type declared in a library. A component may implement several interfaces. An extension point is a placeholder whose type is an interface; only components that implement that interface *and* come from a library visible to the project can be inserted.
- *Selection formula*: expression on an extension point giving how many components of the type are inserted (a constant or a computed number). The "number" cardinality caps the total; the selection formula selects the actual count.
- *Update of extension points*: an explicit operation that fills extension points with matching components. It may run for one level or for all levels beneath a component. Hidden extension points are filled too but are ignored when generating discipline documents.

**Disciplines**
- A *discipline* produces one kind of output from the model (text file, word-processor document, schematic, 3D panel layout, PLC code, diagram). A discipline library defines *discipline components*, derived from abstract architecture components of the discipline, which reference *resources* (template files, macros, fragments) and expose parameters.
- A discipline structure is held in its own *discipline root* node alongside the mechatronic root. It is *generated* from the mechatronic configuration by an explicit "generate structure" command, optionally followed by opening/rendering the result in the target application.
- Output types of text-discipline components: *template file* (complete document skeleton) or *fragment* (a piece repeated or nested).
- *Plug/socket principle*: a discipline component with a Plug parameter is attached below the discipline component whose Socket parameter holds an equal value; components without plug attach to the nearest ancestor discipline component whose sublevel rules allow them. Where several plugs match one socket the order is the collection order in the mechatronic structure, unless an explicit position-sequence parameter is present (lower value attached first). If a plug finds no matching socket, generation reports an error.
- *Encapsulation (capsule)*: a mechatronic-level component that wraps a discipline component, owns same-named interface parameters, and holds formulas; the discipline component's parameters just reference the capsule's. This protects formulas from being lost when a resource is re-synchronised.

**Formula language (as exercised by the tutorials)**
- Formulas start with `=`. Constants: booleans, numbers, single-quoted strings. Operators: arithmetic, string concatenation with `+`, comparison, `not()`, if-then-else-endif expressions. Parameter reference: `$Name` (value of the parameter of the current component). Dot navigation separates path elements.
- Context keywords: the component itself (`this`), the original mechatronic counterpart (`origin`, null when evaluated in a mechatronic structure), the parent mechatronic component (`mc`), the topmost mechatronic root of the configuration (`mroot`), the parent discipline component (`dc`).
- Collection functions: children of a type (`mos` for mechatronic children, `dos` for discipline children, `rmos` recursive), size, index-of (zero based), element-at, first, select (filter by predicate), mod, substring, replace-all, integer conversion, null-guard. Name accessors: simple name, absolute name. List and map literals (`List{…}`, `Map{ Pair{…} }`). A parts-catalog lookup function can return a field of a part from a part number.
- A *content assistant* offers completions while typing in a formula field.

**Import formats**
- Internal canonical import format (IMX-like XML) with root element, one project element (name, immediate-save flag), a list of libraries, nested object elements giving a name and a type class, optional extension-update attribute, and an insertion marker for fragments.
- Other inputs (XML, CSV, spreadsheet) are converted to the canonical format through a transformation (XSLT) scheme, optionally inserted into a *template* file at the fragment marker.

**Job server**
- A *job definition* (XML) names a job, selects a base model file, declares a *trigger* (file or web service) and an ordered list of *actions* (framework commands or user-defined actions with formula arguments). A *worker* runs jobs; a *jobs* list records status.

## Requirements

### ECT-001 Two scripting tiers for user-defined methods `[later]`
**Shall:** Seized Schematic shall let users add their own methods to the configurator either as lightweight embedded scripts or as compiled native plug-ins, and shall document the trade-offs.
**Details:**
- Embedded scripts: run inside the application, need no development environment, offer no code-completion and no debugger, low effort, limited freedom (script language is Java-flavoured and interpreted).
- Native plug-ins: developed in an external IDE, support code assistance and debugging, high effort, high freedom; they are loaded as plug-ins at startup.
- The product shall also expose a reference library of script API methods for reading/writing library and project components and their properties.
**Acceptance:** A user can add an embedded script method and a native method to the same model and both are callable from a command.

### ECT-002 Code editor for script methods `[later]`
**Shall:** Seized Schematic shall provide a code editor inside the method editor for writing script bodies.
**Details:**
- Features: row numbers, search and replace, undo and redo, indent/outdent of the selected rows, syntax highlighting.
**UI:** Code field embedded in the method editor page.
**Acceptance:** Selecting three lines and pressing the outdent action shifts all three left; undo restores them.

### ECT-003 Native plug-in development environment prerequisites `[later]`
**Shall:** Seized Schematic shall support developing native plug-ins in a standard open-source IDE configured against a Seized Schematic installation.
**Details:**
- Prerequisites: a compatible Java runtime or JDK on the workstation; an IDE edition aimed at rich-client plug-in development.
- The IDE needs a *target platform* definition built from an empty definition plus a directory location pointing at the Seized Schematic installation folder; the environment architecture is set to 64-bit x86; the new target is activated in the IDE preferences.
- The IDE's default VM must be the supported runtime; alternatively its startup file may point to the runtime shipped with Seized Schematic.
- Recommended name for the target: one that reflects the Seized Schematic version it describes.
**Acceptance:** After following the steps the IDE compiles a skeleton plug-in that depends on Seized Schematic libraries without unresolved imports.

### ECT-004 Plug-in project conventions `[later]`
**Shall:** Seized Schematic shall define the conventions for a native plug-in project so it loads reliably.
**Details:**
- Project name uses reversed-company-domain style followed by a meaningful suffix to avoid clashes (e.g. reverse domain plus `.scripting`). Optional longer display name and vendor name.
- The plug-in must not declare UI contributions.
- The execution-environment list in the manifest must be empty, because the runtime is fixed by the application's startup configuration; other entries risk incompatible runtimes.
- The manifest runtime classpath must contain a single entry consisting of a period so the plug-in's own classes are globally visible.
- The IDE may offer to switch to a plug-in development perspective; the choice can be remembered.
**Acceptance:** A plug-in manifest with a non-empty execution environment list is flagged as non-conforming by the documented checklist; one with the period classpath loads.

### ECT-005 Native method registration contract `[later]`
**Shall:** Seized Schematic shall provide an extension point through which native methods are registered, and enforce the contract that a registered class must satisfy.
**Details:**
- The plug-in adds an extension of the native-method extension point (adding it triggers a prompt to add the declaring plug-in as a dependency; the extension list is saved afterwards). A class for the extension is created from the extension editor; it holds all registrations.
- The method class must derive from the abstract native-method base class and implement the native-method interface. Its constructor must be public; a protected constructor (the IDE's default) makes registration and execution fail with an error. Package naming convention: append `.methods` once more than a few methods exist in a package. Class name normally equals the method name.
- Registration call arguments, in order: (1) the type that offers the method, i.e. the qualified name of the configurator command or component (a rename of that type requires editing the registration, recompiling and re-exporting); (2) the method name; (3) an array of parameter type names (e.g. "any engineering object"); (4) a boolean, true for class-level method, false for instance-level; (5) the implementing class.
- The method signature declared in the model (name, argument types, static flag, language = native) must agree with the registration.
**Acceptance:** A method registered with a mismatched argument type list is rejected at load with a clear error; the corrected registration works.

### ECT-006 Packaging, deployment and verification of native plug-ins `[later]`
**Shall:** Seized Schematic shall load plug-ins found in a drop-in folder at startup and shall let the user verify that loading worked.
**Details:**
- Export as "deployable plug-in" with each plug-in packaged as its own JAR into the installation's drop-in sub-folder. The application should be stopped before exporting; restart afterwards. All plug-ins, including new drop-ins, are registered at start.
- Verification: the "about" dialog has an installation-details view with a plug-in tab listing loaded plug-ins.
- Troubleshooting checklist when the plug-in is absent: native language selected on the model method; registration arguments match the model definition; base class specified; interface specified; constructor public.
**Acceptance:** After export and restart the plug-in name appears in the plug-in list.

### ECT-007 Defining and invoking script methods from commands and actions `[later]`
**Shall:** Seized Schematic shall let a method be defined on a library component or on a command, and be launched from a context-menu action.
**Details:**
- Methods on a *command* are run on demand by the engineer; methods on a *library component* run automatically after instantiation of that component finishes.
- Creating a command: in a unit, create a new object of type command; add a method with name, language (native, script, sequence, Java), optional static flag, and typed arguments.
- A *sequence selection action* is a context-menu action: it names the selected object type (here the component that owns the parameter being changed), a visibility-in-projects flag, a displayed name, and an ordered list of commands to run. In the example the order is: start formula cache, the user command, stop formula cache, save object. The action then appears in the component's pop-up menu.
- Framework commands exist for: start/stop formula cache, save object, import libraries, update extension points, import CSV, import canonical file, export model file, mark a file for download.
**UI:** Command editor (method tab with add/remove, name, language, static, argument table); action editor (selected object, displayed name, visible-in-projects, methods page with add-called-method picker).
**Acceptance:** A native "increment value" command invoked via the station's pop-up menu changes the length parameter and persists it.

### ECT-008 Debugging native methods `[later]`
**Shall:** Seized Schematic shall allow native methods to be debugged either by attaching to a running instance or by launching the application from the IDE.
**Details:**
- Remote attach: add a debug-agent line to the application's startup configuration beneath the VM-arguments marker (socket transport, port e.g. 8000, server mode, no suspend on start) and a memory-limit line; restart the application. The IDE has a "remote application" debug configuration (name, project, host, port; port must equal the one in the startup file) and a run configuration that starts the product main product with a selected JDK.
- Breakpoints are set in the editor margin; at a hit, the variables view shows live values and the toolbar offers resume, step etc. Methods may be edited during the session and, once satisfactory, exported as plug-in.
- A command-line debugger can be attached to the same socket (host localhost, same port).
- Debugging against an installed application: the IDE's startup file gets the JDK launcher path under its VM entry; in IDE preferences add a compatible JRE as installed JRE and mark it default; in target platform preferences add the installed application location and make it active.
**Acceptance:** A breakpoint in a native method halts execution when the command runs, with variables visible.

### ECT-009 Tutorial content packaging and reference-solution comparison `[later]`
**Shall:** Seized Schematic shall ship tutorial material that allows any chapter to be started independently and results compared with a reference solution.
**Details:**
- Structure: example machine presentation (functional assembly, modular system, architecture model), then chapters per discipline: mechatronic base model, text discipline (component list), schematic discipline, 3D panel layout, PLC code discipline, office document discipline, diagram discipline (floor/room/device/person nodes with links and palette), project generation per import, job server. Chapters may be done in any order after the mechatronic base, because each ships its own starter libraries, macros, templates and sample solution.
- Shipped files per discipline: libraries for the model, text/word/macro/template resources, spreadsheet/CSV parts, import samples, job server setup scripts and job definitions, PLC sources and symbol tables, parts-database exchange files.
- Comparison: import the reference library file with the *Add* option; the synchronisation view marks differences: plus = something missing in the user's solution; minus = surplus element in user's solution; red double arrow = action needed. Double-clicking a difference shows details.
- Each step is presented as motivation, expected application state, and numbered instructions; reference-solution libraries exist per discipline.
- Resource folders: a resources root configured via the global startup setting, with per-discipline subfolders.
**Acceptance:** Importing a reference library into an unmodified copy shows no differences; deleting a component shows a plus entry.

### ECT-010 Example machine, functional assembly and modular system concepts `[ext]`
**Shall:** Seized Schematic shall support modelling a machine as reusable library components so that repeated designs are stored once.
**Details:**
- Example: a feeder that takes workpieces from a magazine, optionally inspects position and optionally rejects defective parts; function groups Insert, Inspect, Discard, Store, Move; function units Separator, Stack, Axis, Gripper, Orientation inspector; actuators Cylinder and Valve; sensors position (optical and inductive variants) and pressure.
- Composition ("is contained in") structure: a station contains function groups, which contain function units, which contain actuators and sensors; small parts are used many times.
- Library components (classes) are specified once and referenced by project components (instances); in the example 29 project components reduce to 17 library components. Attributes like price or schematic rendering are stored once on the class.
- Inheritance: shared features are consolidated into a parent component; derived components inherit.
- Goal: minimise manual steps. Declaring containment in the library ensures that instantiating an axis also instantiates its cylinder and valve.
**Acceptance:** Instantiating the feeder yields all contained components without extra manual drops.

### ECT-011 Architecture model rules `[ext]`
**Shall:** Seized Schematic shall support an architecture model that restricts which component levels may contain which.
**Details:**
- Level names are free (units, modules, segments are valid alternatives); the example uses station, function group, function unit, actuator, sensor.
- Rules: station contains function groups; function group contains function units; function unit contains actuators and sensors. Consequently a function group or station cannot contain a sensor.
- Formalised with the "permitted sublevel" relation, inherited by all derived components so no modular-system author can violate it.
- Only components whose architecture level is flagged top-level may be dropped onto the configuration root.
**Acceptance:** Dragging a sensor component into a function group definition is refused.

### ECT-012 Creating an architecture library `[ext]`
**Shall:** Seized Schematic shall support building an architecture library from abstract level components.
**Details:**
- Create library (tutorial name suggests prefix T_ and a descriptive name), import the base engineering system library, create a unit (e.g. level components) and create abstract architecture components.
- Example table: Station (icon, top-level yes, sublevel Function group); Function group (no, sublevel Function unit); Function unit (no, sublevels Actuator and Sensor); Actuator (no, none); Sensor (no, none). Each has an image file taken from the icon collection.
- Decorators (label decorations) can be toggled in the display settings. Components in the unit explorer can be sorted alphabetically or by hierarchy (preference).
**UI:** New library wizard; New unit; New architecture component editor with name, image, abstract, top-level, level configuration (sublevels).
**Acceptance:** The five components exist, Station is the only top-level one.

### ECT-013 Mechatronic modular system library and variants by inheritance `[ext]`
**Shall:** Seized Schematic shall support deriving concrete components from architecture components and creating variants through super classes.
**Details:**
- New library imports the architecture library; units per level (Actuators, Function groups, Function units, Sensors, Stations).
- Concrete components with their derived level: Feeder (station); Discard, Insert, Inspect, Move, Store (function groups); Axis, Gripper, Orientation inspector, Separator, Stack (function units); Cylinder, Valve (actuators); Position sensor, Pressure sensor (sensors).
- Variants: mark Position sensor abstract; create Position sensor optical and Position sensor inductive in the sensors unit, both with Position sensor as super class. Components without a symbol inherit it from the super class; symbols can only be assigned on architecture components. A wrong symbol means a wrong super class; fix by changing the super-class field (picker button), save and refresh.
**Acceptance:** Both sensor variants display the sensor icon and are instantiable; the base position sensor is not.

### ECT-014 Predefined subcomponents (installed components) `[ext]`
**Shall:** Seized Schematic shall allow predefined installed components to be added to a component by drag and drop from the library catalog onto the components editor.
**Details:**
- Feeder gets Discard, Insert, Inspect, Move, Store; Insert gets Separator and Stack; Inspect gets Orientation inspector; Move gets Axis twice (renamed X_Axis and Y_Axis; duplicates get a numeric suffix) plus Gripper; Axis gets Cylinder, Valve and four inductive position sensors (renamed Position_1…Position_4); Gripper gets Valve and Pressure sensor; Orientation inspector and Stack each get an optical position sensor; Separator gets Cylinder, Valve and two position sensors; Cylinder gets Valve twice (Valve_1, Valve_2).
- Renaming: click a selected entry again or press the rename key to edit the name inline (no icon highlighted). Names must stay unique within a parent.
- Move up/down controls reorder installed components.
**Acceptance:** Instantiating Feeder shows the full tree with unique names.

### ECT-015 Project (configuration) creation and instantiation `[ext]`
**Shall:** Seized Schematic shall provide a project wizard and drag-and-drop instantiation.
**Details:**
- Wizard pages: project name; libraries to import (manual selections ticked, dependency-only marked with a square); the top-level component(s) to instantiate on completion.
- Alternatively, drag a library-catalog entry onto the root object of the project catalog to create its instance.
- Only top-level components can be dropped on the root; the pointer shows a prohibition otherwise. Multiple instances allowed.
- Names: show class absolute name, project name, instance absolute name for the same-named objects.
- A project is deleted via delete key and a confirmation page listing it.
**UI:** Library catalog view, project catalog view (with filter toggle and filter dialog), new-project button.
**Acceptance:** Dropping a function group onto the root is refused; dropping the Feeder works twice.

### ECT-016 Variants by disabler and maximum principle `[ext]`
**Shall:** Seized Schematic shall support switching installed components off by a disabler value or formula and show the effect immediately.
**Details:**
- Entering a true constant in the component's disabled field removes it from the project tree without refreshing; false keeps it.
- Project catalog filter: toggle enable button, open filter dialog, tick "disabled components" to show them; other filter options include non-active objects, categories and discipline groups (the tutorial recommends hiding unused discipline categories).
- Parameter-driven disablers use formulas such as the negation of a parent parameter, so positive-logic options can be used.
- Disablers are also applied to discipline components, e.g. a second schematic page or a second input card.
**Acceptance:** Setting Disabled to true on Inspect and Discard leaves only Store, Insert, Move in the project.

### ECT-017 Parameters and parameter-driven variants `[ext]`
**Shall:** Seized Schematic shall support parameters as separate model objects, assigned to components with defaults, and used to drive variants.
**Details:**
- Create a Parameter unit; create parameters with name, type, optional default formula/value. Tutorial parameters (all Boolean): option "inspect available" default false; "sensor 2/3/4 available"; option "two valves".
- Assign to components in a Parameters editor page by add button or drag and drop; per component defaults in the value column (e.g. axis defaults: sensors 2–4 true; cylinder two valves false).
- Disablers: Inspect and Discard disabled when option false; Position_2..4 disabled by respective availability params of the parent (`mc`); Valve_2 disabled by two-valves option.
- Per-installed-component override: Y_Axis sets the three sensor parameters false (one sensor remains); X_Axis sets sensors 2 and 3 to the option-inspect parameter of the root (via `mroot`), so toggling one option changes both the groups and the sensors.
- A path separator is a dot; `mc` navigates one level up, repeating `mc` goes further; `$name` reads a parameter. The result is visible in the project after saving, without refresh.
- Values on the project instance can be edited in the same editor; changes are reflected immediately.
**Acceptance:** Toggling the option on the root flips presence of Inspect, Discard and sensors Position_2 and Position_3 on X_Axis.

### ECT-018 Formula authoring assistance and function set `[ext]`
**Shall:** Seized Schematic shall provide a formula language with context navigation and a content assistant, covering the functions used in the tutorial.
**Details:**
- See the data model for keywords and collection functions. Content assist is triggered by a key chord after a partial path.
- Indices are zero based; list sizes via size; strings concatenated by plus; absolute names used for text derivations (substring between the root's name length and the component's name length minus one gives a short path); position within parent discipline components via index-of on the parent's discipline children plus one.
- Formulas must tolerate evaluation in the mechatronic tree where discipline-only context (`origin`) is null, e.g. return a placeholder text rather than an error.
- Type conversions: integer conversion of strings; replace-all for characters in strings (regex).
**Acceptance:** A formula using substring on the absolute name yields a shortened path string for a nested sensor.

### ECT-019 Text discipline definition `[later]`
**Shall:** Seized Schematic shall support defining a text discipline that generates a text document from the model, including the template/fragment resource splitting.
**Details:**
- Create an architecture library for the discipline (importing the text-discipline system library). Use the "New text discipline" wizard with a discipline name; it generates the required helper objects (parameter markers, file creation settings). Configure: image, comment, and on the configuration page the resource storage location (relative to the resources root), which makes all text blocks go into one file.
- Create a level-components unit with architecture components: Body (abstract, top-level, output type template file, sublevel Chapter); Chapter (abstract, not top, output fragment, sublevel Line); Line (abstract, fragment, none). Each has the discipline's base component as super class and an image.
- Resource splitting: break the target file into fragments from which the file can be rebuilt. Loop construct: a loop command over directly contained discipline components, a content command, and an end-loop command; parameter markers use the form hash-brace name. In the tutorial: Body = heading lines kept + a loop line; Chapter = heading parameter + loop line; Line = one list line with position and descriptor parameters.
- Importing the discipline architecture library into the modular system (Imported libraries editor, drag the library in). Create a discipline unit in the modular system; create concrete Body/Chapter/Line components referencing resource files. On resource assignment, parameters found in the files are auto-created in the parameter unit.
- Instantiation test: discipline components can be dragged into the project under the discipline root node and follow the same hierarchy rules.
**UI:** New text discipline wizard; discipline configuration editor (image, comment, configuration page with resource location); resource assignment panel.
**Acceptance:** Text components created from the three fragments produce the original header plus lines when instantiated manually.

### ECT-020 Linking a discipline to the mechatronic model and generating output `[later]`
**Shall:** Seized Schematic shall let discipline components be installed in mechatronic components and generate the discipline structure on demand.
**Details:**
- Install Body once and Chapter twice in Feeder (names ActuatorsChapter and SensorsChapter), set the heading parameter per chapter.
- Install Line in every non-abstract actuator and sensor (Valve, Cylinder, Pressure sensor, both position sensors). Line parameters by formula: Descriptor shows the root name plus the component's relative path; Pos is the 1-based position among its siblings of the parent discipline component.
- Command "Generate structure" (and "Generate structure and open") from the mechatronic node's pop-up menu (per discipline submenu) creates a parallel discipline tree and the output document; parameters in text resources are substituted.
- Display option "mechatronic component" in label decorations shows discipline components below the mechatronic ones; absolute name appears in square brackets in the discipline panel.
- Without plugs all lines end up under the first chapter (all listed as actuators); see plug/socket requirement.
**Acceptance:** Generation produces the body, two chapters and lines with substituted values.

### ECT-021 Non-functional structures with plug and socket parameters `[ext]`
**Shall:** Seized Schematic shall build discipline hierarchies that differ from the functional hierarchy using Plug and Socket parameters.
**Details:**
- Create parameters named Plug and Socket with types of the same names (picker or typed type name). Add Socket to Chapter, Plug to Line.
- Set socket values on chapters (Actuators, Sensors) and plug values on lines (Actuators for valve and cylinder lines; Sensors for pressure and both position sensor lines).
- Rules per data model: matching value attaches below; none means default placement; collection order or explicit position decides sibling order.
- Values may be formulas, so any structure can be derived.
**Acceptance:** Generated list puts valve and cylinder lines in the first chapter and sensor lines in the second.

### ECT-022 Schematic discipline preparation and settings `[later]`
**Shall:** Seized Schematic shall support generating schematics through a CAD macro-based discipline and provide the associated preparation and settings.
**Details:**
- Folder structure under the resources root (a subfolder per CAD discipline, e.g. `ECAD/Tutorial/<tool>`), registered through the global resource-path setting; subfolders chosen in settings.
- External CAD preparation: set the CAD's template and macro directories to the tutorial folder; restore the sample project under a new name; copy it once as header-data-only *template project* (backed up into the macro folder, ideally the macro path variable), once fully as *macro project* (project type set to macro project); create a *basic project* (macro template) from the macro project.
- Settings in Seized Schematic: Disciplines > schematic: path of macros; path to the CAD executable; macro project template file (restart may be needed if the pre-filled path differs).
- Model variables (unified names so imports agree): parameter names for location designation, report, function designation, page number, sub page number.
- Libraries needed: the discipline's UI library plus the mechatronic architecture and modular system libraries (import the reference library files if missing; three cases: model empty, only mechatronic present, only UI library present). Import the UI library into the modular system using the library finder; save before opening other objects.
**Acceptance:** Settings validate; the tutorial path variables resolve.

### ECT-023 Building schematic macros for configurator use `[later]`
**Shall:** Seized Schematic shall define how a reference schematic is decomposed into macros whose placeholders the configurator fills.
**Details:**
- Copy the sensors page twice: one copy becomes the *page window macro* (all sensors deleted), the other becomes the *sensor fragments macro source* (duplicates, PLC inputs and supply lines deleted, one of each sensor type kept). Copies keep traceability to the original for later sync.
- Page window macro: insert text objects `#<Socket:InputN>` (ascending N) above each PLC input; a macro may contain several sockets but at most one plug. Replace function texts of inputs by `<FunctiontextN>`. Insert a *placeholder object* around supply lines and inputs; "adopt variables" fills the variable table; add the page description property with variable `<PageDescription>`; remove socket variable entries (so duplicate objects are not auto-created); also clear them on the values tab. Create a *macro box* enclosing the symbols with the anchor of the placeholder inside; name `Page\Page`; show macro file name property. Umlauts are not allowed in names.
- Sensor fragments: copy the chosen sockets and paste at the same position (align with coordinate keys), change text to `#<Plug:IP>`; displayed device tag set to `<DT>` on each sensor (ignore the syntax-check warning each time); add placeholder objects per sensor, adopt variables, remove the plug variable; macro boxes around each sensor with its plug, anchor inside, named `PLC_Inputs\Sensor_Inductive`, `…\Sensor_optical`, `…\Sensor_Pressure`. A folder prefix in the macro name produces a unit of that name on mass import.
- Final: "generate macros automatically" with overwrite-existing and whole-project options; macros land in subfolders `Page` and `PLC_Inputs` of the macro folder.
**Acceptance:** The three sensor macros and the page macro files exist and contain the described markers.

### ECT-024 Mass import of macros as discipline components `[later]`
**Shall:** Seized Schematic shall create discipline components from a folder of macros in one step.
**Details:**
- Create unit ECAD with subunit Schematic; add a schematic component, assign the template project as resource (this also creates the parameter unit with function designation, location designation, supplementary project fields, report, script, script arguments; names follow model variables).
- On the ECAD unit run *Create Model from Resources*: choose source folder; the wizard lists files; deselect non-macro files; assign class Page to the page macro; finish creates units from folders (Page, PLC_Inputs) with components and adopted parameters.
- Add a missing String parameter for page number; create abstract page component with the structure parameters (function designation, location designation, page description, page number) and make Page derive from it. Result list: eight function-text parameters (String), eight input sockets (Socket type), plus inherited ones. Each sensor has a String device tag parameter and a Plug parameter named IP. Parameter ordering in editors is alphabetical but can be moved up/down.
- Test: instantiate in the project under the discipline root following the hierarchy.
**Acceptance:** After import the Page component lists Functiontext1..8 and Input1..8 with correct types.

### ECT-025 Generating a schematic from the mechatronic model; formulas for plugs and sockets `[later]`
**Shall:** Seized Schematic shall generate a schematic from mechatronic components and support computed plug/socket values that avoid gaps and empty pages.
**Details:**
- Install the Schematic once and the Page twice (named PLC_Sensors_1_8 and PLC_Sensors_9_16) in Feeder; install the three sensor macros in the matching sensors. Running "generate structure" without values reports an error because plugs cannot be matched.
- Fixed values step: number sensor plugs from I0.0 upward in STEP 7 notation and set page sockets to I0.0–I0.7 and I1.0–I1.7. Result: one page with 8 sensors and one with 2; the schematic opens in the CAD tool; removing the Inspect group leaves gaps because plug values are fixed.
- Formula step: abstract sensor (fragment super class) with parameters IP, DT, Sensors, Functiontext. Sensors = recursive collection of all abstract-sensor descendants; IP = 'I' + index/8 + '.' + index mod 8; DT = 'S' + (index+1); Functiontext = shortened absolute name with dots replaced by spaces. Abstract page gets a Page number parameter (position of the page among all pages), page description = own name, page sockets Input1..8 = 'I' + page + '.0'..'.7'. Page function texts use the nth discipline child's function text if it exists, else empty text.
- Disabler on the second page: disabled unless the number of sensors exceeds eight.
- Test outcomes: with Inspect disabled, first page has 7 sensors, second page has none and is removed; device tags and function texts show <null> until formulas are set.
- Final tests: with option true there are 2 pages (8 and 2 sensors) with correct tags/texts; with false, sensors placed without gaps and the empty page is gone.
**UI:** Pop-up commands on discipline root: generate structure, generate and open, open schematic.
**Acceptance:** With Inspect off, the generated project has one page and no gaps.

### ECT-026 Upgrading the model to extension points and interfaces `[ext]`
**Shall:** Seized Schematic shall support extension points typed by interfaces so discipline libraries can be attached to a finished configuration.
**Details:**
- Concept: only components implementing the slot's interface and visible through imported libraries are inserted; counts via cardinality and selection formula; insertion triggered by update. Benefits: slim mechatronic model; discipline libraries evolve independently; advantage grows with model size.
- Procedure: delete the project first (changing a modular system under existing instances can invalidate them); extend the architecture with a generic abstract *Function* component (image) that may be installed in itself and in all other levels (level configuration editor + finder); create an interface library (importing the base library), names conventionally begin with I: schematic, schematic page, sensor, mechanical sensor, pressure/inductive/optical sensor interfaces; import it into the modular system.
- Extension point definition via placeholder in the Feeder: name, type via interface finder, number (`0..1`), extension-point flag, selection formula (`1`). Schematic pages: number left as `*`, selection formula computes ceil(sensor count / 8) using a collection parameter that gathers interface-typed children. Sensors: extension points per macro type (0..1, formula 1) placed in the position and pressure sensors; the sensor parameters move into the capsules, so they are deleted from the abstract position sensor. Mechanical sensors implement the mechanical-sensor interface.
- Note: number = overall maximum; selection formula = actual count.
- Test: new project with only the modular system; CAD library not yet present; with option off nothing visible; import the library; update extension points; generate; pages/sensors counts: one page + seven sensors (option off), two pages with 8 and 2 sensors (option on). Hidden extension points are filled but ignored. Suggested filter hides non-active objects and categories of unused disciplines.
**Acceptance:** After importing the discipline library and updating, extension points hold the expected component counts.

### ECT-027 Discipline libraries and encapsulation `[ext]`
**Shall:** Seized Schematic shall support moving discipline components into their own library and encapsulating them in mechatronic capsules.
**Details:**
- Create a discipline library importing the system CAD library, the architecture library and the interface library. Move the discipline unit by temporarily making the new library visible in the modular system (import, save, drag the unit, remove the import, save).
- Reason for capsules: mass imports followed by manual formulas lose formulas when a macro changes and is re-synchronised. In a capsule the same parameters are created and carry formulas; the discipline component's parameters just refer to the same-named interface parameters; after sync only the references must be recreated.
- Create a mechatronic unit structure in the discipline library (Mechatronic with Page, Schematic, PLC_Inputs). Create capsule components (type Function): schematic capsule (interface schematic; drag in the discipline component; select all parameters; command "add interface parameter" creates same-named parameters and references), page capsule (interface schematic page), sensor capsules (specific sensor interface plus general sensor interface so the total can be counted).
- Page parameter conflict: a parameter inherited as Page would clash with the component name in the capsule; rename it to PageNo and switch its type to Integer.
- Modified formulas: capsule schematic: function designation = parent's; the Feeder gets a function-designation String parameter with fixed text. Page capsule: function texts derived from sensors collection with index = pageNo*8 + k; inputs 'I' + pageNo + '.k'; description 'PLC_Sensors_' + first + '_' + last; PageNo = page number − 1; page number = index among schematic-page interface siblings + 1. Sensor capsules: DT, function text, IP computed from index in the sensor-interface collection; Sensors = recursive collection of sensor interface.
**Acceptance:** Re-synchronising a macro preserves capsule formulas.

### ECT-028 Actions and form UI for library import and extension update `[ext]`
**Shall:** Seized Schematic shall let model authors expose buttons in a form UI that run framework commands.
**Details:**
- An Actions unit; an *import library command* with execute method taking the root object and a list of library names, language sequence, running import-libraries then save-object.
- An *update extension points* selection action named visibly "Update Extension Points", selected object type Component, sequence: start formula cache, update extensions, stop formula cache, save.
- Form UI authored in XML in the UI-configuration editor (source tab) of the component: form title and id; lines containing a label with font spec (name-size-style), a gap with horizontal pixel size, an input with a receiver formula referring to a parameter and type check box, and action elements (name of action or command, arguments formula, type button or link, text).
- Example form: header "Feeder configuration", check box bound to the inspect-option parameter with label "Add workpiece inspection", button "Import … discipline" with a list argument, button "Update extensions".
- The default value for the option parameter is set false in its formula page so the check box is initially unticked.
- Form UIs are opened from the component's pop-up menu (Form-UIs submenu); saving the form UI persists changes.
- Test flow: create project without discipline library; configure; press import button (libraries editor shows new import); press update; generate; toggle option; update again.
**UI:** Form UI editor and runtime panel.
**Acceptance:** Pressing the import then update buttons fills the extension points.

### ECT-029 3D panel layout discipline model `[later]`
**Shall:** Seized Schematic shall support an enclosure-layout discipline driven by the same plug/socket mechanism and a parts catalog.
**Details:**
- Prerequisites: same-version compatibility between the configurator and the panel-layout module; the template project for the root (a shipped base project) copied into the macro folder; resource-path setting; setting the macro project template and executable. Parts data imported from exchange packages into the parts database (option: only add new records).
- Library import: discipline UI library into the modular system.
- Unit structure: ECAD unit with a subunit for the discipline. Root component: a schematic-type discipline component with the base project as resource (the only resource-bearing one; the others reference 3D macros of the parts database).
- Parameter set (in the ECAD parameter unit): Coordinate; CoordinateMap (e.g. map with x and y pairs); DeviceTag; Dimension (list of length, or length and angle, or length and width); DT_Code and DT_Counter (String, parts of device tag); EPN (part number); Id (mounting surface identifier); Mate (list: source handle, destination mounting point, distance); MateMap (map with src, dest, dx, dy, dz, angle); Plug; Position (String: attach order, larger = later); Socket; Width (Double, from parts data).
- Abstract components: cable duct (super class wire duct; Coordinate, Dimension, EPN, Id, Plug), device (super class device; carries nine parameters: coordinate, device tag, the two tag-part strings, part number, mate, plug, position and width), terminal (device super; Coordinate, EPN, Plug, Position).
- Concrete components with plug/socket chain: layout space (socket Enclosure) → enclosure (EPN, plug Enclosure, socket EnclosureMounted) → mounting panel (Id, plug EnclosureMounted, socket MP_Plane) → front mounting plane (Id, plug MP_Plane, socket PlaneMounted) → wire ducts 30x40 and 30x60 (EPN, dimension, plug PlaneMounted) and mounting rail (device tag code MR with counter, socket = code + counter) → power supply (code T), PLC (code Q), digital input card (code T; mate shifted by a distance) with plug = mounting rail name and Position 100/200/300 → end bracket (plug second rail) and terminal clamp (plug second rail, Position 300).
- Formulas: mounting-rail counter = index of itself among same-type mechatronic children of the parent +1; device counters = index among discipline-sibling devices of a type + 1, guarded by `origin` null-check with a marker text '**Calculation is performed only in discipline structure**' otherwise; device tag = code + counter; width via a parts-database query on part number and field. Tip: if more fields are needed, convert the parts database to SQL and embed SQL queries.
- Equal plug values attach in mechatronic collection order, or in Position order (tutorial demonstrates both).
- Test: drag the root onto project, layout space onto it, then enclosure, panel, plane, duct, rail and a terminal — permitted per hierarchy.
**Acceptance:** Manual instantiation of the chain succeeds; an out-of-order drop is refused.

### ECT-030 Placing panel components from the mechatronic model `[later]`
**Shall:** Seized Schematic shall install panel discipline components into mechatronic components and place them by coordinates, mates and formulas.
**Details:**
- Placement of installs: station gets root, layout space, enclosure, mounting panel, front plane, two 30x60 ducts (left, right), three 30x40 ducts (top, middle, bottom), two rails (top, bottom), power supply, PLC, four end brackets, three terminals (L1, N, PE); each digital-input function unit gets one input card (axis gets two); sensors get terminals (inductive and optical: three named X1L+, X1M1, Input; pressure: two named X1L+, Input).
- Disabler on the second axis input card: not (number of active sensors under parent > 2).
- Coordinates: zero point of mounting panel is lower left; ducts/rails handles are lower left corner and coordinates measure from zero to handle; ducts rotate around handle (side ducts 90 degrees). Devices and terminals on rails are measured from the rail centre line start to the handle. Example values: side ducts (60,25), (449,25); top, middle, bottom ducts at y = 405, 195, 25 with x = 60; rails y = 302.5 and 112.5; devices have 20 mm gap from left; a gap equal to the PLC width separates the supply terminals from sensor terminals via Mate formula (source handle M4, destination M2, distance read by selecting the PLC by its part number from the mechatronic children and taking its width). End brackets' Position values 100, 200 (+ mate), 400 order the rail.
- Generate: set the inspect option true, save, run "generate panel structure", then "generate and open". Outputs: top rail: power supply, PLC, 7 input modules; bottom rail: 4 end brackets, 3 supply terminals, 30 sensor terminals. Option false: 5 input modules, 20 sensor terminals. The layout space element opens in the CAD tool.
**Acceptance:** Counts above are reproduced for both option states.

### ECT-031 Import-driven project generation: formats and wizard `[later]`
**Shall:** Seized Schematic shall create or modify configurations by importing canonical, XML, CSV or spreadsheet files via a wizard.
**Details:**
- All inputs are converted to the canonical import format internally; some use default templates.
- Canonical file: header, root, a project element (name — overridden by wizard-provided name, save flag — only effective for command-driven import, saves immediately), libraries (strings naming the modular system), and object elements (name, type-class qualified name) creating components; nested objects address child components.
- XML import: the object-tree XML plus a scheme (XSLT) file that maps it to canonical; plain objects can use a shipped no-template scheme.
- Wizard path: File > Import > Project > Import. Page fields: source file (browse; filter by type), scheme file (for XML), customer-scheme drop-down for CSV/Excel (shipped defaults or custom), template file (optional), "create new project" check with name, or select an existing project from the list.
- Requirements: libraries (architecture and modular system) present; an existing same-name project must be deleted before creating it again.
- Results: new configuration with always-installed components; an empty placeholder where a placeholder exists; a component disabled until its placeholder is filled stays inactive.
**UI:** Import wizard (select page with import type, import-file page).
**Acceptance:** Importing a one-object file creates the Feeder project with Insert, Move, Store and an empty Inspect placeholder.

### ECT-032 Placing components on placeholders and extension points by import `[later]`
**Shall:** Seized Schematic shall place components on placeholders and update extension points when importing into an existing configuration.
**Details:**
- Nested object element inside the target object places the component on a suitable placeholder (e.g. Inspect into the Feeder's placeholder). A previously fixed install (Orientation inspector) turns into an extension point; the dependent disabled component (Discard) becomes active.
- Extension update attribute: *one level* updates only the extension points of the placed component; *all levels* also those below; values name the mode. With one level the placed Orientation inspector gets its extension point filled but its own sensor extension point stays empty; with all levels the optical position sensor is placed too. Re-importing requires removing the earlier component first.
- For an existing project: untick "create new project" and pick the project.
- Both canonical and XML variants are supported (XML via scheme).
- Visibility of placeholders, extension points and inactive items follows the project catalog filter.
**Acceptance:** All-levels import yields Orientation inspector and optical position sensor placed.

### ECT-033 Parameter value import from CSV or spreadsheet `[later]`
**Shall:** Seized Schematic shall import parameter values into components from tabular files using transformation schemes and a template.
**Details:**
- Tabular layout: no column headers; header block delimited by a cell reading the start-marker text and ending at the row with an end marker; subsequent rows: A = parameter name, B = value, C = type. Excel and CSV are interchangeable with the same scheme/template.
- Conversion: scheme produces a fragment inserted in the template at the fragment marker; the template names the project, libraries and target component (the Feeder) around the fragment marker.
- Shipped schemes: *Parameter* (name/value pairs, all values imported as strings), *KeyValue* (fills a Map parameter with the pairs).
- Observed behaviour with the default scheme: every value quoted as string; boolean parameter receives 'true' (not a valid Boolean) so result is false; integer/double parameters show formula errors; Map parameter stays null; string parameter OK.
- Custom scheme: copy the shipped scheme, add the third column as a type attribute on the parameter element; select "Customer scheme" and its file. Result: values with proper types.
- Key-value import: selecting the KeyValue scheme fills the Map parameter with entries from columns A and B.
- Wizard fields as above, plus Excel file filter.
**Acceptance:** With the typed scheme, Boolean/Integer/Double/String parameters show correct typed values.

### ECT-034 Importing through an action; data back-end note `[later]`
**Shall:** Seized Schematic shall allow the same import to be triggered from a form UI link instead of the wizard.
**Details:**
- Define an Actions unit and an action with a run method (class method, sequence language) with arguments: scheme path, template path, project or object, CSV path, delimiter. It calls the import-CSV framework command whose overload takes those five values.
- Form UI on the Feeder component (id import): two links, each with the action name and a list-formula argument (scheme path, template path, csv path, delimiter semicolon, this): one for key-value import (shipped scheme) and one for typed single values (custom scheme). Backslashes doubled in strings. The UI becomes available as soon as saved; open it in the project component and click a link; verify in the parameter editor.
- Tutorial preparation: unpack the import resources into the resources folder with subfolders CSV, EOX, IMX, XML, XSL; put the sample model file into the model folder; the startup configuration's data back-end connection URL is switched from the writable default to the tutorial model opened read-only, so tutorial runs never alter it. Minimum stand-alone version applies.
**Acceptance:** Clicking the first link fills the Map parameter; the second sets typed values.

### ECT-035 Job server installation and settings `[later]`
**Shall:** Seized Schematic shall support running generation unattended on a job server with workers.
**Details:**
- Based on the stand-alone installation extended with plug-ins, extra startup-file entries and settings (follow the server-with-worker installation procedure).
- Folder structure under the job resources: EOX, error, IMX, input, JMX, jobs, output.
- Settings: back-end model file chosen at start (open read-only unchecked), job server > worker: folder holding job definition files (the "jobs" folder), maximum number of parallel jobs (tutorial: 1).
- Task overview of tutorial: install, file-triggered config creation, extended IMX placing components, web-service-triggered creation, key-value transfer by POST parameters. Used for long-running concurrent processes such as creating a configuration and then schematics.
**Acceptance:** Worker starts and lists job definitions found in the jobs folder.

### ECT-036 Job definition file format `[later]`
**Shall:** Seized Schematic shall read job definitions from XML files describing trigger and actions.
**Details:**
- Root element has name and model (path relative to the job resources, selecting the base model for the job) and an XInclude namespace.
- Triggers: *file trigger* (failed folder, incoming folder, output folder, file-name filter e.g. `*.imx`); *web-service trigger* (failed folder, output folder; no incoming folder).
- Actions: ordered list; each names a command or user action and an argument formula. Trigger variables in formulas: path of the triggering file, URL parameters collection (named parameters, e.g. a path to an IMX file), the output folder, an additional-results directory (output folder + a results subfolder, with a per-job time-stamped directory).
- Used commands: import canonical file; export model file with target path and a list of project names; mark file for download (makes a link in the job status view); user action receiving all URL parameters as a Map.
- Example sequence: Job1 = import; Job2 = import + export to a fixed folder; Job4 = web trigger with import, export to results, mark download; Job5 = base model replaced by the generated model, a user action setting a Map parameter, export, mark download.
- Job definitions in the folder are all offered to the worker; remove superseded copies from it.
**Acceptance:** A malformed job definition is reported on the worker page; a valid one is listed.

### ECT-037 Job server operation views `[later]`
**Shall:** Seized Schematic shall provide views to run and monitor jobs.
**Details:**
- Workers page: per worker an expandable entry listing job definitions and their details; buttons start worker, stop worker, update job definitions.
- Jobs page: all jobs with names, status (green check for success), worker address, and a details link opening an external browser job status page with the file list and a download link; download dialog saves the exported file.
- Triggering: file trigger fires as soon as the worker is running and a matching file appears in the incoming folder; web trigger exposes a "post job" URL per definition (host, port, `jobs/request/<definition>`), called from a browser with query parameters (name=value joined by &).
- Result directories are time-stamped job folders under the output folder.
**Acceptance:** Dropping a file into the incoming folder produces a green job and an exported file.

### ECT-038 Job scenarios and key-value transfer via web request `[later]`
**Shall:** Seized Schematic shall support the five tutorial scenarios as automated regression examples of job behaviour.
**Details:**
- Test 1: import creates a configuration inside the job's model but nothing is persisted outside; Test 2: adding export writes `Feeder` model file to a fixed folder; opening it read-only in a stand-alone instance shows the project with the placeholder empty.
- Test 3: modify only the imported file (nested Inspect object with all-levels extension update) and reuse the definition; result has Inspect, Orientation inspector and optical position sensor placed.
- Test 4: web trigger with a URL query giving the IMX path; result downloadable; file also stored in the job output directory.
- Test 5: create a user action (Actions unit, name e.g. set Feeder parameter map) with a Java-language run method taking a Map argument. The code resolves the Feeder instance by absolute path, fetches the Map parameter, writes the pairs as a literal formula, then saves changes. Download the Test 4 result as new base model, open it writable, add the action, point the job's model at it, replace the import action with the user action taking the URL parameters. Example URL query with five pairs (EAN, Weight, MaxSpeed, MaxFunctiongroups, Option) ends up as map entries in the station's Map parameter.
**Acceptance:** The Map parameter of the generated Feeder holds all five pairs.
