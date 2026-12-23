# Configurator: Concepts, Workbench and Job Server Overview

## Overview
The Seized Schematic configurator is a model-based, rule- and formula-driven engine that generates complete project documentation (schematics, 3D layouts, text documents, PLC code, parts lists) for a machine or plant from a reusable, library-based "modular system" plus a small set of order-specific parameter values. This area specifies the conceptual foundations (object-oriented component model, parameters, formulas, disablers, level configuration, plug-socket linking, IO generation, development and configuration methods), the configurator workbench (views, editors, perspectives, finder, filter, support-report export) and the job server that runs long generation tasks asynchronously on one or more workers. It is an optional layer on top of the core E-CAD: the configurator drives the CAD, parts, text and PLC generators through "commands" and "actions" and never edits generated documents directly. Detailed areas (formula language, form UI tags, scripting API, import formats, administration settings, per-discipline generators) are specified elsewhere; this section gives the shared model and the workbench/job-server behavior they all rely on.

## Concepts and data model

### Core entities
| Entity | Description | Key attributes / rules |
|---|---|---|
| Model (information model) | All modeled contexts and stored data of the configurator. | Persisted in a database or in a model exchange file; organised into assemblies. |
| Assembly | Organisational unit of the model. | Kind is either project or library. |
| Library | Reusable assembly holding classes (components, units, parameters, interfaces, actions, resources). | May import other libraries; imported libraries form the project's visible scope. |
| System library | Library shipped with Seized Schematic that provides base classes and integration hooks for connected systems (CAD, PLC, text, etc.). | Read-only for users; contains the root superclasses (for example the mechatronic component class, wiring diagram, page). |
| Project | Assembly holding the configuration of one machine/plant: instances of library components with concrete parameter values. | Sees only objects of libraries it imports. |
| Modular system | The sum of all libraries a project may use. | Defined by the set of libraries visible above the project level. |
| Class vs instance | Class = library definition; instance = occurrence in a project. | Instances are uniquely identified (for example by device tag). |
| Superclass / inheritance | A class inherits parameters, values and formulas of its superclass. | Change in the superclass propagates to all derived classes. |
| Component | Encapsulated unit of one or more logically related objects exposing interfaces. | Black box; interaction only via parameters. |
| Parameter | Interface element of a component. | name (string), type (parameter type), value, comment. Standard value types: Boolean, Integer, Real, String. |
| Mechatronic component | Discipline-neutral, functional component. | Nested freely subject to level configuration; carries parameters and installed discipline components; derives ultimately from the mechatronic component system class. |
| Discipline component | Component bound to one engineering discipline (schematics, 3D layout, text, PLC, parts/BOM, ...). | References resources (macros, project templates, function blocks, text fragments) instead of containing the content itself. |
| Level component | Mechatronic component representing a hierarchy level (machine, station, function...). | Only legal directly below the mechatronic component in the inheritance tree. |
| Level configuration | Table of permitted nesting relations between level components. | Enforced in library development and in project instantiation. |
| Disabler | Per-component boolean formula that switches the component off in a project. | Evaluated only in projects (not in libraries). |
| Placeholder | Slot on a component into which components of a given type are instantiated during configuration. | Type constraint and multiplicity (for example 0..1, 1..n). |
| Extension point (interface) | Formal interface hierarchy independent of implementation. | A class may implement several interfaces; interface membership can be used to select all components having a set of parameters. |
| Plug / socket | Parameter types that link components by value. | Plug value references a socket; 1 socket : n plugs; 1 plug : 1 socket. |
| Command | Object with exactly one execute method. | Atomic, provided by system libraries. |
| Action | Link between UI and commands (selection action, sequence-of-commands action). | See ECC-023. |
| Job definition | XML file describing a job type for the job server. | name, model, trigger type, success/failure output folders, ordered actions/commands. |
| Job / worker / job server | Job = one execution of a job definition; worker executes jobs; server dispatches, tracks and presents them. | See ECC-040 to ECC-050. |

### Shared rules
- Formulas start with an equals sign; a parameter is referenced by a dollar sign followed by its name; `mc.` navigates to the parent mechatronic component; other navigation constructs reach any parameter in the structure.
- Values flow downward by derivation: a subcomponent parameter takes its value from a parent parameter via formula, from a default/initial value, or by direct entry. Pre-wired derivation keeps cross-discipline data (for example IO addresses) consistent between schematic and PLC code.
- Libraries are layered by reuse level: company-wide standard library (optionally with a prototype library of complete sample configurations), machine-type libraries, and project-special libraries. A component of one project's special library must not be usable in another project, and machine-type libraries are limited to that machine type.
- Generated project documents are never edited as a way to fix errors; the model or resources are corrected and the documents regenerated.

## Requirements

