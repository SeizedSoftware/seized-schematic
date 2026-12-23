# Automated Processing, Command Line, Scripts and Actions Catalog

## Overview
This area covers everything that lets users and external tools drive Seized Schematic without clicking through each dialog: a scheme-based "automated processing" facility that runs a saved sequence of project actions over one or many projects, a non-graphical command-line entry point, a scripting facility (run-once scripts and permanently loaded scripts), and the catalog of named **actions** that all of these share. Nearly every ribbon command is backed by an action; a subset of actions is exposed to the command line, to scripts and to ribbon customization. Batch-oriented features of other areas (export, import, reports, numbering, translation, checks, backup, topology and so on) are reachable headlessly through this layer, so each action requirement below describes only the automation interface and refers to the owning area for the underlying behavior.

## Concepts and data model

### Action
- A named, parameterised unit of program behavior. Name and parameter names are case-sensitive and must be written exactly as defined here.
- Parameters are passed as name/value pairs. On the command line they look like `/NAME:value`; in scripts they are added to a calling context object by name.
- Each action declares its **channels**: command line (C), script (S), ribbon (R). A ribbon-capable action can be bound by the user to a custom ribbon command (see the user-interface customization area) with fixed parameter values.
- Some actions *return* values by writing parameters back into the calling context (the "get" family, selection-set, part selection).
- Indexed parameters: where a parameter is documented as `NAMEn` (e.g. `PAGENAMEn`, `SELn`, `STRUCTUREn`, `INSTALLATIONSPACENAMEn`, `PROPERTYIDn`) the suffix `n` is a positive integer counter (1, 2, 3, ...) used to pass several values of the same kind. Suffix style is exactly as documented per parameter (`n` appended, or `_n` for numbering groups).

### Common parameter conventions (apply to every action unless stated otherwise)
| Convention | Rule |
|---|---|
| Project selection | `PROJECTNAME` is the full path of the project file. Optional when the action runs inside the UI and a project is selected; then the selected project is used. When started from the OS command line, `PROJECTNAME` must be supplied or a preceding `ProjectAction` wrapper must have opened the project; otherwise a system message is logged and nothing runs. If an action defaults to "last opened project" (command line with no project parameter) the most recently opened project is used. |
| Booleans | `0` = no, `1` = yes, unless a parameter lists other values. |
| Scheme parameters | A scheme is referenced by name only (no path). When omitted or passed as an empty string the most recently used scheme of that kind is used; individual actions state when "no scheme" is instead a valid, meaning "no filtering/sorting". |
| Page selection precedence | If one explicit page is named (`PAGENAME`) only that page is processed and `USEPAGEFILTER` is ignored. Otherwise, if `USEPAGEFILTER`=1, only pages passing the active page filter of the page navigator are processed; if 0/absent, all project pages. Multi-page variants use `PAGENAMEn` or object-ID based `SELn` (an alternative to `PAGENAMEn`, format is a slash-separated internal object path such as `38/4/12/0`). |
| Page names | Full page identifiers (structure identifiers plus page number, e.g. `=EB3+ET1/2`). |
| Language codes | Locale codes such as `en_US`, `de_DE`; several codes in one parameter are comma-separated without blanks, unless an action says semicolon. Language codes are case-sensitive. |
| Decimal separator | Numeric values in command-line parameters may use the locale decimal comma (e.g. `5,5`). Both `.` and `,` shall be accepted. |
| Path variables | Path parameters may contain path variables of the form `$(NAME)` (for example variables naming the project, macro, template or master-data directories); they are expanded before use. |
| Quoting | Values containing blanks are enclosed in double quotes. Action and parameters are separated by single blanks. In documentation, examples may be wrapped over lines; real calls must be one line. |

### Scheme (automated processing scheme)
- User-specific, named, persistent definition of an **ordered list of automatable actions**, each with its own stored settings and a free-text description. Attributes: name (required), description (optional text), ordered entries {row number, action, action settings, description}.
- Can be copied, exported and imported as a unit (like other user-specific schemes in the settings area).
- Saving a scheme generates an executable script file (source file) in the scripts directory of the current company code. Running a scheme means running that generated script.

### Script
- Source file (extension per scripting language) that has access to the application's automation API without extra licensing.
- Roles: *simple script* (one entry function, run once) or *loaded script* (registers actions, menu items, event handlers; stays registered across restarts).
- Attributes (markers) identify the roles of functions; see AUTO-014.

### Execution context
- Interactive (UI is available; selection exists), or headless (started with a command line; no selection; dialogs can be suppressed). Actions that need a main window or a selection must say so; they fail with a system message when the context is missing.

## Requirements

### AUTO-001 Automated processing overview `[core]`
**Shall:** Seized Schematic shall provide an automated-processing facility that runs a user-defined sequence of project actions, defined in a reusable scheme, over the current project or selection or over several projects, without requiring the user to write code.
**Details:**
- Scheme creation is dialog driven; no programming knowledge is needed.
- From the action sequence in a scheme Seized Schematic automatically generates a script source file; default location is the scripts directory for the active company code under the program installation. The location shall be configurable through the directory settings.
- One project (with or without page selection) or several projects can be processed.
- Entry points: ribbon Tools > Reports group "Automated processing"; the extras/interfaces area of the application menu (group "Automated processing"); the project management dialog (organize menu and context menu "Automated processing").
**Acceptance:** Create a scheme with two actions, run it on a project, and confirm both actions ran in order and a script file for the scheme exists in the company scripts directory.

### AUTO-002 Catalog of automatable actions `[core]`
**Shall:** Seized Schematic shall offer the following actions in the "Available actions" list of automated processing, each with its own settings dialog where it needs parameters.
**Details:**
- Parts: **Update parts in project** (replace outdated stored part data in the project with the newer system parts from the parts database); **Complete parts in project** (find parts used in the project whose data is missing in project storage but now exists in the parts database, and store them; typical when a part was entered on a main function before it existed in the database); **Complete parts in system** (add parts that exist in the project but not in the parts database to the database); **Delete stored part properties** (remove part-property values that are stored in the project).
- Reports/views: **Update reports** (update existing reports within selection or whole project); **Update / generate reports** (update existing and generate missing); **Update model views** (update all model views in selection or project).
- Output: **DXF / DWG** (export whole project or selected pages); **Export PDF** (whole project or selected pages); **Print** (selected pages or entire project); **Back up data** (see AUTO-007).
- Manufacturing/labeling: **Export manufacturing data / Labeling**; wire-fabrication export for a specific wire-processing machine make (Komax Zeta); **NC - Copper** (machining data for copper parts); **NC DXF** (NC machine data); drilling-coordinate export for the two Perforex machine lines (BC and LC variants, as control data); enclosure machining data in AutomationML for the Rittal RiPanel processing center.
- Project maintenance: **Compress project** (remove unnecessary project data); **Optimize project database** (required before projects created by an older version can be edited); **Perform project checks** (run the selected check scheme; messages go to message management).
- Connections/topology: **Generate topology functions** (create topology functions and insert them into the routing path network); **Update connections** (generate or update connections); **Route (topology)** (route connections in the topology).
- Translation: **Translate** (translate project into chosen languages); **Remove translations** (delete translated texts of one or more languages).
- Entries not listed as selectable may still be added later through extension scripts that register themselves (see AUTO-015).
**Acceptance:** Open the available-actions list and verify every action above is listed; add each and confirm a settings dialog opens when the action has parameters.

### AUTO-003 Creating and editing schemes `[core]`
**Shall:** Seized Schematic shall let users create, rename, edit and save automated-processing schemes.
**Details:**
- Precondition for use: a project is open and pages or the project node are selected (when the scheme is to run on a selection).
- *New scheme:* a "New scheme" dialog requests a required name and an optional description; confirming with Save creates the empty scheme.
- *Adding actions:* the user selects an action in "Available actions" and moves it to "Selected actions"; Seized Schematic opens the action's settings dialog when it has any; confirming with OK stores the action with those settings in the scheme. The same action may be added more than once with different settings (the Description column helps tell them apart).
- *Ordering:* move up / move down of the selected entry; the list order is the execution order.
- *Saving:* Save stores the scheme and (re)generates its script file. OK closes the dialog.
- Schemes are user-specific (copy/export/import through the schemes mechanism of the settings area).
**Acceptance:** Create scheme "Release", add print then backup, move backup up, save; the generated script lists backup before print.

### AUTO-004 Dialog "Settings: Automated processing" `[core]`
**Shall:** Seized Schematic shall provide a settings dialog for editing automated-processing schemes.
**Details:**
- Opened from the "..." button next to the Scheme field of the run dialog, from the application-menu extras route, or from the project management dialog.
- Elements: **Scheme** drop-down plus an adjacent toolbar (new, save, delete/rename, and the usual scheme actions such as copy, export, import); **Available actions** list (all actions of AUTO-002); a move-right button transferring the selected available action to the scheme; move-up/move-down buttons; a table of selected actions.
- Table columns: *Row* (consecutive row number), *Selected actions* (action name), *Description* (editable free text, to distinguish repeated actions).
**UI:** Dialog with scheme selector + toolbar, left list, transfer buttons, table (Row, Selected actions, Description), Save, OK, Cancel.
**Acceptance:** Select a scheme, edit a description cell, save, reopen: the description is persisted.

