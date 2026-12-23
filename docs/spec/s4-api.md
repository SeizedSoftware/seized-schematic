# Extension API, Add-ins, Scripting and Remote Automation

## Overview
This area defines how Seized Schematic is extended and automated from outside its own user interface. It covers loadable add-in modules that contribute new commands, ribbon items and event handlers; a registry of named, parameterised **actions** that every ribbon button, command-line call, script and remote client goes through; a source-form scripting facility; headless ("offline") use of the engine from other programs; a remote-procedure service and an HTTP service for driving a running instance; programmatic access to the data model (projects, pages, macros, selection, properties) and to the layered settings store; and a catalogue of ready-made automatic actions (backup, check, export, import, print, renumber, generate, translate, and so on) that run without dialogs. Every functional feature of Seized Schematic that is reachable from a menu should be reachable through an action so that it can be scripted, scheduled or called from a build server.

## Concepts and data model

**Layers of the API**

| Layer | Contents | Notes |
|---|---|---|
| Framework | Add-in hosting, action registry, scripting, settings store, system messages, GUI helpers | Contains no electrical-engineering knowledge |
| Data model | Project, page, function, placement and all other stored objects, with properties | All lengths are stored in millimetres; coordinates follow the graphical coordinate system |
| Higher services | Backup, restore, reports, printing, labeling, parts management, export/import, numbering, checks | Command-line actions are thin wrappers over these services so both paths behave identically |
| Remote access | gRPC-style remoting, HTTP service, command line | Optional modules |

**Entities**
- **Add-in module**: a loadable unit with a defined lifecycle (register, unregister, init, init-GUI, exit). Holds any number of actions, GUI items, event handlers, verifications, interactions, message providers and XML processors.
- **Action**: identified by `name` plus an integer `overload priority`. A later registration with the same name and a higher priority overrides the earlier one. Accepts a calling context, returns success/failure.
- **Calling context**: ordered bag of named string parameters used for both input and output of an action. Typed specialisations may also carry a reference to a stored object.
- **Scheme**: a named, saved set of options (export scheme, check scheme, numbering scheme, filter scheme, and so on). One scheme in each family is "last used". Actions that accept a scheme name fall back to the last-used scheme when the parameter is absent.
- **Setting**: a typed leaf value in a tree, with an optional index (multi-valued settings), default value, allowed range and description.
- **Settings category**: company, workstation (station), user, project, plus an install category. Project settings live inside the project.
- **Selection set**: the objects currently selected by the user in the focused non-modal view.
- **Locking step**: a scope that must be opened by an offline program before data-model objects are touched.

**Rules shared by many requirements**
1. Parameter names of actions are case-insensitive; parameter values may be case-sensitive depending on meaning.
2. Booleans are passed as `0`/`1`. An empty-string value must never be passed; omit the parameter instead.
3. Lists of values use a numeric suffix on the parameter name (`page1`, `page2`, ... ) and companion parameters share the suffix.
4. Where an action takes a project and none is given, the project selected in the GUI is used. When run from a plain command line the project must be given (or an enclosing project-scoped action must be used), otherwise the call fails with an invalid-argument error.
5. If the named project is not open, the action opens it and closes it afterwards.
6. Errors inside operations are signalled by an exception-style failure that also writes a system message; the action returns failure.
7. Where a page selection can be given by explicit names, by selection identifiers, by a named page filter, or by an "active filter" flag, an explicit single name wins over everything else and the filter flag is then ignored.
8. Actions marked "interactive only" need a GUI main frame and a user.

## Requirements

### API-001 Extension architecture and API layering `[core]`
**Shall:** Seized Schematic shall expose a documented extension API split into a framework layer, a data-model layer and a higher-services layer, each usable by add-ins, scripts, offline programs and remote clients.
**Details:**
- The framework layer provides add-in hosting, action creation and invocation, system messages, settings management, GUI helpers and scripting. It carries no electrical knowledge.
- The data-model layer exposes projects, pages, functions, placements and all other stored objects. Every object derives from one common stored-object base type with its own property set. Logical and graphical information are not strictly separated: a page records both its functions (logical) and its placements (graphical). There is no "device" object grouping functions with equal device tag; devices are derived views.
- The higher-services layer holds capabilities not tied to a single object: backup of projects and master data, report generation, printing, labeling, parts management, import/export, numbering and so on.
- The documentation set shall consist of a task-oriented user guide (setting up, writing add-ins, using the engine from other programs, advanced topics) and a reference listing assemblies/modules, types, methods, properties, actions, events, interactions and XML converters. Documentation shall be viewable offline.
- API use from separate worker threads is unsupported unless the design explicitly makes it safe; the spec requires a single logical API thread and must state this in documentation.
**Acceptance:** A documentation build lists the three layers and every public type; a sample add-in compiles using only the framework layer.

### API-002 Add-in module contract and lifecycle `[core]`
**Shall:** Seized Schematic shall load add-in modules that implement a fixed lifecycle contract and may contribute actions, GUI items, verifications, interactions, messages and XML processors, and handle or raise application events.
**Details:**
- Lifecycle callbacks: (1) on-register, in which the module states whether it is to be loaded automatically on every start (default for a new module may be on); (2) on-unregister; (3) on-init, called after load without a GUI; (4) on-init-GUI, called when the main frame exists; (5) on-exit. Each returns success/failure; failure aborts loading of that module and records a system message.
- A module can contain any number of action implementations; each is discovered and registered automatically when the module is loaded.
- Modules may add ribbon buttons, change existing behaviour by overriding actions, and subscribe to or raise events.
- Because the application may run in quiet mode or be initialised by an offline program, lifecycle callbacks shall not open message boxes. Problems are reported by throwing a base-exception type or by adding an entry to the system-message list.
- A module must work in headless mode: GUI callbacks are skipped when no main frame exists.
**Acceptance:** A trivial module that logs each callback is loaded in GUI mode and in headless mode; the init-GUI callback runs only in GUI mode, and no dialog appears when started in quiet mode.