### ECC-001 Configurator purpose and operating modes `[later]`
**Shall:** Seized Schematic shall provide a configurator that builds machine/plant projects from library components, parameters and rules and generates the discipline documents from the resulting model.
**Details:**
- Two roles are supported: modular-system developer (builds libraries) and configurator/project engineer (builds projects from libraries).
- Developer workflow stages: decompose the machine functionally; identify common parts and variants; define component structure and top-level component; create architecture library (level components, level configuration, top-level component); create mechatronic library (units, parameter units, parameter types, parameters, components, variants via disabler, parameter assignment with values/formulas, installation of components, optional extension points and placeholders); create discipline libraries (import of discipline resources, parameters, values/formulas, interface extension, installation); create interface libraries; optionally automate.
- Configuration modes: interactive by drag and drop of components from the library into a project; interactive via a form UI; interactive via a graphical diagram editor; partially automated via import of partial configurations followed by form UI; fully automated via the job server. All finish with: instantiate components, import discipline libraries, update extension points, generate documents, run actions.
- Discipline components save either references to external content or the content itself; rules (parameters + methods) steer type and composition during configuration.
- Different user interfaces may be built for the same model (form-like pages, diagram, Gantt-like).
**Acceptance:** Create a library with two components and a project, drag one component into the project, set a parameter and run a generate action; the discipline document is produced.

### ECC-002 Object-oriented component model `[later]`
**Shall:** Seized Schematic shall model machines as classes and instances of encapsulated components with single/multiple inheritance of parameters, values and formulas.
**Details:**
- Class describes a set of objects with equal attributes, functionality and relations; instance is a concrete occurrence, uniquely identified.
- Superclass inheritance: derived classes inherit parameters (and their values/formulas) and may add their own (for example a phase-specific attribute only on one subclass). Editing a parameter name or value in a superclass propagates to derived classes.
- Components are black boxes; parameters are the only way to parameterise and connect them.
- Shared properties of similar components should be hoisted into a new common component from which the similar components are re-derived (rather than derived directly from the system base class).
**Acceptance:** Create motor superclass with a parameter; derive two classes; rename the parameter in the superclass; both show the new name.

### ECC-003 Parameter definition `[later]`
**Shall:** Seized Schematic shall define component interfaces as named, typed, commented parameters with values.
**Details:**
- Each parameter has name, type, value, comment. Value kinds include Boolean, Integer, Real (floating point), String; additional parameter types (for example plug, socket, connection-point types, discipline-specific types) are definable and carry a content form (for example string).
- A parameter value may be a literal or a formula; a null value is distinct from empty and is used by the IO generator to detect "not yet assigned".
- Parameters are grouped in units (structure for parameters).
**Acceptance:** Create Boolean, Integer, Real and String parameters with comments and read them back typed.

### ECC-004 Functional decomposition and mechatronic components `[later]`
**Shall:** Seized Schematic shall structure machines by function into a hierarchy of mechatronic components that reference discipline-specific content.
**Details:**
- Functional construction hierarchy replaces discipline-specific hierarchies (assembly, wiring, software) as the common structure; level names are company-defined (example: machine, function group, function unit).
- A mechatronic component bundles information of several disciplines (for example mechanics BOM, schematic fragment paths, PLC function block, monitoring) plus interdisciplinary relations; it is parameterised so one component covers many variants (actuator type, return mechanism, position monitoring).
- Discipline structures (BOM by assembly, schematics by device, software by function) are generated from the functional configuration by structure generators when unambiguous rules exist; discipline project documents may be structured differently from the functional hierarchy (customer-prescribed schematic structure, technical BOM structure) and the functional structure does not have to be mirrored inside the document.
- Reusable components are derived by analysing existing projects; variance is solved by parameters, decomposition and generalization (see ECC-019), not by copies.
- Separation of component development (discipline spanning, project-neutral) from configuration (project-specific); special project solutions are also encapsulated components.
- A mechatronic system combines mechanical, electronic and software parts; the configurator treats functional mechatronic components as the integration unit.
**Acceptance:** A gripper component with parameter "return via valve" generates valve entries in BOM, schematic and PLC outputs when true and none when false.

### ECC-005 Parameter value derivation and rule formulas `[later]`
**Shall:** Seized Schematic shall allow parameter values to be derived through formulas, defaults and initial values so that few top-level parameters drive many dependent ones.
**Details:**
- Derivation: values handed down to or through subcomponents; subcomponents may compute own values from received ones; initial (default) values pre-fill frequent variants.
- Formula syntax per Shared rules; formulas support arithmetic, if-then-else, calculation of device tags and IO addresses, and navigation through the whole structure (parent via `mc.`).
- Rules between mechatronic and discipline components are expressed solely through formulas and algorithms.
- Internal pre-wiring ensures identical IO addresses in schematic and PLC code from one parameter.
- Example: a subcomponent's article-number parameter is assigned from the parent's with a navigation formula.
**Acceptance:** Parent parameter B=2, child formula `=$A+mc.$B` with A=3 yields 5; changing B updates the child.

