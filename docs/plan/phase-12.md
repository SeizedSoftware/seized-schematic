# Phase 12 Task Plan: Building automation planning and shop-floor production data

Small, ordered tasks, as in [`phase-13.md`](phase-13.md): each names the requirements it delivers (from
[`../spec/s2-building-production.md`](../spec/s2-building-production.md)), the code it touches, what it depends on,
and its tests. Tests come from the requirements' **Acceptance** lines. The roadmap's items
([`../ROADMAP.md`](../ROADMAP.md#phase-12-services--specialized-planning-later-spec-cld-bld-sys)) are spread over
these tasks: P12.1 (building-automation planning and typicals-based generation) over T12.1–T12.10; P12.2 (shop-floor
production data) over T12.11–T12.20.

**Scope, as the owner decided (2026-12-02).** This plan covers the BLD requirements only: the rule-based project
generator (BLD-001…027) and production guidance (BLD-028…051). P12.3 (the seat and rights governance server) and P12.4
(the cloud workspace, data management, parts portal, mobile and web viewer) stay parked, and with them the 98
requirements earlier plans handed to "Phase 12" because they depend on proprietary or platform-specific systems:
SQL Server databases, licensing and seats (SYS-018…034), federated sign-in, installers and updates, the SAP connector,
remoting and the HTTP web service, the cloud account pages (CLD-001…026, CLD-051…059). The owner took
them up on 2026-12-23: they are planned in [`phase-14.md`](phase-14.md), which those plans' mappings now name.

Status: `[x]` done · `[ ]` todo · *(partial)* = the task delivers the named part; the rest is listed in the mapping below.

**Definition of done for every task:** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and
`cargo test` pass; libraries, typicals, variables, the formula language, the generation plan, orders, items and their
status machines get unit tests in `seized-core` with the acceptance lines as cases; every file written or read (library
archives, configuration XML and XLSX, order spreadsheets, wire-machine CSV, instruction templates, label data) gets a
round-trip or golden-file test; generated projects are compared with golden summaries as the MCP recorded sessions are
(ADR-0209); every order-service endpoint an integration test against an in-process `seized-server` on a temporary
directory; editors and the production client get headless `egui_kittest` tests; every command-line path a test that
runs `seized-schematic-cli`; the change is looked at in the real app where it shows on screen. Architectural decisions
get an ADR before the code that depends on them.

## Interpretations

* **Both modules belong to the same program and crates**, as the configurator does (Phase 11): the library model, the
  formula language, the generation plan, orders and statuses in `seized-core` (`bld_*` and `shop_*` modules); the
  library store in `seized-store`; the authoring workbench, the questionnaire and the production client in
  `seized-schematic`; headless generation in `seized-schematic-cli`; the order service in `seized-server`.
* **The generator is not the Phase 11 configurator.** It is the lighter, macro-based tool of the spec: typicals bundle
  macros of the project's macro library, rules are configuration variables and formulas, generation inserts macros with
  their placeholder value sets (ADR-0088) into a project. Its formula language (BLD-020: bare variable names,
  `if … then … else … endif`, `?:`, `xor`, comments after `=`) differs from the configurator's (`$Param`, typed datums),
  so it gets its own small evaluator rather than a dialect switch in `config_formula`.
* **Generation goes through the editor's own paths**: macro insertion with placement (`macro_placement`), placeholder
  value assignment, page structure identifiers; one generation run is one undo step and is checked like any edit.
* **Libraries live in a store file of their own** (like the parts and harness libraries) with one editing version and
  immutable numbered versions; publishing to an organization goes through the existing `seized-server` data
  management (Phase 9), and the Designer and User roles map onto the rights system (ADR-0117) and the server's
  organization roles.
* **Script Typicals run the application's scripts** (Rhai, ADR-0181's scripting host), not C# or VB sources; Layout
  Space Typicals use the 3D layout macros and placement of Phase 8.
* **Production guidance is a client of an order service.** Orders, items, statuses, events, workplaces, schemes,
  tags, instructions and comments live in `seized-server` (SQLite, like its other services); the production client is
  a mode of the desktop application (`seized-schematic --production <server>`) that reuses its 3D view, touch input
  and printing; deep links open it at an order, enclosure and work step. Orders are built from a project (its file or
  backup archive) or from a spreadsheet template.
* **XLSX** is read and written with two dependencies (`calamine`, `rust_xlsxwriter`); configuration exchange and order
  spreadsheets share them.

## Architecture decisions due in this phase

| ADR | Decides | Needed by |
|---|---|---|
| ADR-0210 | The generator library: its store, the editing version and immutable numbered versions, publish and unpublish, the object model (typicals, groups, configurators, elements, variables) with technical and per-language display names, roles mapped onto rights and organization roles | T12.1 |
| ADR-0211 | The generator formula language: grammar, types (integer, float, text, boolean), the built-in element index and instance variables, evaluation order and errors | T12.2 |
| ADR-0212 | The generation plan: a configuration evaluated into an ordered list of macro insertions (placement, structure identifiers, macro variable values), scripts and layout steps, applied to a project as one step | T12.6 |
| ADR-0213 | Production guidance: the order service in `seized-server`, the order and item model built from a project or a spreadsheet, the status machines, the production client as an application mode, deep links and the API | T12.11 |

## Execution order

1. **Generator core:** T12.1 (library, ADR-0210) → T12.2 (formulas and variables, ADR-0211) → T12.3 (typicals and
   macros) → T12.4 (macro rules) → T12.5 (groups, instances, configurators) → T12.6 (generation, ADR-0212).
   Result: a library authored in the workbench generates pages into a project from a questionnaire.
2. **Exchange and extras:** T12.7 (configuration files, headless) → T12.8 (library files, sync) → T12.9 (script and
   layout space typicals) → T12.10 (the authoring and generation areas, roles and sharing).
3. **Production core:** T12.11 (order service, ADR-0213) → T12.12 (update, modification mode, deep links) → T12.13
   (the production client) → T12.14 (rails, ducts, components) → T12.15 (connections).
4. **Production extras:** T12.16 → T12.17 → T12.18 → T12.19 → T12.20.

---

| Task | Title | Requirements | Depends | Code |
|---|---|---|---|---|
| [x] T12.1 | The generator library (ADR-0210): the library store with its editing version and numbered versions; create, open, rename, delete (typing the name to confirm), open and delete unpublished versions; settings (unit, structure identifiers in use, ladder logic, languages); publish, unpublish and version visibility by role (Designer, User). AC: deleting a library without its exact name is refused; a published version cannot be deleted; after unpublish a User no longer lists the version, a Designer still does; removing a language removes it from every typical's translations | BLD-002 BLD-003 BLD-004 BLD-005 | Phase 11 | core, store |
| [x] T12.2 | Formulas and configuration variables (ADR-0211): the formula language and its evaluator; typed variables (mandatory, display names, selection values, visibility formula, defaults fixed or by formula); create, edit, move, delete and show usage in every container; visibility rules. AC: `=if V1==0 then V2 else V3 endif` and `=V1==0?V2:V3` agree; an unset mandatory variable blocks; switching the controlling value hides the dependent variable; the element index is refused in a visibility formula | BLD-019 BLD-020 BLD-021 | T12.1 | core |
| [x] T12.3 | Typicals and their macros: create, duplicate, rename, delete with the reference check, translate (by hand and from the project's dictionary) for every typical kind and configurators; Macro Typicals holding window, symbol and page macros of the macro library: add, replace, move, duplicate, delete, usage, preview. AC: deleting a Macro Typical a group contains reports the group; replacing a macro keeps its status, position and variable settings where they still apply | BLD-008 BLD-009 | T12.2 | core, app |
| [x] T12.4 | Macro rules: status (always generated or by formula), position (from the macro, absolute, sequential with direction and spacing), structure identifiers (from the macro, fixed, by formula, inherited from the row above) with the element index, ladder numbers, macro variables bound to configuration variables, formulas or fixed values. AC: the three-macro sequence lands 20 mm and 30 mm right of the preceding boxes; a macro variable with a fixed value offers no generate button; "Do not generate" leaves the macro out | BLD-010 BLD-011 BLD-012 BLD-013 | T12.3 | core |
| [x] T12.5 | Typical Groups, instances and configurators: group content and nesting, element status and variable bindings, importing variables upward level by level, instances with index, count, first, last, even and odd; configurators with their elements and the element template export. AC: three instances give index 0, 1, 2 and count 3; the PLC-rack example puts instance 4 at X = 120; imported Var01 and Var02 appear with the macro's selection values; a boolean variable's template entry names its type | BLD-016 BLD-017 BLD-018 BLD-022 | T12.4 | core |
| [x] T12.6 | Generation (ADR-0212): the questionnaire over a configurator (mandatory-only filter, fixed elements hidden, include and exclude, structure identifiers per macro, instances added and configured) evaluated into a generation plan applied to a new or existing project as one undo step, with its messages. AC: a configured library generates the expected pages into the target project, compared with a golden summary; adding 4 instances shows 4 sub-forms; generation with an unset mandatory variable is refused | BLD-023 BLD-024 | T12.5 | core, app |
| [x] T12.7 | Configuration exchange and headless generation: XML and XLSX import and export of configurations (instances, display-name columns, errors reported while the rest imports, values kept), and `seized-schematic-cli generate` with library, configurator, project, template, configuration file and overwrite. AC: a two-instance XML block creates two instances; an XLSX row with a value outside the selection list is reported while the others import; one command line creates a new project from a template with the given XML configuration | BLD-025 BLD-026 BLD-027 | T12.6 | core, io, cli |
| [x] T12.8 | Library files and sync: export without or with versions, export one version, import; macro synchronization against the macro library with messages for dangling references; the diagnostic report for a library that does not open. AC: export with versions and import into an empty store reproduces every version; deleting a macro variant and syncing lists the dangling reference | BLD-006 BLD-007 | T12.5 | store, app |
| [x] T12.9 | Script and Layout Space Typicals: scripts with status and unique, validated parameter names, run once after generation; layout space typicals with one 3D layout macro (one enclosure or panel, at least one rail), placement offsets and spacing, rail function assignments, applied through the 3D placement. AC: a second parameter of an existing name is refused; a layout macro with two enclosures is refused; a generated layout places its devices on the rail | BLD-014 BLD-015 | T12.6, Phase 8 | core, app |
| [x] T12.10 | The authoring and generation areas: the workbench (navigation, selection area, working section, help, tour), the generation steps with the progress overview, roles enforced, libraries shared through the organization's data management; the AI-assistant entry is the MCP server (Phase 13). AC: a User-role account cannot reach authoring and completes a generation run against a published library | BLD-001 | T12.6, T12.8 | app, server |
| [x] T12.11 | The order service (ADR-0213): orders in `seized-server` built from a project or its backup archive, or from the spreadsheet template; series of up to 30; the overview with statuses and bulk actions, disabled while an order is in use. AC: an order opened by a user shows in use and cannot be bulk-renamed; requesting 31 orders in a series is refused; an order from the pilot cabinet lists its rails, ducts, components and connections | BLD-028 BLD-029 | T12.6 | core, server |
| [x] T12.12 | Updating orders and deep links: update from a newer project with a summary, modification mode with its Modifications step and locks, links with login, workplace, order, enclosure and work step. AC: updating an order in check mode is refused; a moved device appears as "must be moved"; the sample link opens the order in the connections step at the enclosure | BLD-030 BLD-031 | T12.11 | core, server, app |
| [x] T12.13 | The production client: the application mode, the access-coded administration, the dashboard with work steps and their instructions, header, menu and work list; administrator settings (access code, working directory, storage clean-up, mail server, help URL) and the order API. AC: a non-admin user cannot open order management; an access code shorter than 4 characters is refused; clean-up with both thresholds unlimited is refused | BLD-050 BLD-051 | T12.11 | app, server |
| [x] T12.14 | Rails and ducts, components: work lists with detail views and actions, status cycling that opens the next item, locks, filters by enclosure and mounting site, multi view by rail and the terminal strip view with grouping, search by barcode or GTIN. AC: clicking the status of rail 1 sets it installed and opens rail 2; setting a rail node installed in multi view marks every child | BLD-035 BLD-036 | T12.13 | core, app |
| [x] T12.15 | Connections: the work list with its properties and filters, installing by ends or whole, connection types, cables, locks; daisy-chain colouring; property editing for spreadsheet orders with value ranges, locked properties and the change history. AC: source then target moves a connection through partially to fully installed; two connections sharing a terminal show one colour; a locked property is read-only in the edit dialog | BLD-037 BLD-038 BLD-040 | T12.14 | core, app, server |
| [x] T12.16 | Instructions, annotations and tags: the instruction template import, display per level with read confirmation, the annotations dialog (comments with attachments and mail, instructions, additional information), up to five tags. AC: an instruction requiring confirmation cannot be marked read without it; a sixth tag cannot be created; a screenshot attached to a comment goes out with the mailed comment | BLD-032 BLD-033 BLD-034 | T12.13 | core, app, server |
| [x] T12.17 | Check mode and monitoring: the check step with its statuses, editing locked while checking, checked enclosures marked; the monitoring dashboard with recent orders and comments, counts by time range, processing time, order detail with progress. AC: two clicks mark a connection correction required; two changes 5 minutes apart give 5 minutes of processing time | BLD-041 BLD-049 | T12.15 | core, app, server |
| [x] T12.18 | The 3D view for production: the layout space with its connections next to the work list, overview and clipping views, view stepping, zoom, pan, pins, transparency levels, clipping, dark-wire highlighting, undocking. AC: level 2 transparency makes mounting panels transparent; the selected item is focused | BLD-042 | T12.14, Phase 8 | app |
| [x] T12.19 | Devices: barcode scanner input, label printing data with separators, workplaces with PINs and devices, the wire-fabrication machine interface reading its CSV with holders. AC: scanning a code twice restores the list; without a PIN a PIN-protected workplace cannot be signed in; the chosen separator appears between label fields | BLD-039 BLD-043 BLD-048 | T12.15 | core, app, server |
| [x] T12.20 | Settings and schemes: user settings (design, colour, row height, 3D, language, shortcuts, labelling), the user workflow menu, the administrator's workflow switches (smart filter and the rest), column, property and button schemes. AC: selecting a scheme changes the columns at once; with smart filter on a second filter lists only values of the first result; a button scheme whose overflow holds one action is refused | BLD-044 BLD-045 BLD-046 BLD-047 | T12.14 | core, app, server |

---

## Requirement mapping (machine-checked)

Every BLD requirement is assigned below. Check with `python3 tools/check_plan.py docs/plan/phase-12.md BLD`. A
trailing `~` marks the *remaining part* of a requirement a task only partly delivers.

```
T12.1: BLD-002 BLD-003 BLD-004 BLD-005
T12.2: BLD-019 BLD-020 BLD-021
T12.3: BLD-008 BLD-009
T12.4: BLD-010 BLD-011 BLD-012 BLD-013
T12.5: BLD-016 BLD-017 BLD-018 BLD-022
T12.6: BLD-023 BLD-024
T12.7: BLD-025 BLD-026 BLD-027
T12.8: BLD-006 BLD-007
T12.9: BLD-014 BLD-015
T12.10: BLD-001
T12.11: BLD-028 BLD-029
T12.12: BLD-030 BLD-031
T12.13: BLD-050 BLD-051
T12.14: BLD-035 BLD-036
T12.15: BLD-037 BLD-038 BLD-040
T12.16: BLD-032 BLD-033 BLD-034
T12.17: BLD-041 BLD-049
T12.18: BLD-042
T12.19: BLD-039 BLD-043 BLD-048
T12.20: BLD-044 BLD-045 BLD-046 BLD-047
```