### API-003 Add-in packaging, naming and development support `[core]`
**Shall:** Seized Schematic shall define how an add-in is built, named and located, and shall ship project templates and build instructions for each supported extension language.
**Details:**
- Naming convention for add-in binaries: `<Company>.<AddinMarker>.<ProjectName>` plus the platform library suffix. The add-in and all its dependencies live in their own directory.
- Minimal tool chain: a text editor plus the standard compiler of the extension language must suffice; an IDE is optional. Documentation shall show building a library from a module source file and from a module plus action source file, with the required references to the framework (and base) libraries.
- Seized Schematic shall provide IDE project templates for "add-in" (references to framework and base libraries and a module source file), "action" (new item), and "offline application" (see API-016). Wizard-free manual setup (add references, set the host executable as debug startup program, copy the built library to the application's binary folder) shall be documented.
- Two API flavours may exist in parallel (older runtime and newer runtime); their binaries must not be mixed. A declaration of required runtime components (e.g. a web-hosting runtime for remoting/web service) and a compatibility rule shall be documented: major versions must match and the web runtime's patch level must not exceed the desktop runtime's. If the web runtime is missing the application still starts, but remoting and web service report an unavailable status via a system message when enabled.
- Debugging: because the launcher starts the real host executable as a child process, debuggers must attach to the child or start the host directly with the product variant parameter.
- Supported platform statement for the API must be documented (desktop OS versions tested).
**Acceptance:** Following the documented steps with only a compiler yields a library that, when loaded, appears in the add-in manager.

### API-004 Add-in manager: load, unload and register `[core]`
**Shall:** Seized Schematic shall provide a manager dialog and a command-line action to load, unload and register add-in modules.
**UI:** A dialog (reached from the interfaces menu, API sub-menu "Manage") lists registered modules with their file titles. Buttons: **Load** (file chooser for a module library; registers and loads it; it is then loaded on each start), **Unload** (selected module). A changed module (for example with a new action) must be unloaded and loaded again to take effect.
**Details:**
- Action parameters for module loading: *register* (module file name; relative names are resolved against the current working directory), *register-module* (register a module whose settings already exist so its services get created), *unregister* (file title as displayed, i.e. file name without path and extension), *unregister-internal* (same, but if unloading fails because of an error, the module is only removed from the registry).
- Two variants of the action exist if two runtime flavours are supported; each handles only its own flavour.
- Example: starting the application with the load action and a path registers the module without GUI.
- The system extensions that provide the manager (core API module and its GUI module) must be present.
**Acceptance:** Load a module via the command line, list it in the manager, unload it via the unregister parameter, and confirm its actions no longer resolve.

### API-005 Add-on package registration `[ext]`
**Shall:** Seized Schematic shall register and unregister add-on packages described by an installation descriptor file.
**Details:**
- Two actions (register, unregister), each taking either the add-on folder (for example a versioned directory) or the full path of the descriptor file; the two parameters are mutually exclusive alternatives.
- A startup option (see API-010) can automatically register newly installed add-ons at start-up (true/false).
**Acceptance:** Registering by folder and by descriptor path yields the same result; unregistering removes the add-on's contributions.

### API-006 Action registry and action implementation contract `[core]`
**Shall:** Seized Schematic shall maintain a registry of named actions with overload priority, where every ribbon command is bound to an action.
**Details:**
- An action is "a procedure that can be registered dynamically". Identity is (name, overload priority). Registering a name already present replaces the earlier action if its priority is higher or equal per documented rule; this allows an add-in to override a built-in action.
- Contract: *execute* (receives a calling context, returns bool success), *on-register* (sets the registered name and priority; returns bool), and an optional *action-properties* provider (documentation of parameters; separated into an optional capability in the newer API flavour).
- Actions are callable from the command line and may be assigned to new ribbon buttons.
- To find which action a ribbon button triggers: (a) subscribe to the action-start event for that button, or (b) after clicking, open the diagnostics dialog via a documented shortcut.
- Scripts may register actions as well (see API-014).
**Acceptance:** Two actions with the same name but different priorities are registered; the higher one is executed; removing it restores the lower one.

### API-007 Action calling context `[core]`
**Shall:** Seized Schematic shall pass action parameters and results through a calling context of named string parameters.
**Details:**
- Operations: add a parameter, read a parameter by name into a typed variable (missing parameter leaves the variable unchanged and reports not found).
- Input from the command line becomes string parameters with exactly the same spelling; returning data to the caller is done by adding parameters to the same context.
- A well-known result parameter, when set by an action, becomes the textual response body of web-service calls (see API-018).
- Specialised contexts carry an object reference (a stored object such as a project, macro box, function, connection or cabinet) instead of or in addition to text parameters; actions document which they accept. Typical use: update macros on a handed-in macro box, select a device for a function or connection, compute weight for a single cabinet.
- An action may modify the context during execution (for example insert resolved project IDs that are passed to nested actions). Re-using one context for another call is unsafe; callers must create a fresh context per call.
**Acceptance:** An action reads two parameters and returns a third; the caller reads the third. Re-using the context for a second call is documented as unsupported.

### API-008 Action enable state `[core]`
**Shall:** Seized Schematic shall let an action report whether it is currently enabled so that ribbon items bound to it are enabled or disabled accordingly.
**Details:**
- Optional capability on an action: *enabled(action name, context) -> bool*.
- A ribbon button is active only if its action is registered and reports enabled.
**Acceptance:** An action returning false disables its button; flipping the result and refreshing enables it.

### API-009 Calling actions programmatically `[core]`
**Shall:** Seized Schematic shall let code look up an action by name and execute it with a calling context.
**Details:**
- Find-by-name returns nothing if the action does not exist; the caller must check before executing.
- Execute returns bool success; failures may also produce system messages.
- A command-line interpreter facility shall execute a full textual action command (action name plus slash-prefixed parameters), optionally with a specialised object context.
- Output parameters are read from the same context after execution (for example part number, variant and part type of each selected part after a part-selection dialog).
**Acceptance:** Code looks up a registered action, runs it, reads a returned parameter; a non-existing name yields "not found".

### API-010 Command-line startup parameters `[core]`
**Shall:** Seized Schematic shall accept startup parameters on its executable that control UI visibility, settings source, license source, remote services, language, product variant and one optional action to run.
**Details:**
| Parameter | Effect |
|---|---|
| auto | Application exits after executing the command line (independent of dialog/frame display). |
| quiet | Dialog policy while the command line runs: 0 all dialogs, 1 none (default), 2 only selected ones such as progress bars. |
| no-license-dialog | Do not open the license dialog even if one would be needed. |
| no-user-rights-dialog | Do not open the rights dialog; if the rights check fails the application terminates. Otherwise shown on demand. |
| frame | Main-frame display state: hidden, normal/restore, minimised, maximised, current size, no-activate variants (the standard window-show states 0-9). |
| setup | Settings reset: default = reset user, station and company settings to installation defaults at file level and back up databases; "use current settings" (internal only); a single category name resets just that category with backup; a path resets everything below it and reloads it from the reference database (only if more than the category is given); a no-backup variant exists. |
| setup-restore | Restore settings from the last database backup: all categories, or one category. |
| station / company | Use the settings of another named station or company. |
| no-load-workspace | Do not load/restore a workspace. |
| no-splash | Suppress splash screen. |
| no-remoting | Do not start the remoting server (API-017). |
| server-port | Port of the remoting server, range 49152 to 65535; if omitted, first free port of that range; setting it explicitly is recommended. |
| language | GUI language for this session, e.g. `de_DE`; stored settings stay unchanged. |
| paths-scheme | Name of a directory-path scheme; unknown name falls back to the default scheme. |
| auto-register-addons | true/false: register newly installed add-ons at start (API-005). |
| license, return-license, request-offline-license, offline-license | Use or borrow a license described in a license definition file; return a borrowed license; create an offline borrow request; use a borrowed license after the confirmation was converted. |
| system-configuration | Name of a system-configuration scheme. |
| variant | Product variant to start (electrical, fluid, fluid management, 3D panel, pre-planning, viewer, configuration, harness, education, trial). |
| variant-shared-dir | Alternative to variant: directory of the product. |
| attach-debugger | Attach a debugger to the run. |
| web-service | Start HTTP service on given URL or port (API-018). |
| restart-on-crash | Restart after a crash. |
| use-last-opened-projects | 0 open none; 1 open last-used projects; 2 (default) open last-used only when no action is passed. |
| user | Select the user name for the session. |
| action name | The first argument without flag prefix is an action; all later flag-prefixed arguments are passed to it. |
- Flags use `/` or `-` prefix, form `/name:value`; values with spaces are quoted.
- When an action is passed, previously open projects are not re-opened by default.
- General parameters must precede the action name; only one action per command line.
- The default install location of the executable is documented, and examples shall be given for each of the above, including running with quiet/auto/hidden frame and a chosen server port.
**Acceptance:** Start with auto, quiet and hidden frame plus an export action: no window appears, the export file exists and the process ends with success.

### API-011 Command-line action invocation `[core]`
**Shall:** Seized Schematic shall let any registered action, including add-in and script actions, be started from the command line with parameters.
**Details:**
- Form: executable, general options, action name, then `/Param:value` pairs. Parameters arrive in the calling context as strings with identical spelling.
- Actions defined in a script can also be started this way and read the same parameters.
- Starting with an action suppresses automatic re-opening of previous projects (see API-010).
- Extending the command line is done only by registering new actions.
**Acceptance:** A custom action prints its three parameters; invoking it from the command line shows the values.

### API-012 Automatic (command-line) actions: common behaviour `[core]`
**Shall:** Seized Schematic shall provide automatic actions that perform a complete task with no dialogs and that share the same internal functionality as the corresponding service-layer API.
**Details:**
- Processing order: validate every parameter (does the named scheme exist, is the project available, ...), convert values to service-layer arguments, call the service, report result. Hence GUI, command-line and API calls behave identically; an automatic action offers all or a subset of the service's options.
- Typical covered tasks: backup and restore projects and master data, compress, import, export, device list, parts list, connection and cable generation, search, edit/open, print, translate, check, labeling, selection queries.
- General rules: (1) project parameter omitted means the selected project, but on a bare command line it is mandatory; (2) booleans are 0/1; (3) no empty string parameters; (4) for scheme-name parameters the last-used scheme applies when the parameter is absent (check in the GUI which is last used); (5) parameter names are case-insensitive, values may be case-sensitive.
**Acceptance:** The same export done via the GUI scheme, via the automatic action and via the service API yields identical output files.

### API-013 Project-scoped execution and open modes `[core]`
**Shall:** Seized Schematic shall provide actions that open a project in a chosen mode and that run another action against a given project and then close it.
**Details:**
- *Open project*: parameter project path and optional open mode: standard (read/write), read-only, exclusive. If a mode is requested and cannot be satisfied, the project is not opened and an error is reported. If no mode is requested, standard is tried; if the project needs an upgrade it opens read-only (or fails with an error). The effective mode is returned in the calling context.
- *Project-scoped action*: parameters project path; nested action name plus its own parameters; "do not close" flag (default 0: close afterwards); open mode (same three values); "enable dialogs" flag (when true the nested action does not run in quiet mode). Without a project parameter the last opened project is used. Same open-mode rules and effective-mode return as above.
- This is the prescribed way to give a project to automatic actions from a bare command line.
**Acceptance:** Run a project-scoped export on a closed project: the project is opened, exported and closed; with the no-close flag it stays open.

### API-014 Scripting facility `[core]`
**Shall:** Seized Schematic shall execute user scripts in source form without requiring an extension license.
**Details:**
- Scripts are program source in one or two supported languages; each is loaded, compiled and executed when started. Scripts exist only as source.
- Menu entry in the interfaces menu, category "Scripts", with a **Run** command that opens a file chooser.
- Compiler: one fixed modern compiler front-end per language.
- Entry points are marked by a start attribute; only marked functions can be run. A start function can take simple typed parameters (strings supplied via the command line) or a calling-context parameter.
- A script may declare and register an action, then read action parameters.
- Whitelisted references: a fixed list of base-library assemblies is available to scripts (collections, text and JSON, XML, regular expressions, IO including compression and file watching, networking incl. HTTP, sockets, web sockets, mail, process control, security/cryptography, threading/parallelism, drawing, forms for dialogs, configuration, diagnostics). In Seized Schematic, an equivalent whitelist shall be published for the chosen scripting runtime.
- Default-referenced engine modules for scripts: base, application framework, GUI and master-data libraries and identity/authentication client types.
- Scripts cannot reference additional libraries. Referencing further libraries is reserved for add-ins, add-ons and offline programs under the extension license.
**Acceptance:** A script marked as start function runs from the menu and from the command-line action; a script referencing a non-whitelisted library fails to compile with a clear message.

### API-015 Script registration and execution actions `[core]`
**Shall:** Seized Schematic shall provide actions to execute a script file, register it so its start function appears in the UI, and unregister it.
**Details:**
- *Execute script*: parameter script file (full path); any additional parameters are delivered to the start-marked function (as individual string parameters, or as the calling context if the function takes one). Only functions with the start marker are runnable.
- *Register script*: parameters script file (full path), register-again (true allows re-registering a script of the same name without asking), show-decider (show a question dialog when needed; ignored in quiet mode, where register-again is implied true). Both `.cs`-style and `.vb`-style source types are accepted (Seized Schematic: each supported script language extension).
- *Unregister script*: parameter script file with full path.
**Acceptance:** Register, then re-register a same-named script in quiet mode (accepted automatically); unregister removes it.

### API-016 Offline (in-process, headless) use of the engine `[core]`
**Shall:** Seized Schematic shall allow other programs to embed the engine as a library without a main frame, with only a few explicit modal dialogs available.
**Details:**
- Three supported ways to use engine functions outside add-ins and scripts: (1) command line, (2) engine modules loaded in-process (no main frame; with some exceptions no dialogs), (3) engine as a separate process whose functions are called by another process (visible or invisible).
- For combination with office tools, preferred order: write an add-in and call the office application from it; or use an office-tools-for-office style host with the managed API (engine in-process or as remoting client).
- An application object is created and initialised with an optional "application modifier" string selecting which configuration file (and so which module set) is loaded; empty string loads the standard configuration of the current user. After initialisation all non-GUI API features are available. Exit must be called once, on the main thread, never from a finaliser, and re-initialisation after exit within the same process is not supported. A few selected modal dialogs are provided through dedicated methods.
- Before touching any data-model object (including opening a project) the program must open a locking step.
- The library files must be loaded from the engine's own binary directory because they depend on native components in that directory; registering them in a global assembly cache does not work. Supported methods: (a) put the program in the binary folder; (b) offline template with a starter library that locates the product variant (finder with optional interactive selection), pins the assembly resolver to its binary path and passes the folder to the application object; (c) application configuration with explicit codebases for each API library (older runtime only); (d) a custom assembly-resolve handler plus setting the current directory. For office-extension hosts only a machine-wide config with codebases works.
- Windows-forms offline apps need DPI awareness (per-monitor v2) and a compatible OS manifest; otherwise window size may change after initialisation.
- Without ASP.NET-style web runtime, remoting and web service are not available (API-003).
**Acceptance:** A console program initialises the engine, opens a locking step, opens a sample project and counts pages; it exits cleanly.

### API-017 Remote control service (remoting) `[ext]`
**Shall:** Seized Schematic shall embed a remote-procedure server so that a client on the same or another computer can control a running instance.
**Details:**
- Technology: binary RPC over a protocol-buffer based service. Delivered client libraries (plus third-party serialisation/transport libraries and one native runtime library that must be copied next to the client) are part of the SDK; missing the unsafe-memory support library makes a client non-functional.
- Preconditions: web runtime installed and compatible (API-003); setting "allow remote access via remote client" (workstation settings, Interfaces, Remote access) switched on, via GUI or via API; the instance not started with the no-remoting option.
- Default port 49152; other ports 49152 to 65535 via the server-port option. If a free-looking port cannot be reached, check the operating system's excluded port ranges and, as administrator, restart the network-address-translation service to release.
- Client capabilities: connect (host, port, optional timeout), list installed product versions on the local machine (variant, version, bitness, path), list active servers on the local machine (variant, version, port), start a local instance (via installed-version info; verification by a per-port registry entry for the current user), execute action synchronously or asynchronously (with response-arrived callback), pass/get calling-context parameters, make a selection by supplying a project and object identifiers (`type/id` pairs) plus a flag, disconnect.
- A session must always be closed.
**Acceptance:** Start an instance with a given port, connect from a client, run an action that returns a parameter, disconnect; also run one asynchronously and receive the callback.

### API-018 HTTP web service `[ext]`
**Shall:** Seized Schematic shall optionally run a built-in HTTP service to which clients in any language can send action calls.
**Details:**
- Benefits: loose coupling, different language/runtime on each side, asynchronous queuing of calls, local or remote clients.
- Prerequisites: web runtime (API-003); the operating-system URL reservation for the service must be enabled, using a bundled URL-activator tool: an entry for the service name (created via an "add" button, editable) activates a port, default 80; a port is activated at OS level only once; the tool can filter to show only product services.
- Server start: option with full URL (host plus service name) or only a port number. Only HTTP is supported (no TLS yet); port defaults to 80.
- Endpoints: **ping** (GET) returns an OK document with status 200 if the server runs; **call action** (GET) with a single query value containing action name plus URL-encoded parameters, returns 1 on success or 0 on failure (system error messages are then included).
- Feedback to the client: an action may add the well-known result parameter; the response body then contains the success flag, a colon and the result text, wrapped in a simple string XML document.
- A developer may additionally implement a custom web server inside an add-in; protocol is then the developer's concern.
**Acceptance:** Start with a URL, GET ping returns 200; GET call-action for a result-producing action returns `1:<text>`.

### API-019 Data model API conventions `[core]`
**Shall:** Seized Schematic shall expose its project data model through objects with typed properties and a stable common base type, following unit and lifetime conventions.
**Details:**
- All stored objects share a base type and carry a type identifier and a textual object identifier (usable in parameters like selection identifiers).
- Lengths are millimetres; coordinates are in the graphical system.
- Language keyword collisions (an object named like a language keyword) require a fully qualified name in some extension languages; Seized Schematic shall document such cases or avoid them.
- Object handles should be released explicitly; loops that set many properties shall allow memory to be reclaimed, and a documented recommended pattern exists for forcing finalisation in managed hosts.
- Properties are addressed by a property identifier (number or symbolic name) and an index for multi-valued properties; user-defined properties are addressed by an identifying name.
**Acceptance:** Reading the length property of a placed object yields millimetres; a loop setting 10000 properties completes without memory growth beyond a documented bound.

### API-020 Create and open projects via API `[core]`
**Shall:** Seized Schematic shall create and open projects programmatically through a project-manager facility.
**Details:**
- *Create project*: inputs are the full path of the new project link file and the path of a template; the template may be a basic project (packed) or a project backup archive. On success the new project is opened and returned.
- *Open project*: input is the full path of the project link file; returns the project.
- Paths may contain master-data variables (projects folder, templates folder, and so on) that are expanded.
- In an add-in, normally the project already open in the GUI is used (via selection, API-023); programmatic open/create is mainly for offline programs, which must hold a locking step first.
**Acceptance:** Create a project from a basic project, then re-open it; both calls return valid project handles.

### API-021 Create pages via API `[core]`
**Shall:** Seized Schematic shall create pages in a project programmatically by page type and a property list that identifies the page.
**Details:**
- Procedure: construct an empty page object, then call create with (project, document type, identifying property list).
- Available page (document) types are the set defined by the document-type enumeration (schematic multi-line, single-line, overview, etc.).
- The identifying list may only carry the parts that form the page name (for example plant designation, location designation, page counter). Descriptive properties cannot be set at creation; set them afterwards through the page's property collection.
**Acceptance:** Create a multi-line page with plant and location values; the page name reflects them; a description property set afterwards persists.

### API-022 Place macros via API `[core]`
**Shall:** Seized Schematic shall place window macros, page macros and symbol macros programmatically.
**Details:**
- Macro kinds: window macro (a fragment placed on a page), page macro (inserted as complete page(s)), symbol macro.
- A placement service has three overloaded operations, one per kind. Window and symbol macros are positioned either at absolute coordinates or with an offset relative to the macro's original position (move kind). Inputs include macro file path (with master-data variable), a variant index, target page, point, move kind.
- The window-macro operation returns the stored objects created. If the macro contains placeholder objects, the caller can find a placeholder by name in the result and apply one of its value sets (records) by name.
- Related actions: update macros from their source (see API-051) and start an editor interaction for inserting a macro with file chooser.
**Acceptance:** Place a macro containing a placeholder named "X"; apply the record "Y"; the placed objects show values of Y.

### API-023 Selection set access `[core]`
**Shall:** Seized Schematic shall let code obtain the user's current project, selected pages and arbitrary selected objects from the focused view.
**Details:**
- Current project: the project the user works in.
- Selected pages: depending on whether the graphical editor or the page-overview view has focus, one or many.
- General selection: any set of objects from any focused non-modal dialog, returned as an array of base-type objects; the caller tests types (for example "is this a function?") and reads names or other data. An empty array means nothing selected.
**Acceptance:** Select two functions in a navigator, call the API, receive two function objects; with nothing selected receive an empty array.

### API-024 Selection query actions `[core]`
**Shall:** Seized Schematic shall provide an action that returns the current project, selected projects, selected pages or selected layout spaces via the calling context.
**Details:**
- Type parameter selects the query: current project, selected projects, selected pages, selected layout spaces.
- Result parameter names: project, projects, pages, layout spaces. Project values are full paths with extension; multiple values separated by `;`. Page values are page names (for example `=AP+ST1/2`).
- Errors raise a base-exception.
**Acceptance:** With two pages selected, the pages result is a semicolon-separated string of their names.

### API-025 Settings model and categories `[core]`
**Shall:** Seized Schematic shall store preferences in a hierarchical settings database with company, workstation, user and project categories.
**Details:**
- Company settings: central (server) location, same for the whole company. Workstation settings: local to one computer, on a local drive. User settings: follow the user across computers (stored centrally), e.g. toolbar and dialog positions. Project settings: independent of user and workstation, stored in the project.
- Settings are visible in the Settings dialog, but the export format can reveal those not shown in the dialog.
- Every setting has a default value; returning to default means reading the default and writing it back.
- A hidden option (a boolean user setting) adds a context-menu item in the Settings dialog that displays the full path of the selected setting.
- Settings may change type or name or disappear between versions; add-in authors are warned that long-term compatibility is not promised.
- Indexed (multi-valued) settings have contiguous indexes: removing a value shifts later values down. To read all values iterate from 0 to count-1; reading an absent index raises a base-exception.
- A group of settings with the same structure can be stored under different names as **schemes**; exactly one scheme is active.
**Acceptance:** A removed value in an indexed setting causes later values to shift; reading beyond the count raises an error.

### API-026 Settings exchange file format `[core]`
**Shall:** Seized Schematic shall export and import settings in a documented XML format.
**Details:**
- Root `Settings` element with a numeric format-version attribute (and a product version attribute).
- Zero to five category elements named company, install, project, station or user.
- Within a category, a module element (namespace for a group of settings); under it nested level elements up to ten deep that form the path to a leaf; each level has a name (allowed characters: letters including umlauts and sharp-s, digits, space and `_ + - # [ ] ( ) , / @ : ; * &`), an optional info and optional node-kind attribute.
- A leaf setting element has: name (letters including umlauts, digits, `_`, space, `+ - # [ ]`; unique within its node), type (one of bool, int, unsigned int, long, unsigned long, double, string, multilanguage string), optional info, optional description key, optional range, and zero or more value children (one per index).
- Range semantics: not used for bool; for strings a slash-separated token list of allowed values; for numbers one or more `from/to` pairs separated by `;`.
- Multilanguage string values use the form `<language>@<text>;` entries, with `??_??` meaning all languages.
- Examples to be supplied: a simple user setting, a station print-setting module with margins/scale/position ranges, a company font list with several indexed values.
**Acceptance:** An exported file validates against the published schema; re-importing it reproduces identical settings.

### API-027 Settings access API (company, workstation, user) `[core]`
**Shall:** Seized Schematic shall provide programmatic read, write, creation and tree navigation of non-project settings.
**Details:**
- Settings object: add a setting (type-specific: string, integer, bool, double, ...) with lists of allowed values and a creation flag (for example insert), set value by path and index, get value by path and index, get default value, get count of values, expanded string retrieval (variables expanded).
- Path syntax: `CATEGORY.MODULE.LEVEL...NAME`, e.g. user category, demo module, test name.
- Node object: initialised with a node path; count settings, count sub-nodes, list settings, list sub-nodes, list all settings (optionally recursive), get sub-node (created on demand), **merge with another node** to copy a template structure into a new node, set typed settings on the node.
- Scheme object: initialise with a scheme-group path, get number of schemes, get active scheme name, get numeric/string settings of the scheme (relative path, index).
- Equivalent classes for project settings (API-028).
**Acceptance:** Create a user setting, set and read it; create a node by merging a template node and set three typed settings in it.

### API-028 Project settings API `[core]`
**Shall:** Seized Schematic shall give code the same operations on project settings as on other settings, bound to a specific project object.
**Details:**
- Project settings object is constructed from a project; keys carry no leading category (they start directly with the module name) unlike other categories.
- Same method family: get, set, add, defaults, expanded string retrieval, node and scheme variants.
- Example project settings: connection options (manage connections in net-definition-point dialog, saddle-jumper handling, sort connections by placement) and displayed project languages.
**Acceptance:** Read the displayed-languages project setting of an open project and compare it with the project's language configuration.

### API-029 Settings actions: set, export, import `[core]`
**Shall:** Seized Schematic shall expose actions to change a setting, export settings to XML and import them from XML.
**Details:**
- *Set setting*: name, optional index (default 0), value. A twin action sets a project setting with additional project parameter (empty means the selected project).
- *Export*: node path (for project settings without the category prefix), target XML file, project (only for project settings; project must be open). Exports a whole category (user, station, company), a subtree (for example dialog settings), a project's settings or a project sub-node (such as custom symbols).
- *Import*: XML file (empty means a file chooser is shown), node to import (a subtree only; omitted imports all non-project categories), target project. Importing project settings requires the target project; importing the whole project category without a project is not possible.
**Acceptance:** Export user settings, change one value, import the file: the value is restored.

### API-030 Property get/set actions `[core]`
**Shall:** Seized Schematic shall offer actions that read and write a property of the selected object(s), of the first selected page, of selected pages, or of the current project.
**Details:**
- Parameters: property identifier (symbolic name or number) **or** identifying name for user-defined properties (one of the two is needed), property index (for multi-valued; mostly 0), property value (returned by get actions; supplied to set actions).
- Variants: generic (applies to the selected objects), page (get: first selected page; set: all selected pages; only page properties), project (current project; only project properties).
- Setting a property that does not exist yields a failure and a system message that can be read from the system-message collection.
- Special format: the page property "last manual modification date" is set as seconds since 1970-01-01 given as decimal text.
- Actions return success if execution completed.
**Acceptance:** Set a project property by name, read it back through the get action, receive the same text.

### API-031 User-defined property export and import `[ext]`
**Shall:** Seized Schematic shall export and import the definitions of user-defined properties between a project and an XML file.
**Details:**
- Export: XML file (full path), project (optional; if omitted the selected project is used, else a project chooser is shown).
- Import: XML file (optional; chooser if missing), project (same defaulting), overwrite flag (optional; default is to ask the user).
**Acceptance:** Export from project A and import into project B with overwrite=1; B now has A's definitions.

### API-032 Custom property editors `[ext]`
**Shall:** Seized Schematic shall let an add-in replace the edit control of a property in property grids with its own dialog action.
**Details:**
- A register/unregister action maps a property (by number plus index, or by identifying name of a user-defined property) to an action. A flag states whether in-cell editing is also allowed. Register true/false (1/0).
- In the property grid the property shows a hotspot button; clicking it starts the registered action with a context containing: property id, property index, identifying name, object id, current displayed value (string or multilanguage string).
- The editor returns: dialog result (1 = OK), modified flag, new display value or multilanguage string.
- Unregistering requires the same keys.
**Acceptance:** Register an editor for a user property; clicking the hotspot opens the add-in dialog; OK stores the new value.

### API-033 External-editing data exchange: export and import `[core]`
**Shall:** Seized Schematic shall export project data (functions, connections, pages, location boxes, pipeline definitions, potential definitions, and others) into editable files and import the edited files back, via actions.
**Details:**
- One common export action takes: database id **or** project name (if none, the selected project is used when called from the GUI), complete-project flag (whole project instead of the selection), configuration scheme (which fields; if absent a dialog asks for it in GUI contexts, otherwise the most recently used one), language (e.g. one locale, or a wildcard for all), destination file (text, spreadsheet or XML, determined by the scheme's format), execution mode (0 export only, 1 export and open for editing, 2 edit and return), immediate-import flag (skips the confirmation question after editing; only for mode 2; default 0).
- Older per-object-type export actions remain for backward compatibility and have the same parameters (project, complete-project, scheme (default last used), language, destination, mode, immediate import): connections (plus a flag to include graphical connections, default 0), functions, pages, location boxes, pipeline definitions, potential definitions. Their destination formats are text, spreadsheet or XML.
- Import action: project link, data-configuration file, optional progress title. It changes properties of functions in an existing project.
- A project that is not open is opened for the operation and closed afterwards.
**Acceptance:** Export all pages to a spreadsheet, change a field, import it back; the page property changes.

### API-034 Parts database data exchange `[ext]`
**Shall:** Seized Schematic shall export and import parts-database records (parts, manufacturers/addresses, constructions, connection point patterns, accessory lists, accessory placements, drilling patterns) through actions.
**Details:**
- *Article data export for external editing*: complete flag (whole database vs selection; default 0), configuration scheme (dialog if absent), language, destination, execution mode (0/1/2 as in API-033) and immediate import.
- *Article data import*: data-configuration file; optional progress title; show-messages flag (default 1: show an information dialog with number of added parts); import mode (0 create new only, 1 update only, 2 create and update; if omitted: update, and ask before creating new objects); identify-by-name flag (default: by object id).
  - Identify-by-id is for round-trips within one database, and allows renaming the identifying name (for example the part number). Identify-by-name is for foreign sources such as an ERP export without Seized Schematic ids; the first column must still give the object main type.
  - Main types: part, drilling pattern, connection point pattern, accessory list, accessory placement, address. Sub-objects (no identifying name of their own) go in the second column in the form `subtype (parent-type:subtype/index)`; sub-objects must follow their parent row. Valid subtypes: for a part - function template, module/assembly position, drilling pattern, accessory, safety values; for a drilling pattern - cut-out; for a connection point pattern - connection point; for an accessory list - entry; for an accessory placement - entry.
- *Parts list action* (project-level): type import, export, import-to-parts-management, export-from-parts-management, delete-stored-properties. Parameters: project, import file / export file (extension auto-added on export), format (XML or CSV converters or user formats; defaults depend on type), field-assignment scheme, import mode (0 append only, 1 update only, 2 update and append; invalid falls back to 0), additional-language flag (for import-to-system: merge multilingual values rather than replace), configuration scheme (for deleting stored properties; last used by default).
- *Parts-management API action*: types import, export, and filtered exports of parts, manufacturers, constructions, connection point patterns, accessory lists, accessory placements by property number/value pairs. Parameters: import/export file, format (XML default, or packaged-archive format that can carry references), item selectors by name with numeric suffix for several items (wildcard `*` for all), mode (0 append, 1 update, 2 update and append, 3 replace and append), additional-language flag (import), filter scheme (empty by default), property-id/property-value pairs with common suffix, include-references flag (archive export only).
**Acceptance:** Export two named parts and one manufacturer to XML and re-import with mode update; counts match; export all parts with the wildcard in archive format.

### API-035 Parts management actions: data source, selection, device selection, synchronisation `[ext]`
**Shall:** Seized Schematic shall provide actions to switch the parts database source, open the part selection, assign devices to project objects, and synchronise parts with the system database.
**Details:**
- *Set data source*: type (file database default, SQL server, cloud container), file path (file), server/database/user/password/login mode (0 integrated OS login default, 1 server login) or a single combined connection string overriding the individual SQL parameters (only for server login), container name and id. Each parameter group applies only to its type.
- *Part selection*: optional database id; single-selection flag (default true); outputs: count (0 or 1 when single) and for each selected index the part number, variant and part type.
- *Device selection*: project (default selected project via GUI; mandatory on bare command line unless project-scoped action used), mode: select device (default; deletes all device data including part reference data and reassigns) or update device (only device data refreshed; part numbers and reference data stay), flag to keep swapped connection point designations or wire colours (effective only if all designations/colours match as a set). Object may be a project, function or connection, supplied by context.
- *Synchronise*: multi-line, single-line or overview data; copy system parts into project (store mode 0 new only, 1 overwrite, 2 overwrite and append) or project parts into system.
**Acceptance:** Switch source to a file database; run part selection with multi-select; read part numbers of both parts from the context.

### API-036 Backup, restore and compress `[core]`
**Shall:** Seized Schematic shall back up and restore projects and master data, and compress projects, from actions.
**Details:**
- *Backup*: type project or master data. Parameters: project, archive name (file name without path; names ending in a dot plus three digits are forbidden because split archives use them), destination directory, comment (written to the backup's property; unset by default), auto-copy-referenced-data (copy external files into the project's document and image sub-folders first; project only; default 0; images and documents already inside the project are always saved), include external documents (0), include images (0), backup method (backup, source-out/"file off", archive). Master data backup: master data type (symbols, macros, forms, articles, languages, plot frames, station data), source directory, file name (with or without path; extension required; wildcards allowed).
- *Restore*: type project or master data; archive name, project name (project only), destination path (master data only), unpack-project flag (default 0), mode flag (0 skips restoring the project info file; default 1). Restored projects are upgraded to the running version. Errors: base-exception; missing arguments: invalid-argument exception.
- *Compress*: project, configuration scheme (default last used; empty string means last used).
**Acceptance:** Back up a project with a comment, restore it elsewhere, compare content; restore upgrades an old-version archive.

### API-037 Project check `[core]`
**Shall:** Seized Schematic shall run the verification checks from an action.
**Details:**
- Type: whole project, pages, installation (layout) space, project completed-messages only, parts.
- Parameters: project, verification scheme (name only; default last used), completed-only flag (project/parts, not with part-number lists), page-filter flag (corresponds to the "active" checkbox of the page navigator; default 0), page name (one page; then the filter flag is ignored), page selection identifiers with suffix (pages type), part numbers and variants with suffix (variant requires its part number), installation space names and structure identifiers with suffix (structure only for installation-space type).
- For parts type the project parameter is not needed.
- Failure raises a base-exception.
**Acceptance:** Check a project with a named scheme; only messages of that scheme are produced.

### API-038 Graphical, CAD and PDF export `[core]`
**Shall:** Seized Schematic shall export pages and projects as raster graphics, vector CAD files, PDF and an exchange project format from actions.
**Details:**
- Export types: project in exchange (XML-based project) format; project or pages as raster graphics; project or pages as DXF; as DWG; pages as PDF via scheme; project as PDF via scheme; DXF/DWG project or pages where the format is taken from scheme.
- Parameters: project; export file (exchange format: project name default; PDF: full path required, extension added automatically); include-master-data (exchange only, default 1); include-connections (exchange only, default 0); single page name or numbered page names or selection identifiers; destination directory (raster: created if missing, with a project-named sub-folder; CAD: default project directory; PDF/other scheme exports ignore it when page lists are used and take directory from scheme); raster format (BMP, TIF, GIF, PNG, JPG with allowed colour depths; default TIF), colour depth (default 24), image width in pixels (default 80, height derived), TIF compression (LZW, RLE, CCITT3, CCITT4, none; CCITT/RLE force 1-bit), black/white (raster: 0 colour 1 b/w, default 1; PDF: 0 colour, 1 b/w, 2 greyscale, 3 white-inverted); export scheme (default last used; it can hold a page filter; "standard settings" is a valid name); zoom window use and zoom level (1 to 3500 mm of visible height) for jumps from navigation pages; simple-link flag (else three-way jumps); fast web view; read-only (write protected) output; print margins override; target (disk or from settings; compatibility; for CAD exports a page list forces from-settings); language list (case-sensitive locale codes, comma separated without blanks; not for texts fixed by "one language (variable)" setting; alternative-language PDF settings do not change it); include 3D models flag (PDF only; scheme also controls which).
- Page selection rule for CAD/PDF: first apply the scheme's page filter; explicit pages then narrow it (those outside the filter are not exported).
- CAD exports call the generic data-exchange action internally.
- A dedicated graphics-only action offers the same raster parameters, with scheme-provided defaults, a page-filter flag (ignored if a page name is given) and project folder behaviour; use it for several pages of one type.
**Acceptance:** Export two pages to PDF with a scheme that filters to one of them; only that page appears.

### API-039 3D export and import `[ext]`
**Shall:** Seized Schematic shall export installation (layout) spaces to 3D formats and import 3D data via actions.
**Details:**
- Export type STEP or JT. Parameters: project; space names and structure identifiers with common numeric suffix (no space given means the whole project); destination directory (created); export scheme (default last used); separate-files flag (STEP only); file name (JT only).
- Import type STEP, design space (STEP), or JT. Parameters: project (mandatory), import file, import scheme (default last used).
**Acceptance:** Export two spaces to STEP as separate files; import one back as design space.

### API-040 Import of projects, CAD drawings and PDF comments `[core]`
**Shall:** Seized Schematic shall import exchange-format projects, CAD drawings (into macros or onto a page) and PDF comments via actions.
**Details:**
- Types: exchange project; CAD files into macros (imports files from a folder directly to macros); DXF onto a page; DWG onto a page; PDF comments into a project.
- Parameters: project (mandatory for PDF comments, otherwise optional); import file; source path (CAD to macros); destination path (CAD to macros): if it contains the legacy projects folder marker a directory is created and the project imported inside; otherwise it is the full project file path and must end with the project file; import scheme (default last used); page name; X/Y scale (default 1); X/Y offset (default 0); macro-project path; only-macro-project flag (1 create just the macro project, 0 default also exports all macros to the macro folder); code page (default 437); drive; source macro path (uppercase, legacy layout); balance-articles flag (default 0, sync imported parts with database); generate-automatic-cables (default 0); destination file; verify-after-import flag (default 0).
- Prerequisite import settings must be configured beforehand.
**Acceptance:** Insert a DWG on a page at scale 0.5 offset (100,100); geometry lands there.

### API-041 Printing `[core]`
**Shall:** Seized Schematic shall print projects or pages from an action.
**Details:**
- Type project or pages. Parameters: project; printer name (default system printer); page name; collate (default 1); reverse order (default 0); copies (default 1); destination file (print to file); page-filter flag (default 0; ignored when a page name is given); print-only-changed-pages flag.
- The workstation print settings override action parameters; documentation must say so.
**Acceptance:** Print a page twice to a file destination; two copies in file.

### API-042 Renumbering (devices, pages, terminals, cables, connections) `[core]`
**Shall:** Seized Schematic shall renumber devices, pages, terminals, cables and connections from a single action.
**Details:**
- Common: type; project (must be given on bare command line); use-selection flag (only selected objects; default 0).
- Devices: filter scheme (default last used), configuration scheme, start value and step (default 1), post-numbering flag (only invalid tags, those containing a question mark; default 0), include PLC-numbered tags (default 0), identifier pattern (such as `X*`; takes all matching devices regardless of selection), number cables whose tags carry source/target (default 0).
- Pages: start value, step, structure-oriented flag (number per structure identifier, else continuous), keep-interval flag (preserve distances between selected pages relative to start; step then not enterable), keep-text flag (do not overwrite alphabetic part of the name), subpage handling: retain / consecutive renumbering from 1 restarting at each main page following the project's subpage-character setting / convert subpages to main pages.
- Terminals: configuration scheme, start/step, post-numbering (default 1), include PLC-numbered, permit sort change, fill gaps, prefix, suffix, sequence (like current sorting / page-oriented / cable-oriented / level-oriented), extent (selected only vs all terminals of the selected strips), handling of N, PE and shield terminals each (0 ignore, 1 keep but count in sequence, 2 renumber), multi-path terminals (0 untouched, 1 equal designations get equal numbers, 2 each gets its own), alphabetic parts (0 skip such terminals, 1 keep letters and renumber first numeric part, 2 number everything overwriting).
- Cables: configuration scheme, start/step, keep-existing (0 renumber all, 1 only new/copied or ones with question mark), keep-identifier (0 overwrite identifier from scheme; 1 only reassign counters; leading question mark not retained).
- Connections: configuration scheme; per connection group n: start value, step, group id; overwrite mode (all / all except manually set / none), avoid-identical-designations (in project / in selection / none / per counter-reset range), visibility (all visible / unchanged / once per page and range), mark-as-manual flag.
**Acceptance:** Renumber selected devices starting at 100 step 5 with identifier `V`; tags become V100, V105 ...

### API-043 Connection and cable generation; net definition point maintenance `[core]`
**Shall:** Seized Schematic shall generate connections and cables and tidy net definition points and connection-definition properties via actions.
**Details:**
- *Generate*: type connections or cables.
  - Cables: creation scheme, numbering scheme, auto-selection scheme (each default last used), keep old names (default 1), start value (default 1), step (default 1), only automatically created cables for selection (default 1).
  - Connections: rebuild-all flag (else update only), page name, page-filter flag (default 0), page filter name, numbered page names, selection identifiers.
- *Correct connections*: merge graphical properties (colour, line type, layer, ...) of connection definition points into one signal definition point per signal when the whole signal agrees; the originals lose those properties and emptied points are deleted; new signal names follow a numbered pattern `correction-1`, `correction-2`, ...
- *Remove unnecessary net definition points*: removes points whose connections would equal what target-based wiring gives; connection definition points are inserted when needed to preserve connection properties; quiet flag suppresses the message dialog.
- *Unite net definition points*: afterwards every net holds at most one point that carries all net-based connections.
**Acceptance:** After uniting, a net with three points has one; connection properties are unchanged.

### API-044 Reports and model views `[ext]`
**Shall:** Seized Schematic shall regenerate report pages and create model views from actions.
**Details:**
- *Reports*: types project reports, update whole project, update reports of the same kind as given pages (only the report the page belongs to), update model views on pages, create model views, create copper unfolds, create drilling views. Parameters: project; page name (pages / update-model-views types); page-filter flag (default 0), filter name; numbered page names; selection identifiers; numbered templates (create types); replace-existing flag (create types).
- *Insert model view*: places a model-view object on a page. Mandatory: layout space name, page full name, lower-left X and Y, width and height; structure identifier mandatory if the space name is not unique. Optional: view name, description (multilanguage), rotation (0, 90 anticlockwise, 90 opposite), selection scheme (with cabinet view type), display style (wire frame, hidden lines, shading, hidden-lines simplified, shading simplified), item-labeling scheme, viewpoint (default, bottom, top, left, right, front, rear, four isometric corners), root elements (relative ids of 3D placements joined by `#`), scale mode (automatic, fit, manual) and scale, view type (undefined, cabinet, EMI, unfolding, drilling view). Output: id of the created view.
**Acceptance:** Create a front-view model view of a layout space with style shading on page 1.

### API-045 Labeling `[ext]`
**Shall:** Seized Schematic shall generate label output for a project from an action.
**Details:**
- Parameters: project; configuration scheme (default last used); filter scheme and sort scheme (default: names taken from the configuration scheme; none available means no filtering/sorting); language (a locale or all display languages); destination file (txt, spreadsheet formats, XML; format follows the scheme; project-property variables allowed; default from scheme); repetitions per label (>=1, default 0 = no repeat) and repetitions of the whole output (default 0); show-output flag (default 0); use-selection flag (default 0).
- Spreadsheet-format output requires a spreadsheet application when the binary legacy format is chosen.
**Acceptance:** Produce a text label file with each label repeated 3 times and the whole output twice.

### API-046 Device lists, graphical layer table and layer changes `[core]`
**Shall:** Seized Schematic shall import/export/delete device lists, import/export the layer table, and change layer properties from actions.
**Details:**
- *Device list*: type import, export, delete; project; import file; export file; format (XML default, text, CSV, or user-defined).
- *Layer table*: type import or export; project; import file; export file.
- *Change layer*: project; any number of layers per call using numbered parameters: layer name, visible, printed, text height, colour index (0-255), transparency for 3D layers (0.0-1.0). Unnumbered form for one layer; numbered `layer1`, `visible1`... for several.
**Acceptance:** One call sets two layers: visibility and colour change on both.

### API-047 Search, open/navigate, preview, redraw and close `[core]`
**Shall:** Seized Schematic shall provide actions for searching, navigating to objects, opening previews and controlling the editor.
**Details:**
- *Search*: type device tag, all properties, text, page data, project data; search text; case-sensitive, whole-text, logic pages, graphical pages, report pages, unplaced functions (defaults: last GUI values); function filter scheme (default none); the results dialog only shows if the project is open.
- *Open/edit*: priority order when several parameters given: (1) page + device: open page and select device, if not found open page and report an error message; (2) page + X/Y: open at cursor; (3) page; (4) device only: open page of first match; (5) project. Also layout space (cannot combine with page or 3D device), 3D device name inside a layout space, ignore-if-already-open flag. X/Y require the page.
- *Preview*: project (default projects folder), page name or macro path (default macro folder), show flag (1 open, 0 close). Both empty means all pages.
- *Redraw*: interactive only; fails with an application error if the editor cannot be created.
- *Close selected pages*.
- Navigation to an object in the configuration engineering module by its object id (see API-054).
**Acceptance:** Open a page by device tag; the page opens with the device selected.

### API-048 Translation and project languages `[core]`
**Shall:** Seized Schematic shall translate projects, manage translation databases and set project languages from actions.
**Details:**
- *Translate*: types translate project, translate pages, remove language, export missing translations, import into translation database, export from translation database, correct translations. Parameters: project; import file (import to database); export file; converter name (defaults: native XML for export from database; tab-separated for import to database and missing-word export); language; page-filter flag and filter name, page name, numbered page names, selection identifiers (translate-pages type); convert-already-translated flag (correct type; default 0).
- Removing languages: the project's main language cannot be removed; several languages comma separated.
- *Set project language*: project (must be open), displayed languages list separated by `;`, variable language (by locale or by displayed-language slot such as `03_03`; slot form works for first five only), source language. It only changes display settings, does not translate.
**Acceptance:** Remove a secondary language; attempt on main language fails.

### API-049 Project management actions `[core]`
**Shall:** Seized Schematic shall provide actions for project information, snapshots, reorganisation, project type, sub-project export/import and master-data refresh.
**Details:**
- *Project management action* types: read project info from XML, publish for production-tracking service, create snapshot copy, export/import property-placement schemes (overwrite flag default 0), reorganise (extended-mode flag), correct project items (scheme), scan a directory for projects and add them to project management (directory default from projects-path setting, include sub-directories default 1). Parameters: project, file, scheme. The project may be open or closed.
- *Sub-projects*: export ("file off") and import ("store"); project (opened exclusively; source project handle becomes invalid after export), sub-project number, destination (default projects folder), extend-only flag (export), sub-project directory (import, default from alias).
- *Switch project type*: schematic project or macro project; if omitted, toggles.
- *Master data*: update project master data from system.
**Acceptance:** Scan a folder with sub-folders and see the contained projects appear.

### API-050 Project and base-project upgrade and conversion `[core]`
**Shall:** Seized Schematic shall upgrade projects to the current data scheme version and convert legacy base projects in batch.
**Details:**
- *Upgrade*: project link, or folder (recursive; all standard project file types handled); archive flag (also upgrade packed projects and repack), base-project flag (also upgrade base projects and packed variants), include write-protected projects, include XML-format projects, file-types pattern (when set, the archive/base/write-protected flags are ignored), pack original project into a compressed archive (default true), update connections (default false; ignored if data-model upgrades are off), no backup (default false), ignore backup projects in folder runs (names ending with version and timestamp), do data-model upgrades (default true), backup description handling (append new / keep / replace).
  - Nothing happens if no upgrade is needed (except XML formats). A backup is made before any change. Base projects upgrade only on a major version change. One system message per project.
- *Convert base projects*: legacy template files (single file or folder recursively, optional file-type pattern) to the new packed base project format.
**Acceptance:** Run upgrade on a folder with an old and a new project; only the old one changes and a backup archive exists.

### API-051 Macro generation, preparation and maintenance `[ext]`
**Shall:** Seized Schematic shall generate and prepare macros from a macro project, update placed macros and strip representation types.
**Details:**
- *Prepare macros*: project must be of macro type; pages (numbered); group macro boxes with content (default on), group page-macro content (default off), set handle flag active (default off).
- *Generate macros*: project must be of macro type; numbered pages, installation spaces and structure identifiers; window-macro directory; page-macro directory; filter scheme; overwrite flag. Preparation should be done with the prepare action.
- *Update macros*: optional project (opened and closed automatically; accepts absolute path, path without extension, or paths relative to the standard folder); scheme name (last used default); auto-assign last used record for placeholders (overrides scheme); new variant (replace one macro variant by another of the same macro). Without a path acts on the object selected in the editor (macro box or content), or on an object passed through a specialised context (project, macro box, macro box content).
- *Delete representation type*: removes one of 14 representation types (neutral, multi-line, single-line, pair cross-reference, overview, graphics, article placement, flow chart, fluid multi-line, cabling, 3D article placement, functional, planning, fluid functional overview) from selected macros; source (file, directory or pattern) and destination directory. Interactive only.
**Acceptance:** Prepare then generate macros for two pages with overwrite; macro files appear in the given folders.

### API-052 Machine production data export `[ext]`
**Shall:** Seized Schematic shall export fabrication data for wiring and enclosure machines.
**Details:**
- *NC data export*: machine type (mandatory): enclosure machining machines of several makers, drilling template, copper-bar NC and DXF, pipe bending; machine name (mandatory, defined in company settings under the type scheme); project (optional; if set it is loaded and activated); use-selection (only without project); target directory (overrides settings); target file (copper NC only); material (only for the listed machine types and when known in the machine setting).
- *Production wiring export*: machine type (mandatory): several wire-processing machine makers, wire list, terminal-assembly machine; machine name; project; use-selection of 3D connections (only without project); target directory; file name (overrides settings; ignored for two makers with fixed names); language (default German locale); multiple-connections flag (re-export previously exported wires; default false).
- *Enclosure-processing centre export*: export the layout spaces of an open project to a machine exchange file (AutomationML); parameters: project path (must be open; invalid means current), file name (dialog if empty; confirmation dialog on existing file), database id, whole-project flag, configuration scheme.
**Acceptance:** Run wiring export for one machine with multiple-connections=0 twice; second run exports nothing new.

### API-053 Cabinet, cabling and segment utilities `[ext]`
**Shall:** Seized Schematic shall provide actions for cabinet weight, cable engraving text, segment templates, segment filling and topology routing.
**Details:**
- *Cabinet total weight*: two modes. All-cabinets mode (project name, or database id when the project is open; project name has precedence; invalid means current): results stored in each cabinet's total-weight property. Single-cabinet mode (cabinet object passed via context; project must be open): result returned as an output parameter and the property is not modified.
- *Engraving text*: from the device tags of a cable's source and target; default shortening follows an automotive-industry convention (identical leading structure identifiers of source and target are dropped starting from the left); complete flag 1 keeps equal mounting locations. The project structure must follow the convention.
- *Segment templates*: export (project, file mandatory, description in multilanguage format) and import (project, file mandatory).
- *Update segment filling*: computes and stores the fill value of all cabling segments.
- *Topology*: route given topology connections; create topology functions connected to structure routing points. Belongs to the cabling extension module.
**Acceptance:** All-cabinets mode stores weights; single mode leaves the stored property untouched.

### API-054 Pre-planning and configuration-engineering actions `[later]`
**Shall:** Seized Schematic shall optionally import pre-planning data, update detail engineering from planning objects and navigate to configuration-engineering objects.
**Details:**
- *Import pre-planning data*: project; file (mandatory); scheme mapping external fields to properties (mandatory); table/data area name (spreadsheet sources); delimiter (text sources); header flag (spreadsheet; default 0); target object full designation (default: under project); skip-errors (default 1); overwrite existing planning objects of same name (default 1); update-only (existing structure segments and planning objects only; default 0).
- *Update detail engineering*: project; options (all default 0): re-place macros of planning objects, write structure identifiers/symbolic addresses/pipe names into functions or pipe definitions, update placeholder records of related macros, write pipe class and substance to pipe definition points and related connections/functions, sync pre-planning parts to detailed planning (replaces part info on main functions with part info of the assigned segments).
- *Navigate to configuration object*: object id (missing or invalid raises a base-exception).
**Acceptance:** Import a spreadsheet with header=1 and update-only=1; no new objects appear.

### API-055 PLC data exchange `[ext]`
**Shall:** Seized Schematic shall export and import PLC and bus configuration data and generate PLC schematics from an action.
**Details:**
- Types: bus data export, bus data import, generate PLC schematics, export address overview (address-space assignment), export assignment list.
- Parameters: project; language (export, import, assignment list); converter id (export/import) selecting a target tool: formats for the following PLC engineering tools and generic formats: a list of vendors/tools (several PLC and automation-engineering suites, each in specific format versions such as AutomationML application-recommendation versions, standard exchange formats, XML dialects). Maintaining the list as an extensible converter registry; configuration data set name (export, address overview, assignment list); destination file; source file (import); overwrite output (default 0); format variant for converters with several (e.g. AutomationML versions 1.0 to 1.4, standard exchange 1.0/2.0, vendor-specific container variants); export flags (port-specific interconnection, accessories, drives, device-specific configuration values) defaulting to current GUI state; import matching: by internal ids (0), by identifying names (1, may show a comparison dialog), none/all new (2): matched functions are updated, unmatched are created; configuration file for schematics generation; flags for single-line, multi-line, overview and rack-overview pages (default 0 each); PLC station and CPU names (address overview and assignment list); assignment list file name.
**Acceptance:** Export bus data with the AutomationML converter and re-import with match by ids; functions update rather than duplicate.

### API-056 Workspace and ribbon customisation actions `[core]`
**Shall:** Seized Schematic shall save, open and clean workspaces and export/import ribbon customisation from actions.
**Details:**
- *Open workspace*: name; silent flag (default 0 suppresses all dialogs incl. error dialogs). A name consisting of a question mark lists available workspaces in a message box. Needs main frame.
- *Save workspace*: name; silent flag; creates if not existing, saves changes if existing. Needs main frame.
- *Clean workspace*: name (empty means the last-used workspace); silent flag. Needs main frame.
- *Export / import ribbon bar customisation*: file path of XML; export writes the main ribbon customisation, import reads it.
**Acceptance:** Save workspace "A", clean it, open it; the layout is restored.

### API-057 Symbol and device insertion interactions `[ext]`
**Shall:** Seized Schematic shall start insertion interactions for symbols and devices from actions.
**Details:**
- *Insert symbol reference*: symbol library name, symbol number, variant number, function-definition tag identifier, placement mode (depends on document type), symbol type, or alternatively a user-created symbol via the name of a setting that holds library, id and variant identifiers (overrides the library/id/variant triple). If the symbol is not found a symbol chooser opens. Works only with an initialised GUI and a specialised object context; interactive only.
- *Insert device*: part number, variant, project id, project-article index (1-50; 0 means no project article). Interactive only; specialised object context.
- *Start editor interaction*: name of interaction; interaction parameters can be appended after the name with a slash; interactive only.
**Acceptance:** Start the macro-insert interaction by action with a file-chooser parameter; the user picks a file and places it.

### API-058 Action catalogue and discoverability `[core]`
**Shall:** Seized Schematic shall publish a catalogue of all officially supported automatic actions with a one-line description and full parameter documentation.
**Details:**
- The catalogue lists roughly: backup, layer change, check, workspace actions, compress, device list, edit, module load/unload, correct connections, script actions, export (graphic/CAD/PDF/exchange), 3D export/import, NC and wiring export, segment templates, redraw, generate, macro generation and preparation, layer table, import, pre-planning import, model view insertion, labeling, master data, ribbon import/export, navigate, parts list and parts management, PLC service, print, project actions, project management, custom property editors, script registration, renumber, reports, restore, search, selection set, project language, sub-projects, project type, synchronise, topology, translate, segment filling, setting changes, enclosure-machine export, cabinet weight, engraving text, net point maintenance, device and symbol insertion, property get/set, user-property export/import, close page, interaction start, macro update, data-exchange export/import, representation deletion, article data exchange, part selection, data source change, detail update, upgrade, base-project conversion, preview, settings export/import, add-on registration. One deprecated action (lock/unlock objects) is listed but discouraged.
- Each entry: name, purpose, parameter table (name, description, optionality, default, allowed values), remarks (interactive-only, preconditions), examples for command-line and in-code calls.
- An action may self-describe via the action-properties provider (API-006).
**Acceptance:** The catalogue generated from the registry lists every registered built-in action with parameters.

### API-059 Errors, messages and exceptions in the API `[core]`
**Shall:** Seized Schematic shall report API errors consistently through exception types and the system-message list.
**Details:**
- Base error type: used for operation failures (backup, export, import, check, ...). Message can be appended to the system messages with a fixed-message helper.
- Invalid-argument error: missing or invalid parameters (e.g. missing project name when run from a bare command line).
- Application error: when a required GUI facility cannot be created (for example the editor).
- Actions return false in addition to writing messages; web service returns 0 plus messages.
- Code can read error messages produced during an action from the system-message collection.
**Acceptance:** Run an export without project from a bare command line: invalid-argument error; a failing check returns false and logs a message.