### ECC-006 Enable/disable (disabler) concept for variants `[later]`
**Shall:** Seized Schematic shall give every component a boolean disabler formula that excludes it from a configuration.
**Details:**
- Disabled components, and their discipline output, are omitted at generation; used to avoid extra variant components (for example one or two sensors depending on a monitoring parameter; a power-supply page present or absent via a Boolean in the parent).
- Disabler formulas typically navigate to the parent (`=mc.$flag`).
- Applies only within a project (configuration), not inside the library.
- Used for IO generation: unneeded controller terminals are disabled; the "maximum" principle: model all possible components, switch off those not needed.
**Acceptance:** Component with disabler `=mc.$withoutPLC` does not appear in the generated output when the parent parameter is true.

### ECC-007 Extension points, interfaces and placeholders `[later]`
**Shall:** Seized Schematic shall support interface components and placeholders to define optional, type-controlled composition.
**Details:**
- An interface defines a required set of parameters independent of any implementation; components may implement several interfaces (multiple interface inheritance). Interface membership allows selecting all components that have the parameters needed (for example place and station number for a location interface).
- Plain inheritance standardises parameters but also inherits implementation (formulas, methods); interfaces separate the two.
- A placeholder stands in for a concrete component; its type restricts installable components and its multiplicity (for example 0..1) restricts the count. Components are inserted during configuration by drag and drop, form UI or action; extension points are refreshed by an update action.
**Acceptance:** Placeholder with type T and multiplicity 0..1 rejects a second instance and rejects a component not of type T.

### ECC-008 Level configuration `[later]`
**Shall:** Seized Schematic shall let libraries define company-specific hierarchy levels and permitted nestings, enforced during development and configuration.
**Details:**
- Requirements: configurable levels, rules per level, enforcement in both modular system development and configuration, several level specifications managed within one model (different customers/industries use different levels).
- Level components are the direct subclasses of the mechatronic component; any component derived from a level component is a modular component.
- Level configuration lists allowed parent-to-child level relations (example: stations in machines, functions in stations, functions in functions, but no function directly in a machine).
- Violations are rejected both when nesting classes in a library and when instantiating in a project.
**Acceptance:** Attempt to install a function component directly under a machine; the operation is refused with a message.

### ECC-009 Libraries, projects, reuse levels and modular system `[later]`
**Shall:** Seized Schematic shall organise the model in assemblies (libraries and projects) with controlled visibility.
**Details:**
- A project sees only objects of libraries imported into it; the modular system of a project is the set of imported libraries.
- Reuse tiers per Shared rules: standard library, prototype library, machine-type libraries, project-special libraries; cross-project use of special libraries is prohibited by the methodology (soft rule, may be checked).
- System libraries are shipped, immutable and carry base classes for integrated systems.
- Team distribution: see ECC-022.
**Acceptance:** A project importing library A cannot pick components of library B in the finder.

### ECC-010 Model-driven, generator-based configuration philosophy `[later]`
**Shall:** Seized Schematic shall integrate external engineering systems through one central information model and generators, not point-to-point bridges.
**Details:**
- Each integrated system needs one additional interface (generator/importer) to the model; the model holds placeholders for resources and the relationships.
- Flow: functional configuration -> structure generators create discipline configurations -> system-specific generators create documents using referenced resources. While the modular system is still being built, discipline configurations may be created manually.
- Documents with errors are not edited; correct model or resources and regenerate (new document version each time).
- Rationale requirements: automation removes clerical errors, shortens turnaround, allows hardware and software to be configured in parallel, and enforces standards formalised once. Sequential engineering and reuse by copying (errors copied, no cross-project standard, duplicate development, costly commissioning/service) are the problems being addressed. Interdisciplinary dependencies mean a single variant decision affects BOM, fluid diagram, schematic and PLC code.
- Work is split into project-neutral development (modular systematics: concepts, programming directives, bus definitions) and project-specific configuration; special solutions are developed as encapsulated components. Configuration automation includes maintaining modular systematics, building generators and storing calculation formulas.
**Acceptance:** Changing one top-level parameter regenerates schematic, BOM and PLC outputs consistently without touching generated files.

