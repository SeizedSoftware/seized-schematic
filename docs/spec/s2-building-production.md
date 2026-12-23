# Building Automation Planning and Shop-floor Production Data

## Overview
This area covers two cooperating capabilities that sit on top of the core electrical CAD. The first is a rule-based project generator: engineers build libraries of reusable engineering building blocks (macros, scripts, 3D mounting layouts) and attach rules (configuration variables and formulas) so that a non-expert can later answer a short questionnaire and obtain a complete, generated project (schematics, optionally a 3D mounting view). The second is a shop-floor production guidance tool: it takes a finished project (or a spreadsheet) as a work order and walks panel builders through mounting rails and ducts, mounting components, installing connections and checking the result, while recording progress, comments and material usage. In Seized Schematic both are optional modules that consume the macro, parts, device and connection data of the core application; none of the core editor depends on them.

## Concepts and data model

### Part A - Rule-based project generator

| Entity | Purpose and attributes |
|---|---|
| Library | Top-level container for one generated product line. Attributes: name, description (shown to project-builder users), measuring unit (metric default, or inch), allowed structure identifier set, ladder-logic flag (US-style documentation), language set (default German, English, Dutch; when created from a macro project, the macro project's languages), editing version (one, mutable), published/unpublished versions (immutable snapshots, numbered). |
| Library version | Immutable snapshot created by "publish new version". Has a published flag. Only unpublished versions may be deleted. Read-only when opened. |
| Macro Typical | Named bundle of macros plus configuration variables. Has name, per-language display names. |
| Layout Space Typical | Named bundle holding exactly one 3D mounting-layout macro plus configuration variables; used to build a 3D mounting view. Optional / not part of an initial release. |
| Script Typical | Named bundle of automation scripts plus configuration variables; scripts run in the host CAD after generation. |
| Typical Group | Named, nestable bundle of Macro Typicals, Layout Space Typicals, Script Typicals and other Typical Groups. Offers one shared configuration surface for its members. |
| Configurator | Top-level selectable product definition: holds Macro Typicals, Layout Space Typicals and Typical Groups (Script Typicals only indirectly via a group). Ordered list. |
| Macro element | A macro inside a Macro Typical, with status (always generated / dependent on formula), position mode, structure identifier values, macro-variable assignments. Macros live in the macro project of the CAD, not in the library. |
| Script element | A script file (C# or VB source) inside a Script Typical, with status (always executed / dependent), and an ordered parameter list. |
| Configuration variable | Named, typed rule input. Attributes: internal variable name, display name (translatable), data type (integer, floating-point, text, boolean), mandatory flag, selection values (optional fixed list), visibility formula, optional default value (fixed or formula), optional link to a macro variable. |
| Instance | A repeated copy of an instantiable Typical or Typical Group created at configuration time; carries its own values for the configuration variables of the main element. |
| Configuration | The set of values entered for the variables (and instance counts and include/exclude choices) of one configurator for one generation run. Exchangeable as XML or XLSX. |
| Target project | The project into which documentation is generated; local or cloud-hosted; created from a template (project basic archive) or existing. |

Shared rules:
- Names of Typicals, groups and configurators have a technical name (internal, used in exchange files) and a per-language display name; only languages enabled on the library are editable.
- Every list of children (macros, scripts, variables, elements) is ordered; "move" takes a target position number; multi-select is available for duplicate, delete, remove and move variable actions.
- Destructive actions ask for confirmation. Deleting a Typical checks whether Typical Groups or configurators still reference it and reports the references.
- Whenever a child can be "shown in use", the result lists the elements that reference it.
- Variables with a fixed default value are removed from the user-facing questionnaire; an element whose usage was fixed in the library ("always generated") is likewise not shown in the questionnaire.
- Role split: library authoring requires the Designer role; generation requires only the User role and sees published versions only.

### Part B - Shop-floor production guidance

| Entity | Purpose and attributes |
|---|---|
| Order | Work package built from a project export archive or from a spreadsheet; has name, assigned workplace(s), optional instruction file, annotations, layout spaces, enclosures, mounting sites, and items. Lifecycle status shown in the list (created/not started; in progress "online"; idle for two or more days; completed but unchecked; in check; checked all correct; checked with errors). |
| Layout space / enclosure / mounting site | Hierarchy of physical locations inside an order. Enclosures have doors and mounting panels. |
| Item | One of: rail or duct, component, connection. Each has a status, optional lock, tags, comments, annotations, instructions, additional information. |
| Work step | Rails and ducts, Components, Connections, plus optional Modifications and Check steps. A dashboard lists the steps available to the user. |
| Status | Rail/duct and component: not installed, fully installed, to be checked, removed, locked, must be uninstalled. Connection: not installed, partially installed, fully installed, to be checked, removed, checked-correct, checked-incorrect, locked, must be uninstalled. Modification statuses: must be dismantled (reused elsewhere), must be moved, must be uninstalled. |
| Workplace | Physical station: numeric ID of at most 3 digits, name, optional unique 4-digit PIN, optional device configuration. |
| Scheme | Admin-authored presentation presets: column scheme, properties list, button scheme. |
| Tag | Admin-defined keyword with a graphic; at most five. |
| Instruction | Text guidance attached to an order, enclosure, work step or item, optionally requiring read confirmation. |

Shared rules:
- Two roles: administration (protected by an access code, creates orders and configures the workflow) and user (processes orders).
- Status cycling: clicking a status control advances an item to its next state and automatically opens the next item in the list.
- Locked items cannot be set installed or not installed.
- Presentation is driven by three layers: admin-defined schemes, per-user settings and per-order selection.

## Requirements

### BLD-001 Rule-based project generator: scope, deployment and assistant `[later]`
**Shall:** Seized Schematic shall provide an optional rule-based project generator composed of a library authoring area and a questionnaire-driven generation area.
**Details:**
- Authoring: users create libraries that organize configurators built from Macro Typicals, Layout Space Typicals, Script Typicals and Typical Groups; rules (dependencies, calculations, appearance of the questionnaire) are expressed with configuration variables and a formula language. Published libraries are shared inside the user's organization.
- Generation: a user picks a library version, a target project, a configurator, fills in the questionnaire and generates project documentation (schematics; optionally a 3D mounting view) in a few steps.
- Authoring is only possible inside the desktop application (it needs the macro project and parts data); generation can additionally run in a browser against cloud projects, while the desktop application can work on local and cloud projects. Script Typicals and Layout Space Typicals only work with local projects in the desktop application. Cloud-only actions (project create/select) are described in the generation requirement.
- Entry point: after signing in to the organization account, a dashboard lists the products for which the user holds a role; the generator's authoring or generation area is opened from there.
- Layout Space Typicals and 3D view generation are an optional later increment; the feature set may ship without them but the data model keeps room for them.
- An AI assistant with a built-in prompt library may be offered inside the application to help with engineering tasks; this is a separate optional integration and is not required for the generator.
- Authoring UI areas: navigation bar (switch between libraries, Macro Typicals, Layout Space Typicals, Script Typicals, Typical Groups, configurators), selection area (list of objects with their actions), working section (editing), header (links to the account dashboard, account menu, notifications), plus help, release notes and an introductory tour. Generation UI areas: header (also shows the user's role), selection area (libraries, projects, configurators), navigation bar to step forward/back.
**Acceptance:** A user with only the User role cannot reach authoring screens but can complete a generation run against a published library.

### BLD-002 Generator roles and permissions `[later]`
**Shall:** Seized Schematic shall enforce two roles for the project generator, "Designer" and "User", with the permissions below.
**Details:**
- Designer (superset): create, edit, delete, publish, upload, export and import libraries and library versions; edit library settings; create/edit/delete Macro Typicals, adding macros to them, Script Typicals, Typical Groups, configurators and configuration variables (including move and reference display); translate names and display names manually or by automatic import; select unpublished library versions and the editing version in generation.
- User: select published library versions; select/create local projects (desktop only) and cloud projects; perform a configuration; generate documentation; import and export XML/XLSX configuration files.
- Adding macros, creating local projects and some other actions require the desktop application, even for a Designer.
- A user without any assigned role cannot use the module; the organization's main administrator assigns roles.
- A new library is visible to Designers only until a version is published.
**Acceptance:** A User-role account sees only published versions in the library picker; a Designer sees editing and unpublished versions too.

### BLD-003 Library lifecycle: create, open, rename, delete `[later]`
**Shall:** Seized Schematic shall let a Designer create, open, rename and delete libraries and open or delete library versions.
**Details:**
- Create: enter a name; a new library with an empty editing version is created. A description can be added to tell project-builder users what the library covers.
- Open editing version: select the library, then "open editing version". The editing version is the only editable state.
- Open library version: pick a version from the library's version list and open it; versions are read-only.
- Rename: new name via dialog.
- Delete library: the user must type the library's name to confirm; deletion is irreversible and removes all versions.
- Delete library version: only unpublished versions can be deleted; confirmation dialog; irreversible.
- All of these require the desktop environment and the Designer role.
**Acceptance:** Deleting a library without typing its exact name is rejected; deleting a published version is not offered.

### BLD-004 Library settings `[later]`
**Shall:** Seized Schematic shall provide per-library settings for measuring unit, structure variables, ladder logic and languages.
**Details:**
- Measuring unit: metric or inch. If inch is chosen, every macro in the library must use inch, otherwise positions in the generated schematic cannot be computed correctly.
- Structure variables: choose which structure identifiers (the page-structure fields of the core application) are available when setting macro structure values.
- Ladder logic: checkbox; when set, documentation conforming to US ladder-style conventions is generated and window macros can be assigned a ladder number.
- Languages: set of library languages. Defaults to German, English and Dutch; may be changed at any time. When the library was created from a macro project, all languages of that macro project are taken over. Only these languages are offered for translations of display names.
- Settings are changed in a settings drop-down of the working section and saved explicitly.
**Acceptance:** Removing a language from the library removes it from the translation dialogs of all Typicals.

### BLD-005 Publishing, unpublishing and version visibility `[later]`
**Shall:** Seized Schematic shall create immutable library versions on publish and allow publication to be revoked.
**Details:**
- "Publish new version" creates a new numbered version from the editing version and makes it available to all users of the organization in the generator.
- Designers can test the editing version and unpublished versions in the generator without exposing them to other users.
- "Unpublish" on a version withdraws it from User-role visibility; the version itself remains.
- Published versions carry a distinct marker in the version list.
- Generation: Designers see published, unpublished and editing versions; Users see only published ones. The library description is displayed at version selection.
**Acceptance:** After unpublish, a User-role account no longer lists that version; the Designer still does.

### BLD-006 Library import and export `[later]`
**Shall:** Seized Schematic shall exchange libraries as files and import legacy configurator libraries.
**Details:**
- Export a library either without versions (current editing state) or with all versions; export a single selected version.
- Import: choose a library file (*.ela style archive) via file browser; the library is created.
- Import legacy configurator library: requires an opened and selected macro project; imports a library authored in the older standalone configurator tool.
- All actions Designer-only and desktop-only.
**Acceptance:** Exporting with versions then importing into an empty organization reproduces all versions.

### BLD-007 Synchronize macros and diagnostic report `[later]`
**Shall:** Seized Schematic shall resynchronize library references to macros after macros change in the macro project, and shall produce a diagnostic report for libraries that fail to open.
**Details:**
- Sync requires the relevant macro projects to be open; all of them must be open for a complete sync.
- Changes propagate automatically to the corresponding elements in Macro Typicals, Layout Space Typicals and Typical Groups.
- If data that the library referenced no longer exists (for example a removed macro variant), a message reports it.
- Error report: when a library is damaged and cannot be opened, the user enters the library name (prefilled if one is selected) and downloads a report file.
**Acceptance:** Deleting a macro variant in the macro project and syncing yields a message listing the dangling reference.

### BLD-008 Common Typical operations: create, duplicate, delete, rename, translate `[later]`
**Shall:** Seized Schematic shall support the same management operations on Macro Typicals, Layout Space Typicals, Script Typicals, Typical Groups and configurators.
**Details:**
- Create: name dialog. Duplicate: one-click copy of the selected object (configurators are created or deleted but not duplicated). Rename: name dialog. Delete: confirm; for Macro Typicals and Layout Space Typicals a link check against Typical Groups and configurators runs and its findings are displayed.
- Translate: edit per-language display names for the languages enabled on the library, either manually or by importing the translations automatically from the host application's macro/data translations. Technical name and display names are separate.
- Selecting a library is a prerequisite for all of these; all are Designer-only.
**Acceptance:** Deleting a Macro Typical that a Typical Group contains reports the group.

### BLD-009 Macro Typical content: macros `[ext]`
**Shall:** Seized Schematic shall manage the macros contained in a Macro Typical.
**Details:**
- Add: with a macro (carrying a placeholder object) selected in the host macro navigator, add it to the Macro Typical.
- Value-set macros: to expose a macro's value set, the macro's placeholder object must be given a name of the form `#<Name>` in the host application; after adding the macro, configuration variables can be generated from its macro variables (see the macro-variable requirement). The link between configuration variable and macro variable is kept.
- Replace: swap the macro with the one currently selected in the host macro navigator.
- Move: dialog asking for the target position. Duplicate and delete support multi-select; delete asks for confirmation.
- Usage: show which elements reference the macro.
- Preview: displays the macro in the host application.
- Macro types: window macros, symbol macros and page macros are all supported, with limits noted in the position requirement.
**Acceptance:** Replacing a macro keeps its status, position and variable settings where still applicable.

### BLD-010 Macro and Typical status (generation control) `[ext]`
**Shall:** Seized Schematic shall let authors decide whether each macro in a Macro Typical is always generated or generated depending on a formula.
**Details:**
- Always generated: macro always used and not offered in the questionnaire.
- Dependent: a formula (leading `=`) evaluates to true/false; typical pattern `=sMacroStatus=='Generate'` with a text variable having selection values "Generate" and "Do not generate". The variable appears in the questionnaire; the macro is used only when it evaluates to true.
- The same two-state choice exists for elements of a Typical Group (Typical or group: always generated / dependent). Script elements have the analogous "always executed / dependent".
- Changes are saved automatically.
**Acceptance:** With the pattern above and value "Do not generate", the macro does not appear in the output.

### BLD-011 Macro position control `[ext]`
**Shall:** Seized Schematic shall support three placement modes for window and symbol macros.
**Details:**
- Apply from macro: use the position stored in the macro.
- Absolute: X and Y (each a number or a formula) of the macro's insertion point.
- Sequential: direction (left/right/up/down) and spacing relative to the edge of the preceding macro's bounding box; the first macro cannot be sequential because it has no reference.
- Coordinates not computed by the chosen mode are taken unchanged from the macro (for example, Y in a horizontal sequence).
- Page macros cannot have a position.
- Worked example: macro 1 at its own insertion point, macro 2 right of macro 1 at 20 mm gap, macro 3 right of macro 2 at 30 mm gap; all on the same page.
**Acceptance:** The three-macro example yields X offsets of 20 mm and 30 mm from the right edges of the preceding boxes.

### BLD-012 Macro structure identifiers and element index `[ext]`
**Shall:** Seized Schematic shall let authors control the page-structure identifier values for generated macros.
**Details:**
- Per macro choose: apply from macro; fixed values; or a formula per identifier.
- Fixed values cannot be changed in the questionnaire. Identifiers left empty are inherited from the previous macro row (marked as inherited), except for the first row; if "apply from macro" is chosen no inheritance occurs.
- Ladder logic: for window macros, a ladder number may be entered if the library has ladder logic enabled; only use together with matching plot frames and macros.
- A built-in variable (element index) gives the position of a Macro Typical or Typical Group in its parent's element list and may appear in formulas (except visibility formulas), e.g. page number plus element index; it adapts when elements are reordered.
- A structure view toggle shows a table of all structure identifiers and their values.
- In the questionnaire the user can type structure identifiers per macro; after generation they appear in the page navigator.
**Acceptance:** Reordering two Typical Groups changes pages computed from the element index.

### BLD-013 Macro variables `[ext]`
**Shall:** Seized Schematic shall allow macro variables to be bound to configuration variables, formulas or fixed values.
**Details:**
- Options per macro variable: generate a configuration variable from it (to expose its value set); enter a formula; enter a fixed default.
- A fixed value cannot be altered in the questionnaire and prevents generating a configuration variable from that macro variable.
- During generation the macro variable values are replaced by the values of the linked configuration variables.
**Acceptance:** A macro variable with a fixed value shows no generate button.

### BLD-014 Layout Space Typical (3D mounting layout) `[later]`
**Shall:** Seized Schematic shall support Layout Space Typicals that drive automatic creation of a 3D mounting layout.
**Details:**
- Content: exactly one macro of representation type 3D mounting layout (a chosen variant if several), which itself contains exactly one enclosure or one mounting panel and at least one mounting rail. Only one macro per Layout Space Typical.
- Operations: add, replace, delete (multi-select), show usage, and the common Typical operations; configuration variable create/move/delete/usage as for other Typicals.
- Status: always generated / dependent (formula).
- Structure: layout space name and optional description.
- Placement parameters: X offset (of the first device on a horizontal rail), Y offset (first device on a vertical rail), spacing between terminal strips of different device tags on a rail, and whether parts' mounting clearances are included in the offsets.
- Fixed placement defaults (not editable): rotation 0 degrees; handle = centre; mounting clearances not added when handle changes; general spacing 0; placement mode left-to-right then top-to-bottom.
- Mounting rails: assign function definitions to each rail via a selection dialog; assignment and sorting are by category.
- Layout Space Typicals can be members of Typical Groups and configurators, but are executed once even in instantiable groups and have no instance-index variables.
**Acceptance:** A macro with two enclosures is rejected when added.

### BLD-015 Script Typical: scripts `[later]`
**Shall:** Seized Schematic shall let authors register automation scripts that run after documentation generation.
**Details:**
- Add/replace: choose a source file (C# or VB). A script is usable only if it has a start entry attribute and at least a project-name parameter; that parameter is passed automatically and need not be declared.
- Operations: add, replace, show source, move (target position), duplicate, delete, usage; multi-select for duplicate; confirmations on delete.
- Status: always executed / dependent (formula such as `=sScriptStatus=='ACTIVE'`). Variables of Script Typicals are not shown in the questionnaire by default; they must be linked through a Typical Group to take effect.
- Parameters per script: create (name, value static or variable/formula), rename, delete. Parameter names must be unique per script and must not contain `\ / : * ? " < > |`. Order cannot be changed. The tool does not verify that the script understands the name; expected parameters not declared may fail at run time.
- Execution occurs once even if the Script Typical lies inside an instantiable group.
**Acceptance:** Adding a second parameter with an existing name is refused.

### BLD-016 Typical Group content `[ext]`
**Shall:** Seized Schematic shall let Typical Groups aggregate and configure Macro Typicals, Script Typicals, Layout Space Typicals and nested groups.
**Details:**
- Add (dialog with search/filter), duplicate (multi-select), move (position), remove (confirm, multi-select) for each element kind.
- Element status: always generated / dependent on formula.
- Instances: see instances requirement.
- Variables of elements: per element choose fixed defaults, formulas (multi-line allowed in the formula editor) or no value; button to import the element's configuration variables into the group so they show up in the questionnaire.
- Nested groups: variables of a subordinate group must be imported into its parent.
- Group-level configuration variables can be created, moved, deleted and traced like in other Typicals (see configuration variable requirement).
**Acceptance:** Importing a variable into the group makes it visible once the group is placed in a configurator.

### BLD-017 Instances of Typical Groups `[ext]`
**Shall:** Seized Schematic shall support multiple instances of an element so that repeated functions can be configured freely.
**Details:**
- Per Macro Typical or Typical Group element, "allow instances" with either unlimited or a maximum count.
- Each instance gets all configuration variables of the main element.
- Instance-aware variables for formulas: zero-based index, total count, first (boolean), last, even, odd.
- Not available for Script Typicals and Layout Space Typicals, which run once.
- Worked example (PLC rack): interface module macro always generated; module Typical with supply, digital input and digital output macros, each dependent on a "module type" text variable; group allows up to 7 instances of the module Typical; slot position integer variable drives absolute X as `=60 + (slot position * 15)`; the group binds slot position to the instance index, so instance 4 is at X = 120.
**Acceptance:** Generating 3 instances yields index values 0, 1, 2 and count 3 in each.

### BLD-018 Configurators `[ext]`
**Shall:** Seized Schematic shall provide configurators as the user-selectable top level of a library.
**Details:**
- Create, delete (confirm), rename, translate.
- Add elements: Macro Typicals, Layout Space Typicals, Typical Groups (search/filter). Script Typicals cannot be added directly. Move (position) and remove (confirm).
- Export element template: any selected element(s) can be exported as an XML template containing all questionnaire variables as empty entries with comments giving name, data type and selection values; fill and re-import to shorten configuration (format in the configuration exchange requirements).
**Acceptance:** Exported template for a boolean variable contains a comment stating its type.

### BLD-019 Configuration variables `[ext]`
**Shall:** Seized Schematic shall provide typed configuration variables that carry rule inputs between Typicals, groups and the questionnaire.
**Details:**
- Properties: mandatory flag, variable name, display name (translatable), data type (integer, floating-point, text, boolean), visibility formula, selection values.
- Selection values: if present, free entry is disabled and the user picks from the list.
- Operations in every container: create (name dialog), edit, move (position, multi-select), delete (confirm, multi-select), show usage.
- Mandatory variables must be answered or generation is refused; the questionnaire has a "show only mandatory" filter.
- Values can be fixed in a parent; such variables disappear from the questionnaire and cannot be imported upward.
**Acceptance:** Generation with an unset mandatory variable is blocked with an error.

### BLD-020 Formula language and editor `[ext]`
**Shall:** Seized Schematic shall provide an expression language and editor for rules.
**Details:**
- A formula begins with `=`.
- Arithmetic `+ - * /` on integer/float; string literals in single quotes; `+` concatenates text; comparisons `== != < <= > >=`; logic `not and or xor` with alternative symbols `! && ||`; conditional `if C then A else B endif` or `C ? A : B`; line comments `//` and block comments `/* */`. Comments must appear after the `=`. Parentheses follow ordinary precedence.
- Editor: dedicated multi-line editor with comments (not shown in the single-line field). Typing `=` or pressing Ctrl+Space shows a filtered list of variables with display names; after `==` or `!=` the variable's selection values are suggested.
- Reachable wherever formulas are accepted (status, position, structure, variable defaults, visibility, script parameters).
**Acceptance:** `=if V1==0 then V2 else V3 endif` and `=V1==0?V2:V3` give identical results.

### BLD-021 Variable visibility rules `[ext]`
**Shall:** Seized Schematic shall allow a variable's questionnaire visibility to depend on other variables.
**Details:**
- Visibility formula returns true to show the display name and input, false to hide it.
- Requires at least two variables in the element; the formula references an earlier variable.
- Example: light option visible only when the 24 V supply option equals "Generate"; for a boolean controlling variable the formula can be just the variable name.
- Element index variable is not allowed in visibility formulas.
**Acceptance:** Switching the controlling value hides the dependent field in the questionnaire.

### BLD-022 Linking macro variables and transferring variables upward `[ext]`
**Shall:** Seized Schematic shall generate configuration variables from macro variables and import them into Typical Groups.
**Details:**
- Step 1: in a Macro Typical with a placeholder macro, generate configuration variables from selected macro variables; they carry the macro's value set and remain linked.
- Step 2: in the Typical Group containing that Macro Typical, use the import button to bring the variables into the group.
- A Macro Typical placed directly in a configurator needs no import; its variables appear in the questionnaire unless a default is set.
- With nested groups, import level by level.
- A variable with a default value cannot be imported and is not shown.
**Acceptance:** Var01 and Var02 generated and imported appear with the macro's selection values in the questionnaire.

### BLD-023 Questionnaire-driven project generation `[later]`
**Shall:** Seized Schematic shall generate project documentation by walking through library, project, configurator and configuration steps.
**Details:**
- Step 1 library and version (role-dependent version visibility; description shown). Step 2 project: choose existing or create new (name and a template; cloud templates come from uploaded project basic archives). Step 3 configurator; configurators containing Script or Layout Space Typicals need the desktop application and local projects. Step 4 configure and generate.
- Configure: enter variable values; tick or untick macros to include; enter structure identifiers per macro; import a configuration file. Values of macro variables are replaced by the linked configuration variables' values.
- All variables marked mandatory need values, otherwise generation is blocked. Elements whose use was fixed by the author are not shown.
- A progress overview shows chosen library, project and configurator at any time.
- 3D view prerequisites: desktop application with the 3D panel layout module; a configurator with Layout Space Typicals; the target project's 2D schematic must contain parts present in the local parts database, and the parts must have a 3D macro or outer dimensions (length, width, height).
**Acceptance:** Generation produces the expected pages in the target project after all mandatory values are supplied.

### BLD-024 Instance configuration in the questionnaire `[ext]`
**Shall:** Seized Schematic shall let users add and configure instances of instantiable elements when generating.
**Details:**
- In the element list, a button opens a dialog asking for the number of instances; they appear beneath the main element.
- Each instance expands to its own variables; repeat for every instance.
- Only Typical Groups can be instantiated in this way.
- Mandatory-variable and visibility rules from the standard questionnaire apply.
**Acceptance:** Adding 4 instances shows 4 expandable sub-forms.

### BLD-025 Headless (command-line) generation `[later]`
**Shall:** Seized Schematic shall expose command-line generation without UI interaction.
**Details:**
- Parameters: access token (personal token from account settings), library name, configurator name, target storage location, target project name, template path, configuration file path (XML) and an import file path (XML or XLSX), overwrite flag (1 overwrite, 0 not).
- If both XML and import-file are given, the XML path wins.
- Template, overwrite and storage location are only needed when a new target project is created; for an existing project only library, configurator, project name, token and configuration file are needed.
- Parameter values need quoting only when they contain spaces.
- The configuration file can be produced by exporting a template for the element and filling it in.
- In headless mode the configurator name is taken from the file's top-level attribute; XLSX cell A1 serves the same purpose.
**Acceptance:** A single command line creates a new project from a template with the given XML configuration.

### BLD-026 XLSX configuration exchange `[later]`
**Shall:** Seized Schematic shall import and export configurations as XLSX workbooks.
**Details:**
- Only the first worksheet is read.
- Cell A1 names the configurator element (needed only in headless mode; ignored for manual import).
- Rows from 2 on: column A is the variable's name, column B the value; order is irrelevant. When a translated display name exists, column A reads "display name {internal name}"; without translation, braces are omitted. Braces in display names and in selection entries should be avoided to keep names unique.
- Values must exist in the variable's selection list (if any) and match its type.
- Instance blocks: a header row has the instantiable element's name in column A and variable names in following columns; each subsequent row repeats the element name and gives values; a blank row ends the block. Formatting (bold) is irrelevant.
- Export: "Export as XLSX", choose file; the user's choice is remembered for next time.
- Import: choose file; mismatches in name/type/value give errors, but the import continues where possible; values already set and not in the file are retained.
**Acceptance:** A row with a value not in the selection list is reported while the others import.

### BLD-027 XML configuration exchange `[later]`
**Shall:** Seized Schematic shall import and export configurations as XML.
**Details:**
- Root `Configuration` with a `typical` attribute naming the configurator element (only meaningful in headless mode).
- `ConfigurationVariables` block containing `ConfigurationVariable` entries with `name` attribute and the value as text; order is irrelevant; the values must match the type and allowed selection.
- Instances: `TypicalInstance` with `name` of the instantiable element, containing `Instance` entries, each with its own `ConfigurationVariables`.
- Export from the selection area saves a file; import selects a file. Mismatches produce an error but import proceeds if possible; existing entries not in the file remain.
- Exported templates (see configurator requirement) have empty entries plus comments.
**Acceptance:** An XML with a two-instance block creates two instances with the given values.

### BLD-028 Orders: overview, statuses and bulk actions `[later]`
**Shall:** Seized Schematic shall let an administrator manage production orders in a list.
**Details:**
- Actions: multi-select, update, rename, add instruction, delete, assign workplace, create annotations, send data to a wire-fabrication machine, open in monitoring. Some actions are disabled for multi-select or if any selected order is in use (green dot).
- Status icons: created/not started; in progress; last edited two or more days ago; mounting/installation completed but unchecked; connections in check mode; checked all correct; checked with at least one error.
**Acceptance:** An order opened by a user shows a green dot and cannot be bulk-renamed.

### BLD-029 Order creation `[later]`
**Shall:** Seized Schematic shall create orders from project archives or spreadsheets.
**Details:**
- Source A: project export archive (EPDZ) from the shared working directory, or upload from a local folder (max 256 MB).
- Source B: spreadsheet using a template from the installation's documents folder; the template structure must be kept, otherwise the upload fails; spreadsheet columns become table columns in the work areas.
- Name the order; optionally assign workplaces at creation.
- Series creation: tick "series", choose a file, specify count (max 30) and optionally individual names and workplaces; orders are created in the background.
**Acceptance:** Requesting 31 orders in a series is refused.

### BLD-030 Order update and modification mode `[later]`
**Shall:** Seized Schematic shall allow an order to be updated from a newer archive and process the resulting changes.
**Details:**
- Select a newer archive from the list, review the summary dialog, confirm.
- Orders that are in check mode cannot be updated.
- With modification mode on, a Modifications work step appears listing elements that must be uninstalled, dismantled-and-reused or moved; while a user is in Modifications, the other three steps are locked and vice versa. Prerequisites: setting active and modifications exist.
**Acceptance:** Update of an order in check mode is rejected.

### BLD-031 Order deep link `[later]`
**Shall:** Seized Schematic shall create links that open a given order at a given place.
**Details:**
- Form: server address followed by query parameters in this order: login, workplace, order, enclosure, processStep; processStep is one of rails_and_ducts, components, connections (English spellings).
- Omit workplace if workplaces are not used; login, enclosure and processStep are optional.
**Acceptance:** The sample link opens the named order in the connections step at the given enclosure.

### BLD-032 Instructions `[later]`
**Shall:** Seized Schematic shall let administrators attach instructions to orders and show them to users with optional read receipts.
**Details:**
- Import from a template file with fields: level (order, enclosure, work step, line item), location (enclosure), work step (rails+ducts, components, connections), line item (device tag, connection source and target, cable tag or terminal strip name), instruction text, confirmation required (y/n, empty = none).
- Add via file selection and an Instructions dialog; delete via the same dialog. An order with instructions shows an indicator.
- Display: order level in the order overview, work step level on the dashboard and in the header, enclosure level in the enclosure chooser, item level through a button on the selected item.
- Icons distinguish: instructions without confirmation, some requiring confirmation, all confirmed.
**Acceptance:** An instruction with y blocks marking as read until the user confirms.

### BLD-033 Annotations: comments, tags, instructions, additional info `[later]`
**Shall:** Seized Schematic shall provide an annotations dialog on orders and items.
**Details:**
- Tabs: Comments, Tags, Instructions, Additional information; shown depending on context (order-level hides tags and additional information; additional information only from item detail and only if present).
- Comments: free text; attach a screenshot from the 3D view or another file. If an e-mail server is configured, send all comments of the element or only the selected one.
- Instructions tab shows administrator instructions with read-confirmation controls; users cannot create them.
- Additional information is supplied by administration, read-only.
- Administrators may create comments (with attachments) on orders.
- Save closes the dialog. Comments appear in the monitoring "recent comments".
**Acceptance:** A screenshot attached to a comment is included in the e-mailed comment.

### BLD-034 Tags `[later]`
**Shall:** Seized Schematic shall allow administrator-defined tags to be assigned to items.
**Details:**
- Feature switch in settings; up to five tags each with name and graphic (from collection or custom).
- Users assign tags to a single item or to a multi-selection; tags tab not available for whole orders.
**Acceptance:** A sixth tag cannot be created.

### BLD-035 Rails and ducts work step `[later]`
**Shall:** Seized Schematic shall provide a work step to mount mounting rails and cable ducts.
**Details:**
- Table list plus 3D view. Selecting a row opens a detail view with four configurable properties, a properties dialog and action buttons: focus in graphic, lock/unlock, annotations, tags, print, link to the parts catalog portal, show mounting position, show drilling patterns. Multi-selection enables bulk status change and bulk tag.
- Statuses: not installed, fully installed, to be checked, removed, locked, must be uninstalled; icons have a standard and an alternative style.
- Mounting: click the status icon; status goes to installed and the next rail or duct detail opens automatically.
- Only specific function definition groups of rails and ducts are included.
- Filter by enclosure/mounting site (all doors, all mounting panels, one enclosure) and, for spreadsheet orders with enclosure data, by spreadsheet enclosure.
**Acceptance:** Clicking the status on rail 1 sets installed and opens rail 2.

### BLD-036 Components work step `[later]`
**Shall:** Seized Schematic shall provide a work step to mount components.
**Details:**
- Same detail/action pattern as rails and ducts, plus show schematic page and switch to terminal strip view. Statuses mirror rails.
- Views: single view (flat, unordered), multi view (hierarchical: by rail or door so a whole rail can be pre-mounted and statuses set together), terminal strip view (only terminal strips).
- Terminal strip detail: graphical preview, list of its components, group/ungroup (only adjacent components with same part number), open component list, lock, comment, back.
- Search accepts barcode or GTIN; the GTIN is not displayed in results. Device tag display may omit the terminal designation after the colon when several exist; the property dialog lists them all.
- Included function definitions: component categories only.
**Acceptance:** In multi view, setting installed on a rail node marks every child component.

### BLD-037 Connections work step `[later]`
**Shall:** Seized Schematic shall provide a work step to install connections.
**Details:**
- Detail view actions: zoom to source/target, start animation, focus, annotations, lock, tags, print, link to parts catalog portal, show schematic, edit (spreadsheet orders only). Bulk: status, tags, edit.
- Properties: source, target, cross-section, colour, bundle, designation, length, chain, type number, stripping length source/target, material, potential type/value, wiring direction source/target. Order-specific: row number, status, holder. From the connection point pattern: tightening torque, wire termination processing source/target, tool. For cables: cable device tag, cable type, cable length, stripping lengths.
- Statuses: not installed, partially installed, fully installed, to be checked, removed, checked-correct, checked-incorrect, locked, must be uninstalled.
- Installation: separate ends (click source symbol then target symbol; whole becomes partially then fully installed) or whole connection (one click at the far right; both ends and whole become installed). After completion, the next connection opens.
- Connection types: wire, wire jumper, cable, tube, selectable when the layout space has at least two; the 3D view shows connection points for the type. Wire jumpers belonging to a daisy chain are listed under wire. For cables only the cable's wire terminations are installable separately, no new connections can be added and column scheme selection is replaced by a fixed set (connections, cable tag, cable type, length).
- Locking: for connections that cannot be installed; the status becomes locked and installed/not installed cannot be set until unlocked.
- Filters include potential value and type (if present), search scope (source, target or both), enclosure/area with direction: starts here, ends here, starts or ends here, starts and ends here (active only once an enclosure/area is chosen).
**Acceptance:** Clicking the source then the target moves a connection through partially installed to installed.

### BLD-038 Connection property editing and history `[later]`
**Shall:** Seized Schematic shall allow controlled editing of connection properties for spreadsheet-based orders.
**Details:**
- Requires the administrator's "edit element properties" (and optionally "add new elements") advanced setting and the matching action in the button scheme. The settings can only be changed while no user works on orders.
- Edit dialog works on one or several connections; some fields offer a value picker with administrator-defined values; locked fields are read-only.
- Administrators define value ranges per work step and property (typed or uploaded from a TXT file with one value per line) and can lock a property (not applied to newly added elements).
- Edited connections get a marker; a change history compares old and new values. Edits do not alter the graphic.
**Acceptance:** A locked property is greyed out in the edit dialog.

### BLD-039 Label printing `[later]`
**Shall:** Seized Schematic shall print connection (wire, cable conductor, tube) properties for labelling.
**Details:**
- Printer symbol in the connection detail; dialog selects printer, page range, copies and options. For cables only available in the cable connection detail.
- User labeling settings: output data, font size and type, data separator (default separators or user-defined character); section hidden if no printer interface is configured.
- When a printer device is attached, all item data is handed to the printer vendor's software, which owns the label layout.
**Acceptance:** Chosen separator appears between output fields in the printed data.

### BLD-040 Daisy chain highlighting `[later]`
**Shall:** Seized Schematic shall color-code shared connection points of daisy chains.
**Details:**
- Needs a connections column scheme containing the chain property and source and/or target; each shared point gets its own colour.
- Filters/search hide the coloring; the chain filter keeps it.
- Administrators create the scheme; users pick it.
**Acceptance:** Two connections sharing a terminal show the same colour.

### BLD-041 Check mode (quality inspection) `[later]`
**Shall:** Seized Schematic shall provide a verification step for installed connections.
**Details:**
- Administrator enables it; appears on dashboard and menu, greyed until at least one connection is installed.
- Statuses: to be checked (default for installed connections when check begins), checked correct, correction required. Click once to mark checked, again for correction required.
- Partially or not installed connections are hidden. Orders can still be updated; regular editing is not possible while checking. Checked enclosures are marked in the enclosure chooser. Shortcut keys are inactive.
**Acceptance:** Two clicks on a to-be-checked connection mark it correction required.

### BLD-042 3D view for production `[later]`
**Shall:** Seized Schematic shall present a 3D mounting-layout view next to the work list.
**Details:**
- Available if the order contains 3D mounting data; shows layout and connections of the selected layout space; main view, small overview, clipping layer view; width adjustable by dragging the divider.
- Rotate with mouse/touch; viewpoint stepping in 45 degree vertical/horizontal jumps with arrow handles; zoom buttons at 25% steps, wheel and touch gestures, reset; pan; background change; full screen; undock into a separate window; show drill holes; show dimensions.
- Pin: freeze view angle, zoom level or image section independently (configurable); frozen image section means the selected item may be out of view.
- Transparency levels cycle: 1 (default) cable ducts transparent; 2 electrical items, rails, ducts and panels transparent; 3 electrical semi-transparent, rails and ducts semi-transparent plus coloured.
- Clipping: drag upward to cut away layers along Z, with a scrollbar-like indicator; drag downward to restore.
- Dark connections highlight: black/grey wires drawn red along the full route, for the wire type only; the next wire follows automatically.
**Acceptance:** Level 2 transparency makes mounting panels transparent.

### BLD-043 Barcode scanner input `[later]`
**Shall:** Seized Schematic shall accept barcode scanner input to jump to items.
**Details:**
- Matches by GTIN (not necessarily displayed) from the parts database; scanner language must match UI language.
- Recommended symbologies: Code 128 (1D) and QR (2D). User-defined codes allowed if item properties are encoded.
- Scan selects, opens the item and hides others; scanning the same code again deselects; another code jumps to the next match; items occurring several times show all locations.
- Focus must not be in the search field.
**Acceptance:** Scanning the same code twice restores the full list.

### BLD-044 User settings `[later]`
**Shall:** Seized Schematic shall provide per-user display and behavior settings.
**Details:**
- Design: dark or light. Colour: blue or red. Row height: large, medium or small.
- 3D: rotation type (full or reduced line rendering for weak hardware), display areas (main only, or with overview and clipping), undock enable, button set (extended or compact).
- Language selection.
- Shortcut keys (opt-in): set status installed on selected element (for cables both ends; in multi view also the group), full screen, display dimensions, close dialog.
- Button labelling: icon only or icon plus text for view switches and connection type switches.
- Column widths adjustable per user when administrators allow resizing.
**Acceptance:** Switching to reduced rotation renders lines during rotation.

### BLD-045 User workflow menu `[later]`
**Shall:** Seized Schematic shall let users choose the presentation presets defined by administrators.
**Details:**
- Dashboard and work steps navigation, information and help.
- Choose column scheme (not for cable type), properties list, button scheme.
- Device tag display: toggle which parts of the tag are shown.
- Connection details: simplified or default.
- Colour indicator: show colour field in addition to code.
- Labeling section as per label printing.
**Acceptance:** Selecting a scheme immediately changes columns.

### BLD-046 Administrator workflow settings `[later]`
**Shall:** Seized Schematic shall provide administrator-controlled behavior switches.
**Details:**
- Smart filter: if on, filter value choices are limited to the previous result; if off, all values are available.
- Modification mode; column resizing; check mode; auto log-out with timeout; tags; order information; messages ("connection already installed" prompt when resetting installed items; "connection type finished, moving to next type"); advanced settings (edit element properties, add new elements).
**Acceptance:** With smart filter on, a second filter lists only values present in the first result.

### BLD-047 Schemes: columns, properties, buttons `[later]`
**Shall:** Seized Schematic shall let administrators define schemes.
**Details:**
- Column schemes per work step by drag-and-drop with orderable properties; default scheme is editable but its name is fixed; used when nothing selected; Chain property enables daisy chain coloring.
- Property lists for rails/ducts and components with exactly four properties. Available properties for rails and ducts: row number, device tag, mounted on, type, length, location, status, part number, manufacturer, alignment, left and bottom position, product type, designation, description, ERP number, order number. For components: row number, device tag, mounted on, mounting type, location, status, part number, manufacturer, product type, alignment, designation, description, ERP number, order number, weight, external documents.
- Button schemes per work step: choose and order actions; "more actions" overflow button (at least two actions behind it); default scheme. Printer and machine actions need the corresponding interface enabled; edit-connection needs the advanced setting.
**Acceptance:** A button scheme with an overflow containing one action is rejected.

### BLD-048 Workplaces, devices and interfaces `[later]`
**Shall:** Seized Schematic shall support workplaces and external device interfaces.
**Details:**
- Workplaces: feature switch; ID (at most 3 digits, unique), name, PIN (4 digits, unique, only if PIN protection is on). Turning on PIN protection flags workplaces lacking a PIN and blocks sign-in until set; turning it off keeps PINs stored but unusable/not editable. Assignment of one or more workplaces to an order.
- Device configuration: per workplace, add a device from the enabled interfaces with name and address.
- Wire fabrication machine interface: enable for administrators and optionally users. The machine software writes a CSV; user loads it into an order, sees result of wires and holders, picks the layout space; connection list shows holder column instead of bundle. Multiple CSVs can be read in turn; the machine supports at most 13 holders per order. Not available with cable type.
- Printer interface.
**Acceptance:** Without a PIN, a PIN-protected workplace cannot be signed in.

### BLD-049 Monitoring dashboard `[later]`
**Shall:** Seized Schematic shall show production progress to administrators.
**Details:**
- Sections: recent orders (with CSV status report per order and "show all"), recent comments, overview with time-range-dependent counts for orders, items and connections.
- Processing time: sum of intervals between status changes by users; the last change counts as the end; changes shorter than 5 s or longer than 10 min are ignored.
- Order detail: enclosure area (workplaces, enclosure selection, progress bars for each step, check mode and overall) and a mounting overview with absolute and relative numbers: not installed, completed, and in check mode additionally to be checked.
- Comments list and detail.
**Acceptance:** Two changes 5 minutes apart and nothing after yields 5 minutes.

### BLD-050 Administrator settings and API `[later]`
**Shall:** Seized Schematic shall provide administrative application settings and a programmatic API.
**Details:**
- Access code protects admin area; initial 0000, should be changed; at least 4 characters.
- Admin UI preferences; working directory (local or UNC) for archives and spreadsheets; storage management (clean-up by order count and idle-days thresholds, at least one finite); e-mail server (address, port, encryption, sender, password, from address); help URL.
- API: submit orders, query status and more.
**Acceptance:** Clean-up with both thresholds infinite is not allowed.

### BLD-051 Production guidance: scope, roles and dashboard `[later]`
**Shall:** Seized Schematic shall provide an optional production guidance module that leads panel builders step by step through building an enclosure from an order.
**Details:**
- Purpose: help find mounting and installation locations quickly, document progress and check the result. Work steps depend on the licence/feature set: rails and ducts, components, connections, plus optional Modifications and Check.
- A dashboard lists the work steps of the opened order and any step-level instructions.
- Roles: administration (settings, order management, workflow definition; reachable only after entering an access code) and user (processes orders: mounts and installs each item and sets its status). The functional scope and screen layout depend on the role and on user settings.
- Main screen areas: header (user name opens settings, order-level annotations button), menu, work list (the table of the current step), 3D view.
- Core functions: manage orders, assist rail/duct mounting, component mounting and connection installation, quality check, progress monitoring.
**Acceptance:** A non-admin user cannot open order management or workflow settings.
