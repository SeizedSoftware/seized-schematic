# Phase 0–1 Task Plan: Shell, Settings, Core Model, Projects, Pages

Small, ordered tasks. Each task is one focused change and one commit. It names the requirements it delivers (from
[`../spec/`](../spec/README.md)), the code it touches, what it depends on, and its tests. Tests come from the
requirements' **Acceptance** lines. Foundations are fixed in the ADRs under [`../adr/`](../adr/).

Status: `[x]` done · `[ ]` todo · *(partial)* = the task delivers the named part; the rest is listed in the mapping below.

**Definition of done for every task:** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and
`cargo test` pass. UI behaviour is tested headless with `egui_kittest` (the Acceptance lines become tests); a launch
smoke run (`timeout 6 seized-schematic`) is an extra check only. OS-dependent effects (trash, lock files, OS user/host names)
sit behind small traits with test fakes. Then tick the box and commit with message `T<id>: <title>`.
T0.2 is done only when a CI run is green on all three operating systems.

## Execution order

Build a **vertical slice** first, so the shell is built against real actions, settings and project data instead of stubs:

1. **Slice:** T0.2 → T0.3 → T1.1 → T1.3 (with hand-registered `project` and `page` property definitions) → T1.4 →
   T1.5 → T1.6 → T1.15 → thin page list in the existing panel with new-page / delete / undo.
   Result: create a project, add pages, quit, reopen; pages and undo work. T1.3/T1.15 replace the prototype
   `Project`/`Page`/`demo()` in `seized-core`; the File → Save stub is removed (persistence is immediate, ADR-0001).
2. **Registry:** T1.2 (generator for the full property catalog).
3. **Settings and shell foundations:** T0.5 → T0.4 → T0.7 → T0.6 → T0.8 → T0.9 (done).
4. **Usable editing before chrome** (reordered 2026-11-04): T0.13 (session restore) → T1.8 (open dialog,
   recent/pinned, native file dialog behind a trait) → T1.9 (property editor) → T1.17 → T1.18 → T1.20.
   The app must be able to rename pages, edit properties and open projects without typing paths before more
   presentation work.
5. **Presentation:** T0.10 (ribbon generated from the same menu data) → T0.11 → T0.12 → T0.14.
6. **Rest of Phase 1** in table order (skipping tasks already done).

---

## Phase 0: Application shell and settings

| Task | Title | Requirements | Depends | Code |
|---|---|---|---|---|
| [x] T0.1 | App skeleton: window, menu bar, page list, properties panel, canvas with grid/pan/zoom, status bar | UI-007 *(partial)* | – | app |
| [x] T0.2 | CI (fmt, clippy, test on Linux/Windows/macOS) and repo hygiene | SYS-001, SYS-003 | – | `.github/` |
| [x] T0.3 | Action registry: stable ids, metadata, enable predicates, dispatcher; menus generated from it | UI-025 *(registry)* | – | core, app |
| [x] T0.4 | Translation lookup (`tr`), English bundle, UI-language setting | UI-049 | T0.5 | app |
| [x] T0.5 | Settings registry and layered TOML stores (company/station/user/project), path variables | UI-055, UI-038, SYS-006, SYS-009 | – | core, store |
| [x] T0.6 | Settings dialog (tree, search), reset to defaults, export/import, UI and units pages | UI-042, UI-043, UI-044, UI-045 *(partial)*, UI-048, UI-050 | T0.5 | app |
| [x] T0.7 | Schemes: named presets per settings group, scheme toolbar widget, export/import | UI-041 | T0.5 | core, app |
| [x] T0.8 | Keyboard: default shortcuts, customizable bindings, keyboard-only operation | UI-027, UI-030 | T0.3, T0.5 | app |
| [x] T0.9 | Docking with `egui_dock`, undocked editors, named workspaces | UI-015, UI-016, UI-017, UI-033 | T0.5 | app |
| [x] T0.10 | Ribbon (or menu bar, a setting), quick access toolbar, find-command field, ribbon customization | UI-008 *(partial)*, UI-009, UI-010, UI-011, UI-028 *(partial)*, UI-029 *(partial)* | T0.3, T0.5 | core, app |
| [x] T0.11 | Backstage (File) view: information/new/open/recent/delete/close/settings/help/exit | UI-014, UI-006 | T0.3 | app |
| [x] T0.12 | Main and editor status bars | UI-012 *(partial)*, UI-013 *(partial)* | T0.3 | app |
| [x] T0.13 | Startup, session restore, exit, environment self-check, settings migration, offline operation | UI-001, UI-003, SYS-004, SYS-017 | T0.5 | app |
| [x] T0.14 | Common widgets: table interaction and table pop-up menu (navigator list view), preview tile width | UI-031 *(partial)*, UI-032 *(partial)*, UI-040 *(partial)* | – | app |