### ECC-011 Discipline components and resource generation `[later]`
**Shall:** Seized Schematic shall store discipline-specific content as referenced resources attached to discipline components and generate documents from them.
**Details:**
- Examples of discipline components: wiring diagram (carries a basic project template resource), page (page macro resource), fragment, text fragment, PLC function block.
- Discipline components are installed into mechatronic components; their parameters are filled by values/formulas from the mechatronic level.
- Generation order for any discipline: first build the discipline structure from the functional structure (all objects of that discipline, arranged by the discipline's rules), then generate and optionally compile code/document for the target system.
- Resource-driven (bottom-up) and model-driven (top-down) development both end in the same structure (see ECC-019).
**Acceptance:** Installing a page-macro discipline component into a mechatronic component results in that page being created in the generated project.

### ECC-012 Plug-socket linking concept `[later]`
**Shall:** Seized Schematic shall link discipline components with a plug/socket parameter mechanism.
**Details:**
- Socket: reference point (for example on a schematic page) that accepts plugs; one socket accepts n plugs. Plug: parameter of plug type on a component (for example a schematic fragment) docking to exactly one socket. Assignment is by parameter value.
- Ordering: if plugs on one socket must be placed in a given order, add an order-number parameter (name configurable by a setting).
- Two resolution strategies: "names are sockets" (look for parents whose name equals plug value) and "names do not define sockets" (look for parents whose socket values equal plug value). Default: try the second first; if no socket value matches use the first.
- Level hierarchy of discipline components is respected in both strategies.
- Applicable to every discipline (components, function blocks, macros, text blocks).
**Acceptance:** Three fragments with plug value P and a page with socket value P are placed on that page in sort-order order.

### ECC-013 Schematic modularisation `[ext]`
**Shall:** Seized Schematic shall represent generated schematics as schematic, page and fragment objects.
**Details:**
- Schematic: one per project; framework for pages and fragments; represents the project in the CAD.
- Page: carries page properties (location, page number...) and fixed content (for example an input card).
- Fragment: smallest ECAD object, encapsulates a partial circuit; fragments may contain fragments (e.g. a reversing contactor circuit containing a brake fragment).
- Reusable whole pages require only parameterizable texts (device tags, voltages, frequencies); highly variable pages are split into an invariant page plus current-path fragments placed by plugs.
**Acceptance:** One page with two fragments placed via sockets generates a page with two current paths.

### ECC-014 Text-document modularisation `[ext]`
**Shall:** Seized Schematic shall generate text-based project documents from a base document with nested, parameterised text blocks.
**Details:**
- Applies to any text format (software sources, XML-based Word/Excel files, HTML, error-text files, BOMs, config files). Blocks (for example body, table, row) become library components; a row has parameters like number and text; a table contains rows; a body contains tables.
- Layout changes are made centrally in the block resources. Formatting is delegated to the original tool's format; the configurator only modularises.
**Acceptance:** Table with two row components yields an HTML table with two rows.

### ECC-015 Controller software modularisation `[ext]`
**Shall:** Seized Schematic shall generate plant-specific PLC software structure and code from the functional model.
**Details:**
- Output: program calls, instance blocks, symbol tables, for several target platforms (Siemens, CoDeSys-based, Phoenix, etc.); where possible automatic import and compile in the target tool.
- Two steps: structure from selected PLC discipline, then code generation.
**Acceptance:** Selecting a PLC discipline creates call and instance data for each enabled function block component.

### ECC-016 Controller modeling and bus hierarchy `[ext]`
**Shall:** Seized Schematic shall model controller topology as controllers, bus couplers and terminals with connection-point parameters.
**Details:**
- Connection point = input or output, one or more bits wide, modeled as a parameter whose type is the connection-point type.
- Component kinds: terminal (one or more connection points), bus coupler (terminals or other couplers beneath it; may have own connection points e.g. diagnostics), controller (as coupler plus CPU; may have fast on-board IO).
- All bus structures, whatever the real topology (line, ring), are modeled as a tree.
- Placement in the functional structure: central (all controller components below one root controller component; flexible, project-specific assignment) or distributed (controller components subordinate to the machine components they serve; preferred when uniquely assignable).
- Modeling must make all connection points available for every variant; unneeded terminals are disabled (see ECC-006). Company rules (address scheme, order of controller components, reserve points) must be representable; no user interaction should be required at configuration time.
- Addressing differs by manufacturer (start at 0 or 1, first connection point at next full byte); these are parameters. Address of each connection point is a formula based on the terminal start address, so any company scheme is possible; the generator records the address for wiring.
**Acceptance:** A terminal with 8 inputs and start address 4 gets addresses by formula; disabling it removes its addresses.

### ECC-017 Connection matching: type, bus type, effective range `[ext]`
**Shall:** Seized Schematic shall let the IO generator connect sensors/actuators to controller connection points only if type, bus type and effective range are compatible.
**Details:**
- Connection point type classifies mechanical, electrical and control attributes (example: binary 24 V input); one parameter type per connection kind (at least one for sensor inputs and one for actuator outputs).
- Bus type is an optional named category (example: powered-on-during-emergency-stop vs powered-off) on the outgoing side of the sensor/actuator and incoming side of terminal; not needed when only one bus type exists.
- Effective range = set of locations a controller component may serve (example grid of stations x upper/lower); ranges may overlap, in which case the generator chooses; omitted when all controllers cover the same range.
**Acceptance:** An actuator with bus type "off at emergency stop" is connected only to a terminal registering that bus type and whose range contains its location.

### ECC-018 IO generator actions `[ext]`
**Shall:** Seized Schematic shall provide IO generator actions to update, overwrite, reset and regenerate addresses and connections.
**Details:**
- Update: keep every address/connection with non-null value (manual or formula); create missing (null) ones; delete and recreate invalid connections (for example referencing addresses no longer present).
- Overwrite: assign addresses to all available connection points and connect to sensors/actuators, ignoring formula-given values.
- Reset: delete all addresses and connections not created by formula.
- Regenerate = reset followed by update.
- One run per configuration suffices; the process is fully automatic. Variants exist for addresses, connections and field bus structure.
**Acceptance:** After manual address on one point, update keeps it, reset clears it, regenerate reassigns automatically.

### ECC-019 Modular-system development methods and component refinement `[later]`
**Shall:** Seized Schematic shall support model-driven (top-down) and resource-driven (bottom-up) development of modular systems.
**Details:**
- Three modeling levels: mechatronic, discipline, document.
- Model-driven: model mechatronic components and parameters -> create/assign resources -> discipline components; test by generating a discipline structure and documents from a mechatronic configuration; iterate.
- Resource-driven: start from resources -> discipline components -> mechatronic components; test at the mechatronic configuration level.
- Goals: universal applicability (many variants) and simple configuration. Evolving principles: generalization (merge variants using a parameter such as installation angle) and decomposition (split into smaller reusable components, avoid redundancy). Too complex parameterisation suggests decomposition; too many components suggests generalization.
**Acceptance:** Two components differing only in angle are merged into one with an angle parameter; both generate the original outputs.

### ECC-020 Staged modular-system build-up `[later]`
**Shall:** Seized Schematic shall support the incremental development steps listed here without data migration.
**Details:**
- Start: system library imported; mechatronic components derived from the base class, freely nested, few string/integer parameters.
- Step inherit: shared parameters moved to a new common component and children re-derived (values like a common document-kind value inherit too).
- Step add discipline components: import discipline symbol library, create a wiring-diagram component holding the project template as resource, page components holding page macros, install them in the mechatronic components.
- Step switch on/off: Boolean parameter in the parent, disabler `=mc.$flag` on the child (for variant pages).
- Step placeholders: replace a fixed child with a placeholder (type, multiplicity 0..1) so it can be added on demand.
**Acceptance:** Run through the four steps on a sample power-supply model; outputs vary as specified.

### ECC-021 Configuration modes and automation levels `[later]`
**Shall:** Seized Schematic shall support manual, import-assisted, remote (web) and fully automated configuration.
**Details:**
- Expert manual: standard editors, drag and drop of instances.
- Non-expert manual: form UI for instantiation/parameterisation, optional graphical diagram for instantiation; all inputs validated; generation started by the user on the same machine.
- Import of partial configurations through a form UI adds them to an existing project base.
- Distributed users: a web front end serves the form UI; may configure only part of the plant; generation can be triggered by other parties; documents are generated on a central machine.
- Fully automated: a third-party system (for example ERP) submits a job definition request to the job server; workers create projects, import partial projects, instantiate and parameterise components, generate target documents; the server makes results available to the requester.
**Acceptance:** Submit a request to the job server and receive generated documents without opening the UI.

### ECC-022 Team support and model merging `[later]`
**Shall:** Seized Schematic shall allow parallel work at several sites, each holding a complete model, with merging via exchange files.
**Details:**
- Work areas change assemblies independently and apply changes to projects; changes are merged through model-exchange files (conflict handling is specified in the data exchange area).
**Acceptance:** Two sites change different components and merge; both changes are present.

### ECC-023 Commands and actions `[later]`
**Shall:** Seized Schematic shall provide atomic commands and UI actions that call them, including table-defined command sequences.
**Details:**
- Command: single execute method; commands are supplied by system libraries (examples: start/stop formula cache, save object). Fine granularity enables optimisation (reusing an active formula cache across commands).
- Action: UI-to-logic link. Selection action takes the set of selected objects. Attributes: image (icon in popup and optionally on the project explorer toolbar), applicable object class (action shown only for classes/instances of this type and subclasses), visibility in library and/or project, permitted selection count (examples 1, 1..2, 3..6, "+" meaning 1..n), popup path (slash separated), display name, occurs-in-project-toolbar (needs view reopen).
- Navigation: executing an action from the popup menu with the control key held jumps to the action definition.
- Free script actions: arbitrary script, but relations to commands are not navigable.
- Sequence selection action: command list in a table; relations to commands are modeled and navigable (alt-click); at runtime a script is generated from the sequence and executed as an ordinary selection action.
**Acceptance:** Define a sequence action with two commands, visible only on one class; right-click on an instance shows it and runs both commands in order.

### ECC-024 Form UI as XML description `[later]`
**Shall:** Seized Schematic shall store configuration user interfaces (form UIs) as XML documents editable in the workbench (see ECC-031); tags are specified in a separate area.
**Acceptance:** Open an XML form UI definition and render it to the user.

### ECC-025 Model storage and workbench start `[later]`
**Shall:** Seized Schematic shall persist the model in a database or exchange file and start the workbench in a defined perspective.
**Details:**
- Start: with no model configured, ask for the data basis (exchange file) and open the Engineering perspective; with a model configured, first start opens Engineering, later starts reopen the last used perspective.
- The window title shows the product version, any restriction on access rights, and the data management in use.
**Acceptance:** Restart after closing in the Project perspective reopens that perspective.

### ECC-026 Views `[later]`
**Shall:** Seized Schematic shall present the model through freely arrangeable views.
**Details:**
- A view shows a task-relevant section of the model in a suitable structure; the same object may appear in several views and edits in one view are applied to the model immediately and refreshed in others.
- Opened through a Window > Show view menu; can be dragged, docked beside/above, stacked, closed, resized, minimised and maximised (also by double-clicking the title).
- Each view may have its own toolbar; the workbench has also a global toolbar (global actions such as full-text search, save).
**Acceptance:** Rename an object in one view; the other view updates.

### ECC-027 Editors and their lifecycle `[later]`
**Shall:** Seized Schematic shall edit objects in editors following open, change, save, close.
**Details:**
- Opened by double-click or popup Open; edits stay pending until saved (asterisk marks dirty); save through File>Save, toolbar button or keyboard shortcut; closing without saving discards changes.
- Several editors can be stacked or tiled; only active one visible in a stack.
- Editor history: back/forward buttons on the global toolbar plus a drop-down list of recent editors.
- Internal structure: editor menu (page selector) and editor page area; selecting another page shows it below; pages can be pinned to show several at once.
**Acceptance:** Edit, close without saving, reopen: old value remains.

### ECC-028 Notes editor `[later]`
**Shall:** Seized Schematic shall let users attach plain text or word-processor documents as notes to objects.
**Details:**
- Add button opens a resource chooser; search path for notes is a discipline setting; selected notes are listed in a table and shown/editable below in a format-appropriate editor.
- File types not recognised as text can be added to the text content types in settings.
**Acceptance:** Attach a text note to a component and edit its content.

### ECC-029 XML editor for form UIs and diagram definitions `[later]`
**Shall:** Seized Schematic shall provide an XML editor with source and design views, syntax colouring and content assist.
**Details:**
- Source view: colouring by element class (tag names, attribute names, values, content) with colours configurable; content assist (Ctrl+Space) offers permitted tags at the cursor and inserts the closing tag when accepted; inside formulas it offers methods and parameters after a period; for pre-instantiated components `mc.$` lists the parent component's parameters; for attributes with predefined values (e.g. alignment: center, left, right) it lists them.
- Design view: tree table with left column elements/attributes/comments/processing instructions/text/CDATA each with a distinct symbol, right column value/content; all operations through the popup menu for the selected node.
**Acceptance:** Typing `<` then Ctrl+Space lists only tags valid in context.

### ECC-030 Perspectives `[later]`
**Shall:** Seized Schematic shall support perspectives as saved arrangements of views and editor area.
**Details:**
- Predefined: Engineering (all libraries and projects), Project (one selected project; the libraries view shows only libraries visible to that project), Synchronization, Job Server. Switch via icon, Window > Open Perspective, or project popup "Open Project Perspective > In current window". In the Project perspective a drop-down switches project.
- Users save custom perspectives (Window > Save Perspective As, requires a name); predefined ones can be redefined by saving under the same name.
- Last perspective is restored on next start.
- Crash recovery: holding Ctrl+Shift while starting (until the window appears), or while opening an editor, skips rebuilding the editor page and resets it to the attribute page next time; with several editors open the skip applies to the visible editor only.
**Acceptance:** Save custom perspective, restart, it is restored.

### ECC-031 Synchronization of views and editors `[later]`
**Shall:** Seized Schematic shall optionally link the selection in a view to the object of the active editor.
**Details:** A toggle button in the view turns synchronization on/off; when on, switching editors selects the corresponding object in the view.
**Acceptance:** With sync on, activating another editor moves the tree selection.

### ECC-032 Hyperlink navigation `[later]`
**Shall:** Seized Schematic shall navigate from inherited/referenced values to their definition.
**Details:** Fields showing values defined elsewhere (e.g. a formula in a project component defined in a library component) are highlighted; Alt+click on the highlighted field opens the editor of the defining library object. The same Alt+mouse gesture follows modeled links from command tables to commands.
**Acceptance:** Alt+click an inherited formula opens the library component editor.

### ECC-033 View filter `[later]`
**Shall:** Seized Schematic shall hide unwanted objects in a view via a dialog-defined, switchable, subtractive filter.
**Details:** Filter dialog and on/off toggle on the view toolbar; filters only remove objects; the view refreshes on confirm.
**Acceptance:** Enable a filter excluding type X; X objects disappear; disabling restores them.

### ECC-034 Finder dialog `[later]`
**Shall:** Seized Schematic shall provide a finder dialog to locate and insert existing model objects.
**Details:**
- Title depends on searched object type; function is the same.
- Fields: name (combo box with history), case sensitive, regular expression, expanded search options (name, unit, comment), Find.
- Empty criteria lists all objects of the current library. Result list sorted alphabetically, re-sortable by column: name, unit (absolute path), comment, type, meta type (type plus content form, e.g. a socket-type parameter with string content).
- Export writes parameters to CSV (optional column headings, optional open after export). OK adds the marked result(s), one or several, to the current editor; Cancel closes.
**Acceptance:** Regex search returns matches and the CSV export contains the five columns.

### ECC-035 Formula content assist `[later]`
**Shall:** Seized Schematic shall offer context-sensitive completion of parameters and methods in the formula editor.
**Details:** Invoked with Ctrl+Space; list depends on cursor position in the formula.
**Acceptance:** After `mc.` the list shows parent-level members.

### ECC-036 Support-report (quality feedback) export `[later]`
**Shall:** Seized Schematic shall let users produce a diagnostic report archive for support.
**Details:**
- Appears automatically before shutdown on an unhandled exception; otherwise manual via File > Export > Other > quality report.
- Recipient: vendor support address by default or when developer license; a configurable alternative address (model variable) for configuration-license installations.
- Attachments (each optional): complete model (default on; mind mail size limits), discipline resources if not stored internally (needs global resource path; default on), content of the plug-in drop-in folder (default on), recorded database queries (recorded only if enabled under data source settings; query, target, answer; readable only by support).
- Form: description of reproduction steps, priority Low (default)/Medium/High, target file and folder chooser, "add model" checkbox, wizard finish (manual) or save / send-by-mail (automatic; mail client opens and file must be attached manually).
- Archive naming includes priority and timestamp (e.g. Report_low_2008-08-14_18-23.zip); priority also in a details text file inside.
- Privacy: everything except the model is plain text and the user may unzip and remove content before sending.
**Acceptance:** Export with priority High creates a zip named with "high" and a details file stating priority.

### ECC-037 Information portal link `[later]`
**Shall:** Seized Schematic shall offer a menu entry opening the vendor-neutral online information site with full-text search over technical publications.
**Acceptance:** Menu entry opens the configured URL in a browser.

### ECC-038 Job server and worker architecture `[later]`
**Shall:** Seized Schematic shall provide a job server that dispatches asynchronous generation jobs to registered workers.
**Details:**
- Jobs are long-running processes or file generation on the basis of a model plus actions/commands.
- Server hosts a UI usable inside the workbench perspective or in a browser. A local worker is installed by default and registered; further (remote) workers register by address (alias URL setting); with several workers jobs are distributed.
- Server polls workers for status; each worker reports existing job definitions, pending, completed, aborted jobs.
- Local worker = workbench with worker plug-in on the server machine; remote worker = on another machine.
- Created files are shown for download or stored in an agreed folder.
- A worker may autostart (setting) and opens the job server perspective; UI language configurable.
**Acceptance:** Register a second worker; two queued jobs are distributed to both.

### ECC-039 Job definitions and triggers `[later]`
**Shall:** Seized Schematic shall execute jobs described by XML job definitions loaded by each worker.
**Details:**
- Worker setting: folder with job definitions; read once at start, re-read manually via server or worker UI.
- Definition contains: name, model name, trigger type (e.g. file extension), output folder for success and for failure, ordered action/command names.
- Triggers: file trigger (file with defined extension in incoming folder; multiple files processed oldest first, FIFO) and web-service trigger (parameters in the request URL).
- Definitions must be UTF-8 without BOM.
**Acceptance:** Drop two files into the incoming folder; they are processed in arrival order.

### ECC-040 Storing job results and retention `[later]`
**Shall:** Seized Schematic shall store job output in per-job folders and delete old output automatically.
**Details:**
- Success and failure go to different configured folders; per job a subfolder named by job name plus timestamp; project-instantiating jobs create a results folder with one subfolder per project; discipline output in subfolders named for the discipline.
- Job server opens the model read-only; to persist changes the job must run save command, export-model-exchange command and then mark-file-for-download; the commands are declared as actions in the job definition.
- A time-controlled service removes generated files and log entries older than 30 days (value is the clean-up days setting).
**Acceptance:** A 31-day-old job folder and its log entries are deleted.

### ECC-041 Job server perspective and worker control `[later]`
**Shall:** Seized Schematic shall provide a perspective with message log, console and progress views and start/stop buttons.
**Details:**
- Message log: server messages limited by time period or message count (settings). Console: additional messages. Progress: bar of the running operation.
- Server toolbar: start (scans configured folder for job definition files and executes), end (aborts running job at a safe point; restart begins from scratch).
- Worker toolbar: start worker (activate triggers), stop worker (abort at safe point; restart from beginning).
**Acceptance:** Stop a running job; after restart it begins from the first step.

### ECC-042 Job server UI: workers `[later]`
**Shall:** Seized Schematic shall list registered workers with status and job definitions.
**Details:**
- Same view in browser and workbench; navigation categories Workers, Logs, Jobs.
- Each worker tab shows status, name, address, definitions. Update-definitions button refreshes all workers (unreachable worker shown with temporary message); also refreshed on restart. Remove deletes a definition from a worker. Upload sends a definition to one worker (replaces same-named). Replace-definition button updates it on the server and distributes it to all workers that have the same-named definition.
- Status symbols: unavailable (after timeout, retry three times with one-second pauses before declaring), idle waiting, working, working with no free slots (no new jobs but undisturbed), working with lost server connection (waits to transmit results; shows text message; completed job states transmitted after next start).
**Acceptance:** Disconnect a worker; after three retries it is shown unavailable.

### ECC-043 Job definition consistency display `[later]`
**Shall:** Seized Schematic shall show per-definition details and flag differences and errors.
**Details:**
- Same-named definitions on different workers must be equal; a yellow marker flags differing content, the first being the reference and the difference marked with tooltip showing the expected value; a red marker flags errors that block execution (detail on click).
- Expanded details list the incoming folder, the base model, the success and failure output folders and the status page; network-path entries are rendered as links.
- Information is logged: erroneous definitions as errors, valid ones as details. If the CAD interface fails to initialise the related definition is disabled and the job marked.
**Acceptance:** Two workers with differing same-name definitions show a yellow marker.

### ECC-044 Job list, priorities and result data `[later]`
**Shall:** Seized Schematic shall present jobs with status, priority control and result detail.
**Details:**
- Columns: status, job name, definition, worker, available actions; footer shows retention days (job older than that removed). Default order newest first; filters on status, priority, name, definition, worker; page size 10/25/50/100.
- Statuses: Queued, Running, FinishedSuccessfully (files in agreed directory), FinishedInError (aborted, files in failed folder, e-mail to predefined addresses optionally including error log text), Cancelled (by user).
- Priority: every job starts at normal (FIFO). Actions: delete job; process with highest priority (nothing running: top; running job: directly below it, running job not aborted; others move down); next highest (just below existing highest-priority jobs); next lowest (to the end; others move up); open progress popup; open job log.
- Further job fields: unique id, name (file trigger: triggering file name while queued, then definition name plus timestamp; web trigger: a queued-name request parameter or none), list of downloadable files, detailed status text changeable by a command, free text.
- Scripts can add result data (nested map/list/string, serialised as JSON) shown in the browser; a status page template (HTML) allows customer-specific appearance.
**Acceptance:** Move a queued job to highest while another runs; it is next, and the running job continues.

### ECC-045 Logs and job logs `[later]`
**Shall:** Seized Schematic shall show server logs and per-job logs with severity colouring and filters.
**Details:**
- Newest first; server log grouped Today, This week, Older than a week; severity colours: information black, server start/stop green, error red, warning orange, detail light grey; severity checkboxes show/hide; time filter Today's jobs (auto-refresh) vs All logs; retention days shown; browser search for text.
- Job log opens in separate browser window with same colouring/filter.
- Log file: written during processing to console and file; on failure in a subfolder of the failed-jobs folder named after the job; on success in a subfolder of the output folder; notification e-mails link to this folder.
**Acceptance:** Hide warnings; orange rows disappear.

### ECC-046 Job server security `[later]`
**Shall:** Seized Schematic shall document and support restricting reachable job server URLs, with protection performed by an external reverse proxy.
**Details:**
- Server has no protection of its own; URL paths are enabled/disabled (text, variable, wildcard components).
- Status page needs job page path, static assets, job API path, download path; custom status page needs the custom HTML path; version display needs the version path; job creation needs the request paths per trigger name (page and API); administration page needs all URLs and should be limited to specific machines or users.
**Acceptance:** With only job-creation URLs enabled behind the proxy, administration paths return denied.

### ECC-047 Feature packaging `[later]`
**Shall:** Seized Schematic shall allow configurator features to be enabled by module.
**Details:** Modules: core configurator (libraries, components, architectures, formulas, form UIs, test configuration, project management, standard editors); text generation; form UI editor; job server; schematic generation; 3D layout generation; scripting. Productive use of configuration requires an appropriate entitlement (integration with licensing handled elsewhere).
**Acceptance:** Disabled module hides its menu entries.