### AUTO-005 Running a scheme on the current project `[core]`
**Shall:** Seized Schematic shall run the actions of a scheme in order against the current project, restricted to the page-navigator selection or extended to the whole project.
**Details:**
- Preconditions: project open; a scheme exists; optionally a page or project selection in the page navigator.
- Dialog "Run: Automated processing": **Scheme** drop-down with a "..." button that opens the settings dialog; table with columns *Actions in selected script* (read-only list of the scheme's actions in order) and *Description* (the description entered in the settings dialog); checkbox **Apply to entire project** — when set, the selection is ignored and everything is processed.
- OK starts the sequence; actions run one after another in scheme order.
- Errors during an action are written to the system messages.
**UI:** Run dialog as described; reachable from the ribbon Tools tab and the application menu extras route.
**Acceptance:** Select two pages, run a print scheme with "Apply to entire project" off: only those two pages print; with it on, all pages.

### AUTO-006 Running a scheme on multiple projects `[core]`
**Shall:** Seized Schematic shall run a scheme sequentially on every project selected in project management.
**Details:**
- Preconditions: directories/projects have been loaded into project management; a scheme exists.
- The user multi-selects projects (Ctrl-click) in the project tree and invokes "Automated processing" from the context menu or the Organize menu.
- The run dialog shows the scheme drop-down and the actions list of the chosen scheme; OK processes the projects one after the other.
- In this mode the project-wide scope is used (there is no page selection).
**Acceptance:** Select three projects, run a compress+backup scheme, and verify each project was processed in turn.

### AUTO-007 Automated action "Back up data" settings `[core]`
**Shall:** Seized Schematic shall provide settings for the automated project backup action.
**Details:**
- **Method** (radio): *Save additionally* — compress the project to a single-file backup archive in the backup directory; source project untouched. *File off for external editing* — archive written to the backup directory, the source project stays in place but becomes write-protected (its project file changes to the write-protected "filed off" extension, other data remains). *Archive* — archive written to the backup directory, the source project data is removed from disk except for a single information file; project file changes to the "archived" extension.
- **Backup file name** (text, default is the project name; a browse button opens a file chooser to pick an existing backup name).
- **Backup directory** (text with browse button; any directory on any drive; a popup item "Insert path variable" opens a path-variable chooser).
- **Automatically copy referenced files** (checkbox): external documents and image files that are referenced but not stored in the project are first copied into the project into its document subdirectory and image subdirectory; each stored file goes into its own subdirectory named after the source directory; files placed manually carry a leading "M" in the directory name.
- This corresponds to the `backup` action (AUTO-019).
**UI:** Dialog with the fields above, OK/Cancel.
**Acceptance:** Run with method *Archive*; afterwards the source folder contains only the info file and the archive exists in the backup directory.

### AUTO-008 Command-line invocation `[core]`
**Shall:** Seized Schematic shall support starting the application from an OS command line with at most one action and its parameters.
**Details:**
- Syntax: `seized-schematic [general parameters] ActionName /Param1:value1 /Param2:value2 ...`
- Exactly one action per call. Every token after the action name starting with `/` or `-` is passed to the action as a parameter.
- General parameters (AUTO-009) must precede the action name.
- Action and parameter names are case sensitive.
- If a project parameter is missing for an automatic action, the most recently opened project is used.
- Without `/Auto`, the application stays open after the action; without suitable window/quiet parameters, dialogs can appear. Combining no-splash, hidden frame, auto-exit and quiet gives a fully invisible batch run (start, run, exit).
- Failures during execution are logged to the system messages.
**Acceptance:** `seized-schematic /NoSplash /Frame:0 /Auto /Quiet print /TYPE:PAGES /PROJECTNAME:... /PAGENAME:...` prints the page, shows no window, and exits.

### AUTO-009 General command-line parameters `[core]`
**Shall:** Seized Schematic shall evaluate the following general parameters on startup.
**Details:**
| Parameter | Effect |
|---|---|
| `/NoLoadWorkspace` | Do not load or recreate the workspace (window layout). |
| `/NoSplash` | Suppress splash screen. |
| `/Language:<code>` | Start with the given dialog language (e.g. `en_US`) without changing the stored setting; only works if the language is installed (and licensed). |
| `/Auto` | Exit after the command line has been executed. |
| `/Quiet` | Suppress dialogs while the command runs. |
| `/Frame:<n>` | Main-window state: 0 hidden, 1 original size and position, 2 minimized, 3 maximized. |
| `/Setup:<v>` | Reset to installation defaults and back up databases: `0` = user, workstation and company settings; `USER`; `STATION`; `COMPANY` — only that settings level. |
| `/PathsScheme:<name>` | Use a predefined directory-settings scheme; if it does not exist the default scheme is used. |
| `/Variant:<name>` | Select the licensed program variant (needed only when starting through the platform launcher). |
| `/User:<name>` | User settings to use; with rights management it also names the account. |
| `/Password:<pw>` | Password for `/User` when rights management is active. |
| `/Station:<name>` | Workstation settings to use. |
| `/Company:<name>` | Company settings to use. |
| `/SystemConfiguration:<name>` | Scheme name of the system configuration. |
| `/NoRemoting:<0/1>` | 1 = do not start the remote control server; default 0 = start it if the settings allow it (UI-052). |
| `/License:<file>` | Path of a license pre-definition file (with extension). |
| `/UseLastOpenedProjects:<0/1/2>` | 0 never reopen recent projects; 1 reopen them; 2 reopen them only when no action is on the command line. When an action is given, previous projects are not reopened by default. |
**Acceptance:** `/Frame:2 /UseLastOpenedProjects:0` starts minimized with no project loaded.

### AUTO-010 Scripting facility overview `[core]`
**Shall:** Seized Schematic shall execute user scripts written in an embedded language with access to the application automation API.
**Details:**
- Scripts are always plain-text source files; on start they are loaded, compiled/interpreted and executed. (Language choice is an implementation decision; the facility shall at least support one embedded language, and source-compatible import of legacy scripts is `[later]`.)
- Two kinds: simple scripts started with "Run" (function runs once) and permanently registered scripts started with "Load" and removed with "Unload".
- Capabilities: run a function once; start from command line with additional parameters; run automatic actions; read and change user/station/company settings; add new actions (and place them in the ribbon as commands); react to application events including program start and shutdown.
- Automated processing (AUTO-001) is itself implemented on generated scripts.
- Script sandbox: a script can use the standard base libraries of the scripting runtime (system, XML, drawing, forms), the platform's base, application-framework, GUI and master-data API modules, and the JSON library; referencing further external assemblies/modules is not allowed.
**Acceptance:** A script that references an unlisted module fails to load and writes a system message.

### AUTO-011 Simple script structure and parameters `[core]`
**Shall:** Seized Schematic shall execute a simple script through its single entry function marked as start function, passing named command-line parameters as function arguments.
**Details:**
- A simple script has at least one public class with at least one function; exactly one function across the file must carry the start attribute, though classes and further functions are free.
- Command-line call: `ExecuteScript /ScriptFile:<file> /Param1:v1 /Param2:v2 ...`. Each additional parameter (Param1, Param2, ...) is bound in order to the start function's parameters (string typed). **All** parameters declared by the function must be supplied; otherwise the script is not executed.
- Combined with hidden-window/auto-exit general parameters the script runs invisibly.
**Acceptance:** A start function with three string arguments run with only two parameters does not execute and logs an error.

### AUTO-012 Scripts that call actions `[core]`
**Shall:** Seized Schematic shall allow a script to run any script-enabled action by building a calling context and executing it by name.
**Details:**
- Pattern: create a calling-context object, add each action parameter as name/value (all values are strings), then execute the action by its name through the command-line interpreter component.
- The scheme-generated scripts follow this pattern. A generated script contains an auto-filled project-name argument/handling; before such a script is run as a standalone simple script (via "Run"), the auto project-name function and the line using it must be removed (or the script edited to pass a project explicitly).
- Example scenario: print one copy of one page of a project to a named printer, collate off, reverse off.
**Acceptance:** A script that sets the print parameters and executes the print action produces the expected output.

### AUTO-013 Scripts for settings `[core]`
**Shall:** Seized Schematic shall let scripts read and write user, workstation and company settings by their setting names.
**Details:**
- Typed accessors: boolean, string, integer, etc. (get/set pairs), each taking the setting name, value and an index (default 0).
- Not applicable to project settings (those use the project-setting action, see AUTO-049).
- Discovering a setting name: a hidden option (settable by a script writing a boolean user setting for an extended context menu) makes the settings dialog show a context-menu item "Copy path for setting to clipboard" after restart; its output is a hierarchical name such as `USER.SYSTEM.GUI.SHOW_PROPERTY_NR`.
**Acceptance:** A script sets a boolean user setting; the settings dialog shows the checkbox ticked.

### AUTO-014 Script attributes `[core]`
**Shall:** Seized Schematic shall recognize function attributes that declare the role of a script function.
**Details:**
| Attribute | Role |
|---|---|
| Start | Entry function of a simple script; may take parameters. |
| DeclareAction | Registers the function as a new named action (name given as the attribute argument). |
| DeclareEventHandler | Function reacts to system events (including start/close of the application). |
| DeclareMenu | Function is offered as a popup menu item. |
| DeclareRegister | Function invoked when the script file is added (registered). |
| DeclareUnregister | Function invoked just before the script is removed. |
**Acceptance:** A script with a DeclareRegister function runs it once at registration.

### AUTO-015 Scripts that declare new actions `[core]`
**Shall:** Seized Schematic shall let scripts add new actions, menu items and event handlers by loading them, as opposed to running them.
**Details:**
- Loading does not call the start function; it registers the declared functions.
- A function marked with the declare-action attribute and a name becomes an action under that name; it can then be used from the command line, from scripts and as a ribbon command like any built-in action.
- A loaded script is registered persistently and is loaded automatically on every later start until unloaded.
**Acceptance:** Load a script declaring action "MyScriptAction", restart, call it from the command line, it runs.

### AUTO-016 Run, load and unload scripts `[core]`
**Shall:** Seized Schematic shall provide commands to run, load and unload scripts.
**Details:**
- Locations: application menu > Extras > Extensions > Interfaces > Scripts (Run, Load, Unload).
- *Run:* file chooser filtered to supported script types; opening the file executes its start function. Errors go to the system messages.
- *Load:* same chooser; registers the script (needs declare-action / event-handler / menu attributes). Load-time errors go to system messages. Persisted for next start.
- *Unload:* dialog with list "Registered scripts"; selecting one and OK deactivates it and stops auto-loading on the next start.
**UI:** File dialog with file-type filter; Unload dialog with registered-scripts list.
**Acceptance:** Unload a script, restart: it no longer registers its action.

### AUTO-017 Actions concept and channel matrix `[core]`
**Shall:** Seized Schematic shall implement program features with visible effect as named actions and expose a defined subset to three channels.
**Details:**
- All ribbon commands are linked to actions.
- Channels: command line, scripts, ribbon customization (predefined commands in the customize dialog). The automatic scheme-generated scripts use actions too.
- Case rules: action names and parameter names are case-sensitive wherever used.
- Matrix of action availability (C = command line, S = script, R = ribbon-customization command):

| Action | C | S | R |
|---|---|---|---|
| backup, changelayer, check, compress, devicelist, edit, export, export3D, ExportNCData, exportProductionWiring, ExportSegmentsTemplate, exportToGraphics, generate, generatemacros, GraphicalLayerTable, import, import3d, ImportPrePlanningData, ImportSegmentsTemplate, InsertModelView, masterdata, ExportRibbon, ImportRibbon, partslist, partsmanagementapi, plcservice, preparemacros, print, ProjectAction, ProjectOpen, Renumber, reports, restore, subprojects, SwitchProjectType, synchronize, Topology, translate, UpdateSegmentsFilling, UniteNetPoints, RemoveSuperfluousNetPoints, UpdateMacros, ExternalEditExport, ExternalEditImport, RemoveRepresentationType, ExportPartsForEdit, ImportPartsFromEdit, DeviceSelection, SelectPart, UpdateDetailPlanning, UpgradeProjects, ConvertTemplates, Preview, ExportSettings, ExportUserProperties, ImportUserProperties | yes | yes | no (except those below) |
| label, projectmanagement, search, SetSetting, SetProjectSetting, ExportConnectionsForEdit, ExportFunctionsForEdit, ExportPagesForEdit, ImportSettings, InsertDevice, CalcEnclosureWeight, ExportEnclosureMachiningAml, SetPartsDataSource | yes | yes | yes |
| CreateEngravingText, CorrectConnections, ExecuteScript | yes | no | yes |
| CleanWorkspace, RegisterModule, RegisterScript, UnregisterScript, RegisterAddon, UnregisterAddon | yes | no | no |
| OpenWorkspace, SaveWorkspace, ClosePages, RedrawEditor, InsertSymbol, SetPageProperty, SetProjectProperty, SetProperty | no | no | yes |
| GetProperty, GetPageProperty, GetProjectProperty, RegisterPropertyEditor, selectionset | no | yes | no |
| StartInteraction | no | yes | yes |
| RunExternalProgram | no | no | yes |
- Further detail of each action is in AUTO-018 to AUTO-056.
**Acceptance:** `RegisterScript` from the command line works; calling `GetProperty` from the command line is rejected as unsupported.

### AUTO-018 Project selection, page selection and wrapper actions `[core]`
**Shall:** Seized Schematic shall provide the actions `edit`, `ProjectOpen` and `ProjectAction` and the shared project/page resolution rules.
**Details:**
- **edit** — open a project or a page or position: `PROJECTNAME`; `PAGENAME` (page to open; required whenever `X`,`Y` used); `DEVICENAME` (jump to the page of this device tag); `X`,`Y` (cursor position on the page, valid only with `PAGENAME`); `INSTALLATIONSPACE` (open a layout space; cannot be combined with `PAGENAME`); `DEVICENAME3D` (item within the layout space); `IGNOREWHENOPEN`=1 (no error when the project is already open).
- **ProjectOpen** — `Project` (full path), `OpenMode`: STANDARD (editable; several users can edit at once in multi-user mode), READONLY, EXCLUSIVE (other users locked out).
- **ProjectAction** — runs another action for a project and then closes the project: `Project`, `Action` (the action to run followed by its parameters), `NOCLOSE`=1 (keep project open afterwards; default closes), `OpenMode` as above. Needed in front of any other action when starting from the OS command line without a project parameter.
**Acceptance:** `edit` with PAGENAME and X,Y opens that page with the cursor at the coordinates.

### AUTO-019 Action `backup` `[core]`
**Shall:** Seized Schematic shall provide the `backup` action for projects and master data.
**Details:**
- `TYPE`: PROJECT or MASTERDATA. `PROJECTNAME` (project case; same rule as in AUTO-018). `ARCHIVENAME` (file name only, no path), `DESTINATIONPATH` (target dir), `COMMENT` (optional; stored in the project's backup-comment property, no default).
- Project options: `AUTOCOPYREFDATA` (default 0; copy referenced external documents/images into the project folders before backup; applies to PROJECT), `INCLEXTDOCS` (default 0), `INCLIMAGES` (default 0); images and documents already stored in the project are always backed up. `BACKUPMETHOD`: BACKUP, SOURCEOUT (filed off), ARCHIVE.
- Master-data options: `MDTYPE` (symbols, macros, forms, parts data, dictionaries/languages, plot frames, user/workstation data), `SOURCEPATH` (source directory), `FILENAME` (file with or without path; extension required; wildcards allowed such as `*.ext`, `*.*`, or a name suffix pattern).
- No-project call for master data does not need a project.
**Acceptance:** Backing up plot frames with `FILENAME:*.<ext>` bundles all matching files into one archive.

### AUTO-020 Action `restore` `[core]`
**Shall:** Seized Schematic shall provide a `restore` action for projects and master data.
**Details:**
- `TYPE`: PROJECT or MASTERDATA. `ARCHIVENAME` (archive to restore, with path). PROJECT: `PROJECTNAME` (target project), `UNPACKPROJECT` (default 0; 1 only when the archive is a zipped project that is to be unpacked), `MODE` (default 0 = restore without the project-info file, 1 = include the project-info file). MASTERDATA: `DESTINATIONPATH` (where to restore).
**Acceptance:** Restoring a master-data archive writes files to DESTINATIONPATH.

### AUTO-021 Action `check` `[core]`
**Shall:** Seized Schematic shall provide the `check` action to run verification schemes on pages or projects.
**Details:**
- `TYPE`: PROJECT, PAGES, INSTALLATIONSPACE (layout space check), ONLYCOMPLETED (only completed messages of the project), PARTS.
- `VERIFICATIONSCHEME` (name only; default = last used scheme), `USEPAGEFILTER` (default 0), `PAGENAME`, `SELn` (page object ID; effective for page checks), `INSTALLATIONSPACENAME` (layout space name).
- Page selection precedence per common conventions. If TYPE=PROJECT and no project is given, the last project is checked.
- Messages are written to message management.
**Acceptance:** `check /TYPE:PROJECT /VERIFICATIONSCHEME:Offline` fills message management with results of that scheme.

### AUTO-022 Layer actions `changelayer` and `GraphicalLayerTable` `[core]`
**Shall:** Seized Schematic shall provide actions to change layer properties and to import/export the layer table.
**Details:**
- **changelayer:** `PROJECTNAME`; `LAYER` (layer name); optional `VISIBLE` (default 1), `PRINTED` (default 1), `TEXTHEIGHT` (font size of the layer), `COLORID` (color), `TRANSPARENCY` (3D layers, 0.0–1.0). Several layers in one call: suffix the layer parameter and all following ones with the same counter (`LAYER1`,`VISIBLE1`,`COLORID1`, `LAYER2`, ... up to at least 15).
- **GraphicalLayerTable:** `TYPE` IMPORT or EXPORT; `PROJECTNAME`; `IMPORTFILE` / `EXPORTFILE` (layer configuration file with path).
**Acceptance:** Setting two layers in one call changes both; export then import into another project reproduces the layer table.

### AUTO-023 Project maintenance actions `[core]`
**Shall:** Seized Schematic shall provide actions for compressing, updating master data, switching project type, handling sub-projects, and synchronizing data.
**Details:**
- **compress:** `PROJECTNAME`, `CONFIGSCHEME` (compression config; default last used; empty string = last used).
- **masterdata:** `TYPE`=UPDATEPROJECT updates the project's stored master data; `PROJECTNAME`.
- **SwitchProjectType:** `PROJECTNAME`; `PROJECTTYPE` 1 = schematic project, 2 = macro project; omit to toggle to the other type.
- **subprojects:** `TYPE` FILEOFF or STORE; `PROJECTNAME` (must be given on the command line and the project must be opened exclusively); `DESTINATIONPATH` (default is the projects directory variable); `SPNR` (sub-project number); `EXPANDONLY` (default no).
- **synchronize:** `TYPE`: MULTILINE, SINGLELINE, OVERVIEW (synchronize those representation types), SYSTEMPARTSTOPROJECT (copy system parts into project), PARTSTOSYSTEM (copy project parts into system master data); `STOREMODE` (only for SYSTEMPARTSTOPROJECT): 0 add new only (default), 1 overwrite existing only, 2 overwrite existing and add new.
**Acceptance:** SwitchProjectType without PROJECTTYPE flips a schematic project to a macro project.

### AUTO-024 Action `projectmanagement` and project maintenance `[core]`
**Shall:** Seized Schematic shall provide a `projectmanagement` action covering project-management tasks.
**Details:**
- `TYPE`: READPROJECTINFO (load project info from an XML file into the project), PUBLISHSMARTPRODUCTION (publish the project for the production-execution companion product `[later]`), CREATESNAPSHOTCOPY (snapshot copy), EXPORTPROPERTYPLACEMENTSSCHEMAS and IMPORTPROPERTYPLACEMENTSSCHEMAS (property arrangement schemes), REORGANIZE (repair/reorganize project; can fix many database-error projects so they open again), CORRECTPROJECTITEMS (correct project), LOADDIRECTORY (scan a directory for projects and load them into project management).
- Parameters: `PROJECTNAME`; `FILENAME` (XML to import / publication path / target project of snapshot copy); `SCHEME` (for CREATESNAPSHOTCOPY and CORRECTPROJECTITEMS); `OVERWRITE` (0 default, 1; only for import of property arrangement schemes that already exist); `EXTENDEDMODE` (0 default, 1; reorganize only); `PROJECTSDIRECTORY` (directory to scan; null/empty = standard projects directory); `SCANSUBDIRECTORIES` (0/1, default 1).
- Also available as ribbon command "Manage project".
**Acceptance:** LOADDIRECTORY without parameters scans the standard directory including subdirectories.

### AUTO-025 Project upgrade and template conversion actions `[core]`
**Shall:** Seized Schematic shall provide actions to upgrade projects to the current database schema and convert old project templates to basic projects.
**Details:**
- **UpgradeProjects:** `Project` (one project) or `Folder` (recursive; all active-project file types). Flags: `Archive` (also upgrade archives, then re-zip), `BaseProject` (also upgrade basic projects, then zip), `UpgradeWriteProtectedProjects`, `UpgradeXMLProjects` (XML-format projects/basic projects), `FileTypes` (explicit list of extensions or `*.*` for all; if given, `Archive`, `BaseProject` and `UpgradeWriteProtectedProjects` are ignored), `PackOriginalProject` (default 1: zip the original after upgrade), `UpdateConnections` (default 0; ignored when `DoDataModelUpgrades`=0), `NoBackup` (default 0), `IgnoreUpgradeBackups` (default 0; skip backup projects named by pattern project-name, version, backup-time in a folder run), `DoDataModelUpgrades` (default 1), `FileDescription` (0 append new text to backup description — default; 1 leave unchanged; 2 replace).
- Behavior: nothing happens if no upgrade is needed (except XML formats); archives are upgraded and re-packed in the same format; a backup archive of each project is created before the upgrade; basic projects are only upgraded on major version change; each upgraded project yields a system message with the result.
- **ConvertTemplates:** `ProjectTemplate` (single file) or `Folder` (recursive); `FileTypes`: all, template type A, template type B. Output: basic projects.
**Acceptance:** Run on a folder; each project gets a backup archive and a result message.

### AUTO-026 Action `SetProjectLanguage` `[core]`
**Shall:** Seized Schematic shall provide an action to set the display languages of a project.
**Details:**
- `PROJECTNAME` (the project must be open; from OS command line use ProjectAction first). `DISPLAY` (languages shown, semicolon-separated). `VARIABLE` (monolingual language: language code or index form `nn_nn` selecting displayed language 1–5). `SOURCE` (source language).
- Does not translate; only changes display settings. For write-protected projects the change is temporary and not stored.
**Acceptance:** Setting `VARIABLE:04_04` selects the 4th display language.

### AUTO-027 Action `export` (project/page export formats) `[core]`
**Shall:** Seized Schematic shall provide the `export` action for exchange and output formats.
**Details:**
- `TYPE` values: project exchange export (PXF/EPJ XML), graphic export of project or pages, DXF/DWG of project or pages, PDF export (new scheme-based types for project and pages; older plain types are deprecated), and DXF-or-DWG scheme variants where the format comes from the scheme.
- General: `PROJECTNAME`; `EXPORTFILE` (for project exchange: base name, extension appended; for scheme-based PDF: required full path/name of the PDF); `EXPORTMASTERDATA` (default 1; project exchange only); `EXPORTCONNECTIONS` (default 0; project exchange only); `PAGENAME` / indexed `PAGENAMEn` (the indexed form is effective for page types and scheme page types); `DESTINATIONPATH` (graphic types: created if missing, a subdirectory named after the project is created; DXF/DWG types: default project directory; ignored with `PAGENAMEn` where the directory comes from the scheme); `USEPAGEFILTER` (only when no page name is given; default 0); `EXPORTSCHEME` (DXF/DWG or PDF scheme; empty/absent = last used); `TARGET` ("Disk" = use DESTINATIONPATH; "FromSettings" = take target from the scheme; case-insensitive; with DXF/DWG pages plus PAGENAMEn it is forced to FromSettings; if omitted for DXF/DWG the target comes from settings and DESTINATIONPATH is ignored); `LANGUAGE` (languages exported, comma-separated; not applicable to texts fixed to a single language; alternative PDF start languages setting does not affect it).
- Graphic options (`FORMAT` default TIF; `COLORDEPTH` default 24; `IMAGEWIDTH` pixels, default 80, height derived from page aspect; `IMAGECOMPRESSION` for TIFF: LZW, RLE, CCITT3, CCITT4, NONE (default); CCITT3/4 and RLE force 1-bit; `BLACKWHITE` default 1). Supported formats and depths: BMP 1/4/8/16/24/32; TIF 1/4/8/24/32; GIF depth irrelevant; PNG and JPG 1/4/8/16/24/32. Black/white does not change file size or dimensions.
- PDF options: `BLACKWHITE` extended values 1 black/white, 2 grayscale, 3 white-inverted (black/white plus white graphic elements with specific light colors turned black); `USEZOOM` (jump from navigation pages to components uses a zoom window centering the component), `ZOOMLEVEL` (1–3500 mm height of the shown section; irrelevant if USEZOOM=0), `USESIMPLELINK` (1 simple link only; 0 three-way jumps for all components), `FASTWEBVIEW`, `READONLYEXPORT` (write-protected PDF), `USEPRINTMARGINS` (default 0), `EXPORTMODEL` (also export 3D models of layout spaces; scheme has additional 3D settings).
**Acceptance:** `export /TYPE:GRAPHICPAGE /PAGENAME:... /FORMAT:BMP /COLORDEPTH:24 /IMAGEWIDTH:1024` produces one BMP of width 1024.

### AUTO-028 Action `exportToGraphics` `[core]`
**Shall:** Seized Schematic shall provide `exportToGraphics` for scheme-driven image export.
**Details:**
- `TYPE` GRAPHICPROJECT or GRAPHICPAGE; `PROJECTNAME`; `PAGENAME` (GRAPHICPAGE only); `EXPORTSCHEME` (provides defaults for all other optional parameters; absent/empty = last used graphic scheme); `DESTINATIONPATH` (created if missing; project export puts files in a subfolder named after the project); `FORMAT`, `COLORDEPTH`, `IMAGEWIDTH`, `IMAGECOMPRESSION` (each: explicit value overrides scheme; otherwise scheme value used; semantics as in AUTO-027); `BLACKWHITE` (default 1); `USEPAGEFILTER` (default 0).
- Page-selection precedence per common conventions.
**Acceptance:** Exporting with `EXPORTSCHEME:Bitmap` uses that scheme's format when FORMAT is not given.

### AUTO-029 Action `export3D` and `import3d` `[core]`
**Shall:** Seized Schematic shall provide actions for 3D exchange.
**Details:**
- **export3D:** `TYPE` STEP or JT; `PROJECTNAME`; `INSTALLATIONSPACENAME` / `INSTALLATIONSPACENAMEn` (layout spaces to export); `STRUCTURE` / `STRUCTUREn` (structure identifier disambiguating same-named layout spaces; if the name is not unique and no structure is given, all matching spaces export under the same name); `DESTINATIONPATH` (created if missing); `EXPORTSCHEME` (STEP export scheme; absent/empty = last used); `SEPARATEFILES` (STEP: 1 = one file per layout space, 0 = per-space files named after the layout space name property — see note); `FILENAME` (JT only).
- **import3d:** `TYPE` STEP, DESIGNSPACE (design spaces from STEP), JT; `PROJECTNAME`; `IMPORTFILE`; `SCHEME` (import scheme; absent/empty = last used).
**Acceptance:** Exporting layout spaces BR1 and BR2 to STEP produces files in DESTINATIONPATH.

### AUTO-030 Action `import` `[core]`
**Shall:** Seized Schematic shall provide `import` for project exchange files, CAD drawings and PDF comments.
**Details:**
- `TYPE`: PXFPROJECT (exchange-format project), DXFDWGFILES (DXF/DWG drawings into macros), DXFPAGE, DWGPAGE (insert one drawing into a page), PDFCOMMENTS (import comments from PDF into the project).
- `PROJECTNAME` (required for PDFCOMMENTS; otherwise optional per common rule). `IMPORTFILE` (file to import). `SOURCEPATH` (DXFDWGFILES: directory of source drawings). `DESTINATIONPATH` (DXFDWGFILES: where imported projects/macros are saved; created if missing). `IMPORTSCHEME` (DXF/DWG import scheme name; absent/empty = last used). Page-insertion options: `PAGENAME`, `XSCALE` and `YSCALE` (default 1), `XOFFSET` and `YOFFSET` (default 0).
**Acceptance:** Inserting a DWG with scale 0.5 and offset 100,100 places it accordingly on the page.

### AUTO-031 Action `devicelist` `[core]`
**Shall:** Seized Schematic shall import, export and delete device lists via an action.
**Details:**
- `TYPE`: IMPORT, EXPORT, DELETE. `PROJECTNAME`. `IMPORTFILE`/`EXPORTFILE` (path and name). `FORMAT` (default XML; also text and CSV importers, or user-defined formats).
**Acceptance:** Export to XML then delete then import restores the list.

### AUTO-032 Action `partslist` `[core]`
**Shall:** Seized Schematic shall import/export bills of materials and manage stored part properties via an action.
**Details:**
- `TYPE`: IMPORT, EXPORT (bills of materials of the project), IMPORTTOSYSTEM and EXPORTFROMSYSTEM (parts management), DELETESTOREDPROPERTIES (remove saved part properties from the project).
- `PROJECTNAME`; `IMPORTFILE` (IMPORT); `EXPORTFILE` (EXPORT; extension appended automatically).
- `FORMAT`: for BOM import/export, XML (default) or CSV converter; for IMPORTTOSYSTEM the parts-management XML import format (default); for EXPORTFROMSYSTEM the parts-management XML export format (default).
- `FIELDASSIGNMENTSCHEME` (field assignment for part import), `MODE` (0 add new only default, 1 update existing only, 2 update and add; invalid value → 0), `ADDITIONAL_LANGUAGE` (IMPORTTOSYSTEM: 1 merges multilingual values into existing translations; absent → file replaces multilingual values), `CONFIGSCHEME` (for deleting stored properties; default last used).
**Acceptance:** Import with MODE:2 updates matching parts and adds new ones.

### AUTO-033 Action `partsmanagementapi` `[core]`
**Shall:** Seized Schematic shall provide an API-style export/import of parts-management records via an action.
**Details:**
- `TYPE`: IMPORT; EXPORT (records selected by the record-identifier parameters); EXPORTPARTS, EXPORTMANUFACTURERS, EXPORTCONSTRUCTIONS (drilling patterns), EXPORTCONNECTIONPATTERNS, EXPORTACCESSORYLISTS, EXPORTACCESSORYPLACEMENTS (lists with only the requested number of properties).
- Common: `IMPORTFILE`, `EXPORTFILE` (extension appended automatically), `FORMAT` (XML import/export default; an alternative component-data file format is also supported for import/export; user formats allowed), `MODE` (0/1/2 as above), `ADDITIONAL_LANGUAGE` (IMPORT only), `FILTERSCHEME` (export filter for parts; default empty).
- Record selection: `PARTNUMBER`, `MANUFACTURER` (full address name), `CONSTRUCTION` (drilling pattern name), `CONNECTIONPOINTPATTERN`, `ACCESSORYLIST`, `ACCESSORYPLACEMENT`; to export several records of a type append counters (`PARTNUMBER1`, `PARTNUMBER2`, ...).
- Property filter for list exports: pairs `PROPERTYIDn` (part property identifier) and `PROPERTYVALUEn` (value) with equal counters.
**Acceptance:** `EXPORTPARTS` with two property filter pairs returns only parts matching both.

### AUTO-034 Action `plcservice` `[ext]`
**Shall:** Seized Schematic shall provide PLC data exchange and PLC schematic generation via an action.
**Details:**
- `TYPE`: BUSDATAEXPORT, BUSDATAIMPORT, GENERATEPLCSCHEMATIC, EXPORTADDRESSOVERVIEW (address space assignment), EXPORTASSIGNMENTLIST.
- `PROJECTNAME` (required); `LANGUAGE` (export/import and assignment list).
- `CONVERTERID` (BUSDATAEXPORT/IMPORT) chooses the PLC engineering tool exchange: AutomationML-based converters for Beckhoff TwinCAT 3, Bosch Nexeed Automation, logi.cals logi.CAD 3, Mitsubishi iQ Works (two versions), Phoenix Contact PLCnext Engineer, Rockwell Studio 5000, Siemens TIA Portal (several versions) and TIA Selection Tool, a generic PLC AutomationML format; XML-based converters for ABB Automation Builder, B&R Automation Studio, Bosch Rexroth IndraWorks, Schneider Unity Pro, Siemens STEP 7 (classic), and a generic PLC XML format.
- Export-side: `CONFIGURATIONPROJECT` (PLC configuration project name; export, address overview, assignment list), `DESTINATIONFILE`, `OVERWRITE` (default 0), `FORMAT` (export file format), `EXPORTPORTSPECIFICINTERCONNECTION`, `EXPORTACCESSORIES`, `EXPORTDRIVES`, `EXPORTDEVICESPECIFICCONFIGURATIONVALUES` (each 0/1; default = current UI setting).
- Import-side: `SOURCEFILE`, `IMPORTMATCH`: 0 match on internal object IDs, 1 match on identifying names (a comparison dialog may open so the user selects the function to update), 2 no matching, new functions for everything. Matched functions get property updates; unmatched imported objects become new functions.
- Schematic generation: `CONFIGFILE`, flags `SINGLELINEPAGES`, `MULTILINEPAGES`, `OVERVIEWS`, `RACKOVERVIEWS` (each 0/1; default 0).
- Address overview / assignment list: `PLCSTATION`, `PLCCPU`; assignment list output file via an assignment-list file name parameter.
**Acceptance:** Export with a generic converter and import the file with IMPORTMATCH:0 recreates no duplicates.

### AUTO-035 Manufacturing exports: `ExportNCData`, `exportProductionWiring`, `label` `[core]`
**Shall:** Seized Schematic shall provide actions for machine data, wire-processing data and labeling output.
**Details:**
- **ExportNCData:** `MachineType` required: NC machine (Steinhauer-style), Perforex BC, NC DXF, drilling template, Perforex LC, copper NC, copper DXF, pipe bending. `MachineName` required (a machine entry defined in settings). `PROJECTNAME`; `USESELECTION` (0/1, default 0; only without PROJECTNAME); `TargetDirectory` (overrides the settings output directory); `MaterialName` (Perforex machines and copper NC only: material taken from the machine settings).
- **exportProductionWiring:** `MachineType` required: Komax, CadCabel, Steinhauer PWA, Metzner, general wire parts list, Rittal wire terminal WT. `MachineName` required. `PROJECTNAME`, `USESELECTION`, `TargetDirectory`, `FileName` (override settings), `LANGUAGE`, `MultipleConnections` (1 re-export wires already exported; 0 default only new).
- **label:** export of manufacturing/labeling data. `PROJECTNAME`; `CONFIGSCHEME` (default last used, empty also = last used); `FILTERSCHEME` (default last used; if absent no filtering); `SORTSCHEME` (default = scheme named in the configuration; if absent no sorting); `LANGUAGE`; `DESTINATIONFILE` (txt, xls or xml, matching the format defined in the config scheme); `RECREPEAT` (copies per label, ≥1, default 1); `TASKREPEAT` (repeats of whole output, ≥1, default 1); `SHOWOUTPUT` (default 0); `USESELECTION` (default 0). Unlike the menu command, the action always outputs the whole project unless USESELECTION=1.
- Also reachable as ribbon commands (labeling).
**Acceptance:** `label` with RECREPEAT:3 writes each label three times.

### AUTO-036 Enclosure and wiring helpers `[ext]`
**Shall:** Seized Schematic shall provide actions for enclosure machining export, enclosure total weight, and engraving text.
**Details:**
- **ExportEnclosureMachiningAml:** `ProjectPath` (project must be open; default current project); `FileName` (full path; if omitted a dialog asks; overwrite prompt if file exists); `DatabaseId` (project ID alternative); `WholeProject` (entire project vs selected objects); `ConfigScheme` (default last used). Output: AutomationML for the Rittal RiPanel processing center.
- **CalcEnclosureWeight:** `ProjectName` (a not-open project is opened and closed again; otherwise the current one); `DatabaseId` (project must already be open; ignored if ProjectName is given); `CabinetTotalWeight` (total weight per enclosure written into the weight property of each enclosure's part placement).
- **CreateEngravingText:** builds engraving text from the device tags of cable source and target. `Complete`: 0/absent shortens according to the automotive-group (VASS) convention by removing from the left those structure identifiers equal in source and target; 1 retains identical location designations.
**Acceptance:** `CreateEngravingText /Complete:0` removes shared leading structure identifiers.

### AUTO-037 Action `generate` (connections/cables) `[core]`
**Shall:** Seized Schematic shall provide an action to generate connections and cables.
**Details:**
- `TYPE`: CONNECTIONS or CABLES; `PROJECTNAME`.
- Cable-only: `CREATIONSCHEME` (default last used), `NUMBERINGSCHEME` (default last), `AUTOSELECTSCHEME` (default last), `REGENERATECONNS` (default 1; regenerate connections first), `KEEPOLDNAMES` (default 1), `STARTVALUE` (default 1) and `STEPVALUE` (default 1) for the device-tag counter, `ONLYAUTOCABLES` (default 1; cable selection only for auto-generated cables).
- Connection-only: `REBUILDALLCONNECTIONS` (1 regenerate all; otherwise update only); `PAGENAME`; `USEPAGEFILTER` (default 0); `PAGEFILTERNAME` (only pages passing that named filter); `PAGENAMEn`; `SELn`.
**Acceptance:** `generate /TYPE:CABLES /KEEPOLDNAMES:0 /STARTVALUE:5 /STEPVALUE:2` numbers cables 5, 7, 9...

### AUTO-038 Action `reports` `[core]`
**Shall:** Seized Schematic shall provide an action to generate and update reports and report-like views.
**Details:**
- `TYPE`: PROJECT (generate all reports), UPDATEPROJECT (update the entire project's reports), PAGES (update all reports of the same report type as the given pages — only that type), UPDATEMODELVIEWPAGES (update model views on given pages), CREATEMODELVIEWS, CREATECOPPERUNFOLDS, CREATEDRILLINGVIEWS.
- `PROJECTNAME`; page controls (for PAGES, UPDATEMODELVIEWPAGES): `PAGENAME`, `USEPAGEFILTER` (default 0), `PAGEFILTERNAME`, `PAGENAMEn`, `SELn`; creation controls (for the three CREATE types): `TEMPLATEn` (templates used to build the pages), `REPLACEEXISTING` (replace existing views).
**Acceptance:** `reports /TYPE:PAGES /PAGENAME1:... /PAGENAME2:...` refreshes only reports of those pages' types.

### AUTO-039 Action `Renumber` `[core]`
**Shall:** Seized Schematic shall provide a `Renumber` action for devices, pages, terminals, cables and connections, mirroring the numbering dialogs.
**Details:**
- `TYPE`: DEVICES, PAGES, TERMINALS, CABLES, CONNECTIONS. `PROJECTNAME`. `USESELECTION` (default 0; only without PROJECTNAME).
- Shared: `CONFIGSCHEME` (devices, terminals, cables, connections; default last used), `STARTVALUE` (default 1; devices, pages, terminals, cables), `STEPVALUE` (default 1; same types).
- DEVICES: `FILTERSCHEME` (default last; absent = no filtering), `POSTNUMERATE` (default 0; number devices flagged "?"), `ALSONUMERATEDBYPLC` (default 0), `IDENTIFIER` (e.g. `X*`; when set all devices of that identifier are renumbered regardless of selection), `NUMERATECABLES` (default 0; also number cables whose device tag contains source/target).
- PAGES: `STRUCTUREORIENTED` (default 0; per structure identifier vs consecutive), `KEEPINTERVAL` (default 0; keep increments between the selected pages while shifting with the start value), `KEEPTEXT` (default 0; keep alphabetic part of page name), `SUBPAGES` (0 retain subpages; 1 renumber consecutively from 1, restarting at each main page change; 2 convert into main pages and renumber).
- TERMINALS (also uses POSTNUMERATE default 1 and ALSONUMERATEDBYPLC default 0): `PERMITSORTCHANGE` (default 0), `FILLGAPS` (default 0), `PREFIX` and `SUFFIX` (default 0 = off; the call example passes a literal text, so a non-empty text value shall also be accepted and used as the prefix/suffix), `SEQUENCE` (0 like sorting in navigator, 1 page-based, 2 cable-based, 3 level-based), `EXTENT` (0 selected only; 1 all of the selected strips/plugs), `POTENTIAL_N`, `POTENTIAL_PE`, `POTENTIAL_SH` (each 0 do not modify; 1 do not modify but count in sequence; 2 number), `MULTIPLETERMINALS` (0 do not modify; 1 same number for equal designations that allow it; 2 number individually), `KEEPALPHA` (0 ignore terminals with letters; 1 keep letters, renumber first numeric part, letters-only designations get the old text appended to the new number; 2 renumber everything overwriting).
- CABLES: `KEEPEXISTING` (0 default renumber all; 1 only new/copied cables with "?" identifier), `KEEPIDENTIFIER` (0 default overwrite identifiers from the numbering identifier set; 1 reassign counters only and drop a leading "?").
- CONNECTIONS: per-group `STARTVALUE_n`, `STEPVALUE_n`, `GROUP_n`; `OVERWRITE` (0 all, 1 except manually set, 2 none); `AVOIDIDENTICALDESIGNATIONS` (0 whole project, 1 within selection, 2 none, 3 per counter-reset range); `VISIBILITY` (0 all visible, 1 do not modify — default, 2 visible once per page and range, on the graphically first connection); `MARKASMANUAL`.
**Acceptance:** Page renumbering with start 3, step 10, keep-interval 1 shifts selected pages preserving their spacing.

### AUTO-040 Action `translate` `[core]`
**Shall:** Seized Schematic shall provide an action for project translation and dictionary exchange.
**Details:**
- `TYPE`: TRANSLATEPROJECT, TRANSLATEPAGES, REMOVELANGUAGE, EXPORTMISSINGTRANSLATIONS (missing-word list), IMPORTTOTRANSDB (import dictionary), EXPORTFROMTRANSDB (export dictionary).
- `PROJECTNAME`; `LANGUAGE` (target language; for REMOVELANGUAGE several languages comma-separated; the project's source language can never be removed); `IMPORTFILE` (dictionary, IMPORTTOTRANSDB); `EXPORTFILE` (missing-word list file, EXPORTMISSINGTRANSLATIONS); `CONVERTER` (format; defaults: native XML for EXPORTFROMTRANSDB; tabular format for IMPORTTOTRANSDB and EXPORTMISSINGTRANSLATIONS).
- Page selection for TRANSLATEPAGES: `USEPAGEFILTER` (default 0), `PAGEFILTERNAME`, `PAGENAME`, `PAGENAMEn`, `SELn`.
**Acceptance:** REMOVELANGUAGE on the source language is rejected.

### AUTO-041 Action `search` `[core]`
**Shall:** Seized Schematic shall provide a `search` action.
**Details:**
- `TYPE`: DEVICETAG, ALLPROPERTIES, TEXTS, PAGEDATA, PROJECTDATA. `PROJECTNAME`. `SEARCHITEM` (text to find).
- Options (each optional 0/1, default = last UI value): `CASESENSITIVE`, `WHOLETEXT`, `LOGICPAGES`, `GRAPHICPAGES`, `EVALUATIONPAGES` (report pages), `NOTPLACEDFUNCTIONS`. `FILTERSCHEME` (function filter scheme; default none).
- Results appear in the search-results list only when the searched project is open in the UI. Also ribbon capable.
**Acceptance:** A TEXTS search with CASESENSITIVE:1 does not match differently-cased text.

### AUTO-042 Topology and routing actions `[core]`
**Shall:** Seized Schematic shall provide actions for topology routing and routing-path fill capacity.
**Details:**
- **Topology:** `TYPE` RouteConnections (route selected topology connections) or CreateFunctions (auto-create topology functions); `PROJECTNAME`.
- **UpdateSegmentsFilling:** computes the fill capacity of manual routing paths project-wide and stores the value on each routing path (feedback about reserve space). `PROJECTNAME`.
- **ExportSegmentsTemplate / ImportSegmentsTemplate:** write / read segment templates; `PROJECTNAME`; `FILENAME` (full path, mandatory); export also `DESCRIPTION` (multilingual string stored in the file).
**Acceptance:** UpdateSegmentsFilling updates the fill capacity value of all manual routing paths.

### AUTO-043 Net-point cleanup and connection correction actions `[core]`
**Shall:** Seized Schematic shall provide actions that tidy connection and net definition points.
**Details:**
- **CorrectConnections:** collapses the connection definition points of a signal into a single potential definition point per signal whenever their graphical attributes (color, line type and similar) are uniform over the whole signal. Typical after importing from legacy systems. New potential definition points are auto-named with sequential names "correction-1", "correction-2", ...; empty connection definition points are deleted.
- **RemoveSuperfluousNetPoints:** removes unnecessary net definition points; where required places connection definition points on the net's connections so no property is lost. `Quiet`=1 suppresses messages.
- **UniteNetPoints:** where several net definition points exist in one net, merge them into a single one carrying all net-based connections of that net; afterward each net has at most one.
**Acceptance:** After UniteNetPoints every net has at most one net definition point.

### AUTO-044 Macro-related actions `[core]`
**Shall:** Seized Schematic shall provide actions to generate, prepare and update macros and to strip representation types.
**Details:**
- **generatemacros:** from a macro project (only projects whose type is "macro project" are considered): `PROJECTNAME`, `PAGENAMEn`, `INSTALLATIONSPACENAMEn`, `STRUCTUREn` (disambiguation), `WINDOWMACRODIR`, `PAGEMACRODIR`, `FILTERSCHEME` (default last; empty = last), `OVERWRITE` (overwrite mode).
- **preparemacros:** prepare macro-project macros for automatic generation; macro-project only; `PROJECTNAME`, `PAGENAMEn`, `GroupMacroBoxes` (default 1), `GroupPageMacros` (default 0), `SetHandleActive` (default 0; sets "Activate handles").
- **UpdateMacros:** `ProjectName` (a closed project is opened and closed again); without it the selected macro box or an object belonging to one is updated; `AutoAssignLastUsedRecord` assigns last used value set to multiple placeholders.
- **RemoveRepresentationType:** remove one representation type from macros and save them elsewhere: `RepresentationType` (neutral, multi-line, single-line, pair cross-reference, overview, graphic, panel layout, P&I diagram, multi-line fluid, topology, 3D mounting layout, functional), `Source` (file name with/without path; wildcards in extension), `Destination` (directory). If only the type is given, a macro chooser and then a target-directory chooser open.
**Acceptance:** RemoveRepresentationType with Source `*.opwm` writes modified copies to Destination.

### AUTO-045 Model views and preview actions `[ext]`
**Shall:** Seized Schematic shall provide actions to insert model views and to open/close previews.
**Details:**
- **InsertModelView:** required `LAYOUTSPACE`, `PAGENAME`, `X`,`Y` (lower-left corner), `DX`,`DY` (width, height), `VIEWNAME`; `STRUCTURE` required when the layout space name is ambiguous; optional `DESCRIPTION` (multilingual), `ANGLE` (1 rotate 90° counter-clockwise; 2 clockwise), `SELECTIONSCHEME`, `STYLE` (0 wire frame, 1 hidden lines, 2 shaded, 3 hidden lines simplified, 4 shaded simplified), `ITEMLABELING` (labeling scheme), `VIEWPOINT` (0 default, below, above, left, right, front, back, and four isometric corners SE, SW, NE, NW), `ROOTELEMENTS` (base item), `SCALESETTING` (0 automatic, 1 fit, 2 manual), `SCALE` (required for manual), `OBJECTID` (identifying name of the new view).
- **Preview:** `PROJECTNAME` (path variable default applies if no path), `PAGENAME` or `MACRONAME` (window/page macro with extension), `SHOW` (1 open, 0 close).
**Acceptance:** InsertModelView with STYLE 3 and VIEWPOINT front creates a simplified hidden-line front view.

### AUTO-046 External-editing exports and import `[core]`
**Shall:** Seized Schematic shall provide actions to export project data for editing in spreadsheet/text tools and to re-import it.
**Details:**
- **Exports:** `ExportConnectionsForEdit`, `ExportFunctionsForEdit`, `ExportPagesForEdit` (ribbon-capable) and the generic `ExternalEditExport`, plus `ExportPartsForEdit` for parts data. Common parameters: `DatabaseId`/`DATABASEID` (project ID alternative; used if no project name), `ProjectName`/`PROJECTNAME`, `CompleteProject` (all objects vs selected), `ConfigScheme` (default last used; for the generic and parts export, absent scheme opens a prompting dialog), `Language`, `Destination` (txt, xls or xml; format must match the scheme's extension), `ExecutionMode` (0 export only; 1 export and open the external application; 2 edit externally and reload), `ImmediateImport` (mode 2 only; default 0; 1 suppresses the "import now?" query). Connection export adds `IncludeGraphicalConnections` (default 0). Parts export: `COMPLETEPROJECT` means the whole parts database.
- **ExternalEditImport:** `ProjectLink`, `DataConfigurationFile` (external editing configuration file), `ProgressTitle`; modifies properties of functions, pages and/or connections by import.
- **ImportPartsFromEdit:** `DATACONFIGURATIONFILE`, `PROGRESSTITLE`, `SHOWIMPORTMESSAGES` (0 no dialog; 1 summary dialog; absent shows dialog), `IMPORTMODE` (0 add only; 1 update only; 2 both; absent: update, with a query when new records exist), `IDENTIFYBYNAMEINSTEADOFID` (default 0). Identification by object ID suits round trips of the same database; by name suits foreign sources (e.g. ERP) lacking Seized Schematic IDs. With name identification the first column of a spreadsheet must still hold the object type (part, drilling pattern, connection point pattern, accessory list, accessory placement, address) and the second column identifies sub-records (function template, assembly item, manufacturing drilling pattern, accessory, safety values; pattern positions; list positions; placement positions) as "subtype (parent type:subtype/index)" where index is the row in the corresponding tab; sub-records must directly follow their parent row.
**Acceptance:** Export parts with ExecutionMode 2 and ImmediateImport 1: edited values are imported without a prompt.

### AUTO-047 Property get/set actions `[core]`
**Shall:** Seized Schematic shall provide actions to read and write properties of the selected object, page or project by property identifier.
**Details:**
- **GetProperty** (selected object in the graphical editor), **GetPageProperty** (selected page), **GetProjectProperty** (selected project): parameters `PropertyId`, `PropertyIdentName` (for user-defined properties), `PropertyIndex` (usually 0); output `PropertyValue` returned in the calling context (script channel only).
- **SetProperty** (all selected objects), **SetPageProperty**, **SetProjectProperty**: same identity parameters plus `PropertyValue` as the new value. Ribbon-capable ("Set component property" etc.).
- Property identity is either a property number or the identifying name of a user-defined property.
**Acceptance:** Setting a page property via the action changes it on the selected page.

### AUTO-048 Selection-set action and part selection result action `[core]`
**Shall:** Seized Schematic shall provide actions that return the current UI selection to a script.
**Details:**
- **selectionset** `TYPE`: PROJECT (current project), PROJECTS (selected projects), PAGES (selected pages), LAYOUTSPACES (selected layout spaces). Results are written to the calling context: parameter PROJECT = full project path with extension; PROJECTS = paths separated by semicolons; PAGES = page names separated by semicolons; LAYOUTSPACES = names separated by semicolons.
- **SelectPart** — starts the part selection dialog; returns `SelectedPartsCount` and per selected part `PartNo(no)`, `Variant(no)`, `PartType(no)` with index no = 1, 2, ...; input `DatabaseId`.
**Acceptance:** With three pages selected, selectionset PAGES returns "p1;p2;p3".

### AUTO-049 Settings actions `[core]`
**Shall:** Seized Schematic shall provide actions to set settings and to export/import settings files.
**Details:**
- **SetSetting:** `set` (setting name), `Index` (default 0), `value`. Applies to user, workstation and company settings (ribbon: "Define setting").
- **SetProjectSetting:** `Project` (optional; default selected project), `set`, `Index`, `value` (ribbon: "Set project setting").
- **ExportSettings:** `Node` (settings subtree; only "PROJECT" exports all project settings; no node exports all), `XMLFile` (target; path variables allowed), `prj` (open project name, for project settings).
- **ImportSettings:** `XMLFile` (previously exported file); `Node` (omit = all user, workstation and company settings; category name USER, STATION or COMPANY = that whole category; category prefix + dot + settings-block name = only that block; for project settings give only the block name without category); `Project` (target project; mandatory and only used for project settings); `Option` INSERT (add if missing), OVERWRITE (settings and defaults replaced), UPDATE (settings replaced).
**Acceptance:** Export USER, import with INSERT into a clean profile: missing settings appear, existing remain.

### AUTO-050 Ribbon import/export, workspace and editor-state actions `[core]`
**Shall:** Seized Schematic shall provide actions for ribbon definitions, workspaces and editor state.
**Details:**
- **ExportRibbon / ImportRibbon:** `FileName` (XML with path; optional on export).
- **OpenWorkspace**, **SaveWorkspace**, **CleanWorkspace:** `Workspacename` (workspace name; for CleanWorkspace omitted = last used workspace is deleted); `Silent` (suppress all dialogs).
- **ClosePages:** closes all selected pages; no parameters. **RedrawEditor:** rebuilds the graphical editor image; no parameters.
**Acceptance:** SaveWorkspace then CleanWorkspace removes the workspace.

### AUTO-051 Editing interaction action `[core]`
**Shall:** Seized Schematic shall provide `StartInteraction` to start a graphical-editor interaction with preset values.
**Details:**
- `Name` selects the interaction: format connection graphics (connection/potential definition points), format graphic elements, format component (symbol) texts, format text, insert macro.
- Parameter values: a literal sets the property; `?` leaves it unchanged; unused parameters may simply be deleted. Lengths accept `mm` or inch units. Sentinel `bylayer` means take from layer.
- Allowed parameter sets:
  - *Connection graphics:* `width`, `color`, `type` (line type), `patternlength`.
  - *Graphic elements:* `width`, `color`, `type`, `patternlength`, `lineendstyle` (round, rectangular, flat, by layer), `visible` (0/1/by layer), `filled`, `rounded` (rectangles), `radius` (corner radius), `transparency` (0.0–1.0, 1.0 = fully transparent, or by layer; for 3D objects).
  - *Component and text formats:* `language` (all languages horizontally, all languages vertically, one variable language, or a locale code), `height` (font size), `color`, `justification` (nine standard alignments, three baseline alignments, special alignments for path function texts including legacy ones for DIN/US and JIC), `angle` (0, ±45, ±90, ±135, 180), `font` (index into the ten company font slots), `visible`, `bold`, `italic`, `underline`, `showtextbox` (none, rectangle, ellipse, by layer; text interaction additionally oval), `setframeactive`, `showframe`, `framewidth`, `frameheight`, `adjustframe` (fit-to-box modes: do not fit; fixed width no hyphenation; fixed height no hyphenation; hyphenate; fixed width hyphenate; remove breaks; and combinations), `sizefromsettings`, `leaderline`, `linespacing` (1 = single), `layer`; component format additionally `propertyId`/`propertyIndex` (restrict to one placed property; else all placed property texts) and `paragraphspacing`; text format additionally `donttranslate`.
  - *Insert macro:* `filename` (if absent a macro chooser opens), `variant` (A–P as 0–15), `RepresentationType` (multi-line, single-line, pair cross-reference, overview, graphic, panel layout, P&I diagram, multi-line fluid, topology, 3D mounting layout, functional, pre-planning, function overview for fluid power).
- Color values: indexed palette 0–256 with predefined entries black, red, yellow, green, cyan, blue, magenta, white, light gray, dark gray, gray (and black again at 7); line types: solid, dashed, dotted, dash-dot, dash-dot-dot, dash with two short dashes, long dash-dot.
- Typical use: bind to a custom ribbon command that applies a fixed text format.
**Acceptance:** `StartInteraction /Name:<text format> /height:10mm /color:3 /angle:-90` formats selected texts accordingly while leaving `?` fields unchanged.

### AUTO-052 Insertion actions `[core]`
**Shall:** Seized Schematic shall provide actions to insert devices and symbols.
**Details:**
- **InsertDevice:** `PartNr`, `PartVariant`, `ProjectId`, `PropertyIndex` (index of the project part, limited to 1–50; 0 = no project part shown).
- **InsertSymbol** (needs main window; ribbon only): `SymbolLibName`, `SymbolId`, `VariantId` (if the symbol has variants), `FctDefTag` (function definition to search), `Placementmode` (representation type: multi-line, single-line, pair cross-reference, overview, graphics, P&I diagram, topology, functional), `SymbolType`, `CustomSymbols` (name of the project setting naming a customer symbol to load). If the specified symbol is not found, the symbol selection dialog opens.
**Acceptance:** InsertSymbol with an unknown symbol opens the symbol selection dialog.

### AUTO-053 Parts-management environment and device-selection actions `[ext]`
**Shall:** Seized Schematic shall provide actions to configure the parts data source and to run device selection.
**Details:**
- **SetPartsDataSource:** `DataSourceType` 0 local parts database file (default), 1 SQL server, 3 cloud database. File: `DataBaseFileName`. SQL: `SqlServer`, `SqlCatalog`, `SqlUserName`, `SqlPassword`, `SqlLogin` (0 OS authentication default; 1 SQL authentication), `SqlFullName` (composite connection string; only valid with SQL login 1; cannot be combined with the single parameters). Cloud: `ContainerName`, `ContainerId`.
- **DeviceSelection:** `PROJECTNAME` (closed project opened then closed), `MODE`: selectDevice (default; assign new devices, all device data incl. part reference data cleared and reassigned) or updateDevice (update only device data; part numbers and part reference data retained; equal to the "update device data" item in the bill-of-materials navigator); `KeepSwappedConnPointInformation` (default 0): keep swapped connection point designations / cable connection colors when all of them match the part's function templates.
- **UpdateDetailPlanning:** `PROJECTNAME`, flags (each 1 = do): `UpdateMacros` (delete and re-place macros of marked planning objects/loops), `UpdateIdentifier` (refresh device tags, structure identifiers, symbolic addresses of detail-placed functions), `UpdatePlaceholder` (transfer modified pre-planning data to placeholders), `UpdatePipedata` (propagate pipe class, properties and substance from piping planning objects to P&I piping; functions in pipings receive pipe class and properties only).
- **ImportPrePlanningData:** `PROJECTNAME`; `FILENAME`; `SCHEMENAME` (mandatory; maps external fields to properties); `TABLENAME` (spreadsheet/data area for Excel source); `DELIMITER` (text-file column separator); `HEADER` (Excel: 1 list column headings in the "external field" column; default 0); `TARGETNAME` (full designation under which data go; empty = below project name); `SKIPERRORS` (default 1); `OVERWRITE` (default 1); `UPDATEONLY` (default 0).
**Acceptance:** updateDevice keeps part numbers; selectDevice discards them.

### AUTO-054 User-defined property and property-editor actions `[core]`
**Shall:** Seized Schematic shall provide actions for exchanging user-defined properties and registering custom property editors.
**Details:**
- **ExportUserProperties:** `XMLFile` (path), `Project` (full name).
- **ImportUserProperties:** `XMLFile` (optional; else chooser), `Project` (optional; else current or chooser), `Overwrite` (0 overwrite same-named; default 1 asks).
- **RegisterPropertyEditor** (script channel): `PropertyId` or `PropertyIdentName` (+ `PropertyIndex`), `Action` (action called to edit), `Editable` (1/0), `Register` (1 register; 0 unregister). Effect: in property tables the edit cell shows a "..." button which starts the action. Call context of that action: `PropertyId`, `PropertyIndex`, `PropertyIdentName`, `DbObjectId` (first object only for multi-selection), `Value`. Returned: `DialogModalResult` (1 = OK), `DialogModified` (1 = changed), `Value` (new display value or multilingual string).
**Acceptance:** After registering, clicking "..." in a property cell runs the action and applies the returned value.

### AUTO-055 Script, module and add-on registration actions `[core]`
**Shall:** Seized Schematic shall provide actions for registering scripts, add-in modules and add-ons.
**Details:**
- **ExecuteScript:** `ScriptFile` plus any `ParamN`; only start-attribute scripts. **RegisterScript:** `ScriptFile` (full path, two language types), `RegisterAgain` (0/1), `ShowDecider` (query whether to re-register; ignored when RegisterAgain=1). **UnregisterScript:** `ScriptFile`.
- **RegisterModule:** `register` (full file of the add-in module), `unregister` (name), `unregisterInternal` (unregister by name; if unloading fails it is still marked unregistered).
- **RegisterAddon / UnregisterAddon:** `path` (add-on directory) or `installFile` (full path of its install descriptor).
- **RunExternalProgram** (ribbon only): `command` (executable path), `arguments`, `ExecuteInFolder` (working directory).
**Acceptance:** RegisterAddon with `path` loads the add-on's configuration descriptor.

### AUTO-056 Action `print` `[core]`
**Shall:** Seized Schematic shall provide a `print` action for printing pages or whole projects.
**Details:**
- `TYPE`: PROJECT (print the project) or PAGES (print pages). `PROJECTNAME`.
- `PRINTERNAME` (default: the system default printer). `PAGENAME` (page to print). `PRINTCOLLATE` (default 1). `PRINTREVERSE` (reverse order, default 0). `NUMBER` (copies, default 1). `DESTINATIONFILE` (print to a file instead of the device; default is the chosen printer). `USEPAGEFILTER` (default 0). `PRINTCHANGEDPAGES` (print only changed pages).
- Page-selection precedence per the common conventions: an explicit `PAGENAME` wins and ignores the filter; otherwise the filter if enabled; otherwise all pages.
**Acceptance:** `print /TYPE:PAGES /PAGENAME:... /PRINTERNAME:x /NUMBER:2` sends two copies of that page to printer x.