## Phase 1: Core model, persistence, projects, structure, pages

| Task | Title | Requirements | Depends | Code |
|---|---|---|---|---|
| [x] T1.1 | Value types: text, multilingual text with fallback, int, decimal, bool, quantity + unit groups, coordinate, date/time | PRPC conventions, UI-050 *(formatting)* | – | core |
| [x] T1.2 | Property registry generated from the spec tables (tool + checked-in TOML), registry API | PRPA-*, PRPB-*, PRPC-* *(definitions)* | T1.1 | tools, core |
| [x] T1.3 | Object model: `ObjectId` (UUID v7), classes, `PropertyBag` with validation, slots, read-only, computed resolvers | ADR-0002, ADR-0004 | T1.2 | core |
| [x] T1.4 | Commands, transactions, history; undo/redo actions and list dialogs | GED-007 *(model)*, GED-057 | T1.3, T0.3 | core, app |
| [x] T1.5 | SQLite store: schema v1, write-through on commit, load, migrations | PRJ-001 *(storage)*, SYS-007 *(project db)* | T1.3, T1.4 | store |
| [x] T1.6 | Project files (`.ssch` + `.sschdata`): create/open/close, editing modes with lock, delete to trash, file states | PRJ-001, PRJ-002 *(normal/exclusive/read-only)*, PRJ-005 | T1.5 | store, app |
| [x] T1.7 | Basic projects: new project from a basic project (creator/date options, recent list), basic project from a project | PRJ-003 *(partial)*, PRJ-006 *(partial)*, PRJ-007 *(partial)*, PRJ-008 *(partial)* | T1.6 | store, app |
| [x] T1.8 | Open dialog, recent and pinned projects, drag-and-drop open | PRJ-009, PRJ-014 | T1.6, T0.11 | app |
| [x] T1.9 | Property editor widget: grid and tabbed dialog by category, multilingual editor, read-only; list/tree configuration | UI-021, UI-034, UI-035 | T1.3 | app |
| [x] T1.10 | Project properties, statistics, project formats, user code, show users (for the open project) | PRJ-015, PRJ-022 *(partial)*, PRJ-025 *(partial)*, PRJ-038 *(partial)*, PRJ-057 | T1.9, T1.6 | core, app |
| [x] T1.11 | Identifier blocks: signs, main/sub-identifiers, separators; parse/format full page and device names | PRJ-028 *(partial)*, PDAT-001 *(partial)* | T1.3 | core |
| [x] T1.12 | Page structure schemes (state and order of each block), signs and separators, automatic separation, change rules | PRJ-026 *(partial)*, PRJ-027 *(partial)*, PRJ-029 *(partial)*, PRJ-030 *(partial)*, PRJ-031 *(partial)* | T1.11, T0.7 | core, app |
| [x] T1.13 | Structure identifier database with descriptions and ordering; implicit creation from page edits | PDAT-002, PDAT-005 *(partial)* | T1.11, T1.5 | core, store |
| [x] T1.14 | Structure identifier management (list view): create, move, rename, merge, replace, usage, delete, clean up, permanent commit | PDAT-003 *(partial)*, PDAT-004 *(partial)*, PDAT-006 *(partial)*, PDAT-007 *(partial)*, PDAT-008, PDAT-009 *(partial)*, PDAT-010 *(partial)*, PDAT-012 *(partial)*, PDAT-013 *(partial)* | T1.13, T1.9 | app |
| [x] T1.15 | Page model: naming rules, page types, property set, sheet counting, output order | PAGE-002, PAGE-003, PAGE-004, PAGE-006, PAGE-009 | T1.11, T1.5 | core |
| [x] T1.16 | Page-name suggestion and project page settings (subpage style, leading zeros, default plot frame and grids) | PAGE-005 *(partial)*, PAGE-024 *(partial)* | T1.15, T0.5 | core |
| [x] T1.17 | Page navigator: structure tree, list view, icons, tree settings, multi-project, context menu, open/close, preview | PAGE-001, PAGE-007, PAGE-008, PAGE-015, PAGE-016, PAGE-025, PRJ-035, UI-018, UI-019, UI-020, UI-037 | T1.15, T0.9 | app |
| [x] T1.18 | New page, page properties and full page name dialogs; delete; edit properties | PAGE-012, PAGE-013, PAGE-014, PAGE-023 | T1.17, T1.16 | app |
| [x] T1.19 | Copy, cut and paste pages within and between projects, adapting structure | PAGE-017 *(partial)*, PAGE-018 *(partial)*, PAGE-019 *(partial)*, PRJ-034 *(partial)* | T1.18 | core, app |
| [x] T1.20 | Renumber and rename pages with preview | PAGE-020, PAGE-021, PAGE-022 | T1.18 | core, app |
| [x] T1.21 | Filters: filter schemes, criteria dialog, quick input; page filter; identifier picker dialog with filters | UI-023 *(partial)*, UI-024 *(partial)*, PAGE-010 *(partial)*, PDAT-013 *(rest, partial)* | T1.17, T0.7 | core, app |
| [x] T1.22 | Drag and drop: pages within the navigator (move, Ctrl copy), files from the file manager | UI-022 *(partial)*, PAGE-017 *(rest)* | T1.17 | app |
| [x] T1.23 | External document pages; basic projects embed the files they refer to | PAGE-011 *(partial)*, PRJ-003 *(rest, partial)* | T1.15 | core, app |
| [x] T1.24 | Project management database and dialog: load directories, open/move/rename/delete/copy, filter, Update data, project list, view/edit of properties | PRJ-016 *(partial)*, PRJ-017 *(partial)*, PRJ-018 *(partial)*, PRJ-019 *(partial)*, PRJ-020, PRJ-021 *(partial)*, PRJ-024 *(partial)* | T1.6, T1.21 | store, app |
| [x] T1.25 | Backup and restore of projects (save additionally); a backup as the basis of a new project | PRJ-047 *(partial)*, PRJ-049 *(partial)*, PRJ-050 *(partial)*, PRJ-006 *(rest)* | T1.6 | store, app |
| [x] T1.26 | Reorganize project database; synchronize project data (settings and schemes; layers and the other kinds as they arrive) | PRJ-012 *(partial)*, PRJ-013 *(partial)* | T1.5, T0.7 | store, app |
| [x] T1.27 | Command-line interface: start parameters, action invocation, `new`/`info`/`export-json`/`reorganize` | AUTO-008, AUTO-009 *(partial)*, API-010 *(partial)*, API-011 *(partial)*, PRJ-012 *(rest)* | T0.3, T1.6 | cli, app |
| [x] T1.28 | Several projects open at once: navigators show all, commands restricted to one project's selection, filters without project-specific schemes; copy dialog with source and target trees, filter and preview | UI-019 *(rest, partial)*, PAGE-001 *(rest)*, PAGE-018 *(rest)* | T1.17 | app |
| [x] T1.29 | Navigator columns configurable (schemes), in-place cell editing with the value-editing pop-up items, column reordering, table keyboard (arrows, F2, Enter), dragging identifier rows | PAGE-008 *(rest, partial)*, UI-034 *(rest, partial)*, UI-027 *(rest, partial)*, UI-031 *(rest, partial)*, UI-032 *(rest, partial)* | T1.17, T1.9 | app |

---

## Requirement mapping (machine-checked)

Every requirement of the areas Phases 0–1 touch is assigned below: to a task, or to the later phase that owns it.
`tools/check_plan.py` verifies that each ID of UI, PRJ, PAGE, PDAT, SYS is assigned exactly once without a marker.
A trailing `~` (e.g. `PRJ-002~`) marks the *remaining part* of a requirement that a task only partly delivers; such
entries may repeat the ID in later phases so leftover work is never dropped.

```
T0.1: UI-007
T0.2: SYS-001 SYS-003
T0.3: UI-025
T0.4: UI-049
T0.5: UI-055 UI-038 SYS-006 SYS-009
T0.6: UI-042 UI-043 UI-044 UI-045 UI-048 UI-050
T0.7: UI-041
T0.8: UI-027 UI-030
T0.9: UI-015 UI-016 UI-017 UI-033 UI-027~
T0.10: UI-008 UI-009 UI-010 UI-011 UI-028 UI-029
T0.11: UI-014 UI-006 PRJ-014~
T0.12: UI-012 UI-013
T0.13: UI-001 UI-003 SYS-004 SYS-017
T0.14: UI-031 UI-032 UI-040
T1.5: SYS-007
T1.6: PRJ-001 PRJ-002 PRJ-005
T1.7: PRJ-003 PRJ-006 PRJ-007 PRJ-008
T1.8: PRJ-009 PRJ-014
T1.9: UI-021 UI-034 UI-035
T1.10: PRJ-015 PRJ-022 PRJ-025 PRJ-038 PRJ-057
T1.11: PRJ-028 PDAT-001
T1.12: PRJ-026 PRJ-027 PRJ-029 PRJ-030 PRJ-031 PRJ-028~ PDAT-001~
T1.13: PDAT-002 PDAT-005
T1.14: PDAT-003 PDAT-004 PDAT-006 PDAT-007 PDAT-008 PDAT-009 PDAT-010 PDAT-012 PDAT-013 PDAT-001~
T1.15: PAGE-002 PAGE-003 PAGE-004 PAGE-006 PAGE-009
T1.16: PAGE-005 PAGE-024
T1.17: PAGE-001 PAGE-007 PAGE-008 PAGE-015 PAGE-016 PAGE-025 PRJ-035 UI-018 UI-019 UI-020 UI-037
T1.28: UI-019~ PAGE-001~ PAGE-018~ UI-023~
T1.29: PAGE-008~ UI-034~ UI-027~ UI-031~ UI-032~ PDAT-006~
T1.18: PAGE-012 PAGE-013 PAGE-014 PAGE-023
T1.19: PAGE-017 PAGE-018 PAGE-019 PRJ-034
T1.20: PAGE-020 PAGE-021 PAGE-022
T1.21: UI-023 UI-024 PAGE-010 PDAT-013~
T1.22: UI-022 PAGE-017~
T1.23: PAGE-011 PRJ-003~
T1.24: PRJ-016 PRJ-017 PRJ-018 PRJ-019 PRJ-020 PRJ-021 PRJ-024 PRJ-006~ PRJ-008~ PRJ-022~ PRJ-025~ PRJ-038~
T1.25: PRJ-047 PRJ-049 PRJ-050 PRJ-006~
T1.26: PRJ-012 PRJ-013
T1.27: AUTO-008 AUTO-009 API-010 API-011 PRJ-012~
Phase 2 (graphical editor, layers (also as synchronizable project data), project groups with their coloured edges and extra navigators, export/print incl. printing only filtered pages and external document pages (plot frame in PDF export), embedding hyperlinked files and images in basic projects, full main-window layout, editor windows: main working window, flyouts, undocked editors' own ribbons, direct-editing marker and text-entry language in status bars, colour picker with its first users: graphical settings, layers, display formats; standard plot frame and path numbering per project, path numbering options of the project page settings): PAGE-024~ PAGE-010~ PAGE-011~ PRJ-003~ UI-046 PRJ-007~ PRJ-013~ UI-039 UI-008~ UI-012~ UI-013~ UI-007~ UI-016~ UI-017~ PAGE-026..043 PAGE-045..047 PAGE-051..056 PDAT-014..022
Phase 4 (connections: stale-connection markers in the status bar; regenerating optimized connections when reorganizing; device and PLC numbering formats per project): UI-012~ PRJ-007~ PRJ-012~
Phase 3 (devices, tree representation formats per object type (block format), DT syntax incl. its check dialog on replace, drag and drop of functions and parts into editors, navigators and property dialogs, macros and CAD files dropped from the file manager, filter criteria on functions placed on pages and the criteria tree with find, insert-center filters, the object-identifier picker, device tags of copied pages (insertion mode, DT tab) and of devices copied between structures, identifier usage by devices, identifiers registered from device, cable and macro edits, property search scope, device tags following page structure edits, graphical preview of functions, symbols and macros; device structure schemes per device category, the superior option, extended reference identification with the product aspect, the object identifier of pages, inheritance from structure and device boxes): UI-040~ PDAT-011 UI-036 PAGE-023~ UI-022~ PAGE-010~ UI-024~ PDAT-013~ PRJ-034~ PAGE-019~ PDAT-005~ PDAT-009~ PDAT-010~ PRJ-026~ PRJ-027~ PRJ-029~ PRJ-030~ PRJ-031~ PRJ-032 PRJ-033 UI-034~
Phase 5 (checks, removing duplicate parts when reorganizing, check-run schemes and report templates as synchronizable project data, master data sync incl. backing up and restoring master data and comparing a restored project's master data with the pool, BOM, spreadsheet interchange, translation items of field pop-up menus, preview of messages and parts, frozen report pages in the statistics, page names padded to the minimum length in reports, the page-counting property and table-of-contents run of the page settings): PAGE-005~ PAGE-024~ UI-032~ UI-040~ PRJ-025~ PRJ-036 PRJ-039 PDAT-023..034 SYS-008 PRJ-052 PRJ-047~ PRJ-050~ PRJ-012~ PRJ-013~
Phase 6 (the page list across several open projects with a project column, grey backgrounds of write-protected projects; the list actions Select in tree and List with preselection, arrow keys in navigator trees, reopening tables at the last edited cell, resizing several selected columns together, the Paste properties/values, Multi-line input and Update selection list pop-up items; command-line settings resets and restores, station, company and path schemes; project management extras: zipped and filed-off projects, the file-off and archive backup methods with split backups, the Links dialog and per-project backup settings, import/export/compress/automated processing, load/output project information, master data sync, verification, Statistics/Structure/Status/Users tabs for the selected project; filter removal by project compression, the identifier picker's tree view, multiple clipboards, Number and Edit structures in the page insertion dialog, identifier editor tree tab with New identifier dialog, spreadsheet paste, change protection and search-result lists, renaming identifiers from navigator nodes, sort submenu and pre-planning descriptions; actions catalog for scripting incl. ribbon actions with command lines and custom button images, rights, archived/completed/revision file states, full command-line actions, macros, plugins, XML exchange, compress/clean-up, packing, multi-user, external editing, verification, comments, working sections, subprojects, revisions, PDF device pages, output languages, runtime/API compat): UI-028~ UI-029~ UI-047 UI-054 PRJ-010 PRJ-011 PRJ-023 PRJ-037 PRJ-040..046 PRJ-048 PRJ-047~ PRJ-049~ AUTO-009~ API-010~ PAGE-008~ UI-027~ UI-031~ UI-032~ UI-019~ PRJ-051 PRJ-053..056 PRJ-058..081 PDAT-035..056 PAGE-044 PAGE-048..050 SYS-005 UI-025~ UI-045~ PRJ-002~ API-011~ PAGE-015~ PAGE-017~ PAGE-019~ PRJ-017~ PRJ-018~ PRJ-021~ PRJ-024~ PRJ-025~ PRJ-038~ UI-023~ PDAT-013~ PDAT-003~ PDAT-004~ PDAT-007~ PDAT-012~
Phase 7 (fluid power: the higher-level function number block): PRJ-028~
Phase 8 (3D rendering quality; routing-network marker, quick snap and viewing angle in status bars; layout-space count in the statistics): UI-051 UI-012~ UI-013~ PRJ-025~
Phase 14 (SQL server project management databases; command-line licensing, product variants, remoting and web service, add-in registration, debugger and crash restart; updates incl. the update-available and diagnostic-logging markers, online docs incl. F1 context help once user documentation exists, cloud, remote access, SQL Server, governance, server/companion environments): UI-004 UI-012~ UI-002 UI-005 UI-026 UI-052 UI-053 PRJ-004 SYS-002 PRJ-016~ AUTO-009~ API-010~ SYS-010..016 SYS-018..034
```

Property model (PRPA, PRPB, PRPC): all definitions are loaded by T1.2. Each class's behaviour is delivered by the task
that implements that class (pages in T1.15, projects in T1.10, functions in Phase 3, …).
