# Seized Schematic roadmap

Small, dependency-ordered tasks. Each task has an **ID**, a one-line goal and an **acceptance
criterion (AC)** you can verify. Finish a phase before starting the next unless a task says
otherwise. Section numbers like (§7) refer to [`FEATURES.md`](FEATURES.md).

**Detailed requirements:** every task below is backed by the functional spec in [`spec/`](spec/README.md)
(2,583 requirements, each `PREFIX-NNN` with Shall / Details / UI / Acceptance). Each phase lists the spec
sections it implements; within a section, build `[core]` requirements first, then `[ext]`, then `[later]`.
Before starting a task, read the cited spec section(s) and turn the matching requirements' **Acceptance** lines into tests.

Status: `[x]` done · `[ ]` todo

---

## Product family

Seized is SeizedSoftware's family of products, one case and one repository each
([ADR-0036](adr/0036-seized-family.md)). This roadmap
is Case #001, **Seized Schematic** (schematics, devices, and later connections, parts, reports and panel building).
**Seized Draft** (general 2D CAD: the graphical editor and its output without the schematic layer) follows later.
Both build on the shared `seized-*` crates, which move from this repository
(`SeizedSoftware/seized-schematic`) to a shared one when Draft starts; [ADR-0033](adr/0033-product-family-and-repository.md) gives the structure.

**Parked.** Until the owner resumes it, all work goes to the schematic application (the phases below). The
workspace split and the Draft application are then planned as their own tasks; the later the split, the more code
it moves, which ADR-0033 accepts as the price of focus.

## Architecture decisions (accepted ADRs are in [`adr/`](adr/); the table below is the original proposal)

| # | Decision | Proposed default |
|---|---|---|
| A1 | GUI toolkit | **egui / eframe** (immediate mode, custom canvas painting is easy, pure Rust, also runs as WASM) |
| A2 | Project file format | **SQLite** (`rusqlite`) single file, `.ssch`: transactional, multi-user-friendly, queryable for reports. JSON export for diffs/tests. |
| A3 | Geometry kernel (2D) | Own `f64` types plus `kurbo` / `lyon` for curves and tessellation |
| A4 | Undo/redo | **Command pattern**: every model mutation is a reversible `Command` on a stack. No direct field mutation from the UI. |
| A5 | Object identity | `Uuid` for every object, plus stable property IDs (numeric) for properties |
| A6 | Property system | Generic typed property bag (`PropertyId → Value`, multilingual strings, indexed values). Drives dialogs, tables, reports, forms, scripting. |
| A7 | Scripting | **Rhai** first (pure Rust, sandboxed). Python later via PyO3. |
| A8 | Export | PDF via `printpdf` or `krilla`, DXF via `dxf` crate, images via `tiny-skia` |
| A9 | 3D (late) | `wgpu`; an own STEP reader (ADR-0244) |

Crate layout (grows over time):
```
crates/
  seized-core      data model, properties, commands, undo   (no UI)
  seized-geom      2D geometry, snapping, hit testing
  seized-store     SQLite persistence, import/export
  seized-logic     connection/potential/net engine, cross-refs, numbering, checks
  seized-report    forms, plot frames, report generation
  seized-io        PDF / DXF / image / CSV / XML exchange
  seized-script    actions + scripting
  seized-schematic      egui desktop application
  seized-schematic-cli  headless command line
```

---

## Phase 0: Application shell (§1)

> **Superseded by the detailed task plan [`plan/phase-0-1.md`](plan/phase-0-1.md)** (41 tasks, every requirement mapped). The list below is kept as the original outline.

Spec: [UI](spec/01-ui-settings.md) (UI-*) · platform/system requirements [SYS-001…016](spec/s3-licensing-sysreq.md)


- [x] **P0.1** Cargo workspace with `seized-core` and `seized-schematic`. *AC: `cargo build` and `cargo test` pass.*
- [x] **P0.2** Main window titled "Seized Schematic" with menu bar, status bar. *AC: app launches, menus open.*
- [x] **P0.3** Left page navigator, right properties panel (toggle via View menu). *AC: panels show demo project pages and selected page properties.*
- [x] **P0.4** Canvas with sheet, plot-frame border, dot grid, pan (middle/right drag), zoom (wheel around cursor). *AC: status bar shows cursor X/Y in mm and zoom.*
- [ ] **P0.5** CI: GitHub Actions running `fmt --check`, `clippy -D warnings`, `test` on Linux/Windows/macOS. *AC: green badge on README.*
- [ ] **P0.6** Keyboard shortcuts registry (`Ctrl+N/O/S/Z/Y`, `F` = fit). *AC: shortcuts trigger menu actions.*
- [ ] **P0.7** Dark/light theme toggle persisted with `eframe` storage. *AC: theme survives restart.*
- [ ] **P0.8** Dockable panels via `egui_dock` (navigator, properties, messages as tabs). *AC: user can drag a panel to another side; layout persists.*
- [ ] **P0.9** Settings infrastructure: User/Station/Company/Project levels, TOML files, settings dialog skeleton. *AC: change grid size in settings → canvas updates and persists.*

## Phase 1: Core model, persistence, undo (§2, §3, §4)

> **Superseded by the detailed task plan [`plan/phase-0-1.md`](plan/phase-0-1.md)** (41 tasks, every requirement mapped). The list below is kept as the original outline.

Spec: [PRJ](spec/02-projects.md) · structure identifiers in [PDAT](spec/12-project-data.md) · property model [PRPA](spec/80-property-model-parts.md) / [PRPB](spec/81-property-model-functions-connections.md) / [PRPC](spec/82-property-model-project-pages-forms.md) (P1.1 implements the property system from these) · page model in [PAGE](spec/03-pages-output.md)


- [ ] **P1.1** Property system: `PropertyId`, `Value` enum (text, multilingual text, int, float, bool, enum, length), `PropertyBag`. *AC: unit tests for get/set/multilingual fallback.*
- [ ] **P1.2** `Command` trait + `History` (undo/redo, merge, transactions). *AC: test: 3 commands, undo 2, redo 1 → expected state.*
- [ ] **P1.3** Project model: `Project`, `Page`, `PageType`, project properties. All mutations via commands. *AC: tests create/rename/delete page with undo.*
- [ ] **P1.4** SQLite store: schema v1, save/load project. *AC: round-trip test (save → load → equal).*
- [ ] **P1.5** File → New / Open / Save / Save As / Recent projects in UI. *AC: create project, add pages, restart, reopen, pages present.*
- [ ] **P1.6** Schema migrations framework. *AC: v1 file opens after adding a v2 migration.*
- [ ] **P1.7** Structure identifiers (`==`, `=`, `+`, `++`, `&`, user-defined), project structure config. *AC: page names render as `=A1+K1&EFS1/3`.*
- [ ] **P1.8** Page navigator: tree by structure + list view, create/delete/rename/copy/move pages, renumber pages. *AC: drag a page to another structure node updates its identifiers.*
- [ ] **P1.9** Page properties dialog (tabbed, generated from the property system). *AC: edit description → undoable.*
- [ ] **P1.10** Project properties dialog. *AC: values persist.*
- [ ] **P1.11** Backup/restore (zip of `.ssch` + attachments). *AC: restore yields an identical project.*
- [ ] **P1.12** Headless `seized-schematic-cli` with `new`, `info`, `export-json`. *AC: CLI prints page list of a project.*

## Phase 2: 2D graphical editor (§5, §21)

Spec: [GED](spec/04-graphical-editor.md) · [PAGE](spec/03-pages-output.md) (export/import/print) · layers in [PDAT](spec/12-project-data.md)

Detailed tasks with their requirements: [`plan/phase-2.md`](plan/phase-2.md); page content model in
[ADR-0007](adr/0007-page-graphics.md). The items below are the original outline.


- [ ] **P2.1** Geometry types (point, line, arc, circle, ellipse, polyline, spline, text) in `seized-geom` with transforms. *AC: unit tests for rotate/mirror/scale.*
- [ ] **P2.2** Page content model: graphic elements stored per page, rendered on canvas. *AC: saved elements reload and render.*
- [ ] **P2.3** Tool framework (active tool state machine, Esc cancels, right-click menu). *AC: switching tools resets state cleanly.*
- [ ] **P2.4** Draw line / rectangle / circle / arc / polyline tools. *AC: each creates undoable elements.*
- [ ] **P2.5** Grid snap + increment + ortho mode. *AC: points land on grid; ortho forces 0/90°.*
- [ ] **P2.6** Object snap (end, mid, center, intersection, perpendicular, tangent) with markers. *AC: snapping indicator appears and point is exact.*
- [ ] **P2.7** Hit testing + selection (click, window, crossing, add/remove with Shift/Ctrl). *AC: selection highlight; properties panel shows selection.*
- [ ] **P2.8** Move, copy, delete, rotate, mirror, scale of selection. *AC: all undoable.*
- [ ] **P2.9** Clipboard cut/copy/paste within and between pages. *AC: paste at cursor.*
- [ ] **P2.10** Text tool: font, size, alignment, multi-line, rotation. *AC: text renders at the same size in PDF export (later).*
- [ ] **P2.11** Coordinate input box (absolute/relative/polar). *AC: typing `@50<0` draws a 50 mm line.*
- [ ] **P2.12** Line styles, widths, colors, fills/hatches. *AC: styles persist.*
- [ ] **P2.13** Layers: model, layer manager panel (visible/locked/print/color). *AC: hiding a layer hides its elements.*
- [ ] **P2.14** Trim / extend / fillet / chamfer / stretch. *AC: geometry tests.*
- [ ] **P2.15** Group/ungroup, align, distribute, z-order. *AC: undoable.*
- [ ] **P2.16** Dimensions (linear, aligned, angular, radius, baseline, continued). *AC: dimension updates when geometry moves.*
- [ ] **P2.17** Images & hyperlinks & QR codes on pages. *AC: PNG insert renders.*
- [ ] **P2.18** Plot frames v1 (hard-coded A3/A4 with title block placeholders bound to properties). *AC: changing project name updates the title block.*
- [ ] **P2.19** PDF export (vector, text searchable, page bookmarks). *AC: exported PDF opens in a viewer and matches the screen.*
- [ ] **P2.20** Image export (PNG/SVG). *AC: file written.*
- [ ] **P2.21** DXF export & import (lines, arcs, text, layers). *AC: round-trip keeps geometry.*
- [ ] **P2.22** Print via system dialog. *AC: prints one page.*

## Phase 3: Symbols, functions, devices (§6, §7)

Spec: [DEV](spec/05-symbols-devices.md) · [EDT](spec/06-schematic-editing.md) · [FUN](spec/11-functions-part-selection.md) · function definition taxonomy [FDEF](spec/83-function-definitions-exchange.md) (P3.4) · symbol editor in [MD](spec/13-master-data-forms.md)

Detailed tasks with their requirements: [`plan/phase-3.md`](plan/phase-3.md); function, device and symbol model in
[ADR-0018](adr/0018-functions-devices-symbols.md). The items below are the original outline.


- [ ] **P3.1** Symbol model: graphics + connection points (position, direction, designation) + 8 variants. *AC: render all variants of a test symbol.*
- [ ] **P3.2** Symbol library file format + loader. Ship a small IEC 60617 starter library (own drawings). *AC: library with ≥30 symbols loads.*
- [ ] **P3.3** Symbol picker (search, preview, variant selection) and place symbol tool. *AC: placed symbol saved and reloads.*
- [ ] **P3.4** Function definitions library (category/group/definition, connection point logic). *AC: coil and NO-contact definitions exist and drive behavior.*
- [ ] **P3.5** Function & device model: device = main + auxiliary functions, representation types. *AC: unit tests.*
- [ ] **P3.6** Device tag (DT) model & formatting with structure identifiers and prefix codes (IEC 81346-2 letter codes). *AC: `=A1+K1-K3` parses/prints.*
- [ ] **P3.7** Property dialog for functions (DT, connection designations, technical data). *AC: editing DT updates text on canvas.*
- [ ] **P3.8** Property texts on symbols (movable, dockable, show/hide). *AC: moved text position persists.*
- [ ] **P3.9** Device navigator (tree by DT, placed/unplaced, drag to canvas). *AC: drag an unplaced function to place it.*
- [ ] **P3.10** DT adoption (left/up search direction). *AC: contact placed right of coil adopts its DT.*
- [ ] **P3.11** Device boxes & structure boxes. *AC: functions inside a box get its DT/identifier.*
- [ ] **P3.12** Black boxes, PLC box placeholder, device connection points. *AC: renders and holds properties.*
- [ ] **P3.13** Symbol editor (create/edit symbols and connection points in the app). *AC: user-made symbol placeable.*
- [ ] **P3.14** Insert center (unified search for symbols, macros, parts; favorites, tags). *AC: search "coil" finds symbol and part.*
- [ ] **P3.15** Find & replace in project data. *AC: replace text in all DTs, undoable.*
- [ ] **P3.16** Table editing of objects (spreadsheet view with multi-edit). *AC: change 10 DTs in a table.*
- [ ] **P3.17** User-defined properties. *AC: custom property appears in dialogs and reports.*

## Phase 4: Electrical logic (§8–§13)

Spec: [CON](spec/07-connections.md) · [CAB](spec/08-cables-topology-harness.md) · [NUM](spec/10-numbering.md) · [TRM](spec/18-terminals-plugs.md) · [PLC](spec/19-plc.md) · cross-references and global editing in [EDT](spec/06-schematic-editing.md)

Detailed tasks with their requirements: [`plan/phase-4.md`](plan/phase-4.md); the ADRs it calls for are listed
there (ADR-0037 to ADR-0040). The items below are the original outline.

- [ ] **P4.1** Autoconnect engine: derive connections from aligned connection points per page. *AC: two symbols aligned vertically produce a connection in the model.*
- [ ] **P4.2** Connection symbols (corner, T-node with direction, crossing, jumper, break). *AC: T-node direction changes connection targets.*
- [ ] **P4.3** Interruption points with cross-references across pages. *AC: arrow text shows `/5.3`.*
- [ ] **P4.4** Connection definition points + connection properties (cross-section, color, number). *AC: properties visible in connection list.*
- [ ] **P4.5** Potentials & signals: propagation across nets, potential definition points, highlight. *AC: L1 highlighted across 3 pages.*
- [ ] **P4.6** Connections navigator & incremental recalculation on edit. *AC: moving a symbol updates connections with no full rebuild.*
- [ ] **P4.7** Cross-references: main ↔ auxiliary, contact images (in path + table). *AC: coil shows contact image with page/column of contacts.*
- [ ] **P4.8** Column/row path system from plot frame (for cross-ref addressing). *AC: element position yields `page.column`.*
- [ ] **P4.9** Online device numbering on insert (formats per category). *AC: placing 3 motors yields M1, M2, M3.*
- [ ] **P4.10** Offline renumbering of devices (range, format, preview). *AC: renumber dialog shows before/after.*
- [ ] **P4.11** Wire numbering (format groups by potential/page-column, place numbering CDPs). *AC: wires numbered automatically.*
- [ ] **P4.12** Terminal strips & terminals (model, navigator, jumpers, multi-level, accessories). *AC: generate 10 terminals, sort, jumper 1–3.*
- [ ] **P4.13** Plugs & pins. *AC: plug navigator lists pins.*
- [ ] **P4.14** Cables: definition lines, shields, conductor assignment, auto-generate. *AC: cable over 4 wires assigns conductors BK/BN/GY/BU.*
- [ ] **P4.15** PLC model: cards, connection points, channels, address formats, auto-addressing. *AC: 16-channel DI card addressed I0.0–I1.7.*
- [ ] **P4.16** PLC navigator + assignment list CSV import/export. *AC: round-trip CSV.*
- [ ] **P4.17** Spare items / reserve contacts / unplaced function handling. *AC: unused contacts listed.*
- [ ] **P4.18** Global edit mode across representations + synchronization/correction runs. *AC: DT change on report page propagates to schematic.*
- [ ] **P4.19** Change/device protection (lock objects and properties). *AC: protected device rejects edits.*

## Phase 5: Parts, reports, checks (§16–§18)

Spec: [PART](spec/14-parts-rights.md) · [FUN](spec/11-functions-part-selection.md) (part selection) · [MD](spec/13-master-data-forms.md) (forms, plot frames, master data) · [RPT](spec/15-checks-reports.md) · BOM in [PDAT](spec/12-project-data.md) · report form types and parts exchange format in [FDEF](spec/83-function-definitions-exchange.md)

Detailed tasks with their requirements: [`plan/phase-5.md`](plan/phase-5.md); the ADRs it calls for are listed there. The items below are the original outline.


- [ ] **P5.1** Parts database (separate SQLite) model + parts management window. *AC: create/edit/search parts.*
- [ ] **P5.2** Parts import/export (CSV, XML). *AC: import 1,000 parts in < 2 s.*
- [ ] **P5.3** Function templates on parts + part selection at devices (filter/preselect). *AC: selecting a contactor part creates its coil+contacts.*
- [ ] **P5.4** Accessories, assemblies, modules. *AC: accessory auto-added to BOM.*
- [ ] **P5.5** Forms engine: placeholders, rows, next form, dynamic rows. *AC: parts list form spans 3 pages automatically.*
- [ ] **P5.6** Form editor UI. *AC: user changes a column, regenerated report reflects it.*
- [ ] **P5.7** Plot frame editor UI (replaces P2.18 hard-coded frames). *AC: custom title block in use.*
- [ ] **P5.8** Reports: title page, table of contents, parts list, BOM summary. *AC: generated pages update after change.*
- [ ] **P5.9** Reports: device tag list, terminal diagram, cable overview/diagram, connection list, plug diagram, PLC overview, potential overview, revision overview. *AC: each report type has a golden-file test.*
- [ ] **P5.10** Report templates (store sets of reports with filters/sorting), update all, frozen pages, embedded reports. *AC: "Update reports" regenerates all.*
- [ ] **P5.11** Bill of materials navigator + export. *AC: BOM to CSV/XLSX.*
- [ ] **P5.12** Labeling / manufacturing data export (configurable schemes → CSV/XLSX/XML). *AC: wire label list export.*
- [ ] **P5.13** Check-run engine: rule trait, rule registry, severity schemes. *AC: 20 initial rules (duplicate DT, open connection points, missing part, …).*
- [ ] **P5.14** Message navigator + canvas markers + online checks. *AC: double-click jumps to the error location.*
- [ ] **P5.15** Master data manager (system ↔ project sync, find missing). *AC: missing symbol detected and restored.*

## Phase 6: Productivity (§14, §19, §20, §2 multi-user, §23)

Spec: [MAC](spec/09-macros-options.md) · revisions in [PDAT](spec/12-project-data.md) · [TRN](spec/16-translation-standards.md) · [AUTO](spec/17-automation-actions.md) · [API](spec/s4-api.md) · multi-user, subprojects, working sections, comments, external editing, verification in [PRJ](spec/02-projects.md) · rights in [PART](spec/14-parts-rights.md) and [SYS-018…034](spec/s3-licensing-sysreq.md)

Detailed tasks with their requirements: [`plan/phase-6.md`](plan/phase-6.md); the ADRs it calls for are listed there. The items below are the original outline.


- [ ] **P6.1** Window macros: create from selection, insert with renumbering. *AC: inserted macro gets new DTs.*
- [ ] **P6.2** Macro variants & representation types, page macros. *AC: variant switch on placed macro.*
- [ ] **P6.3** Placeholder objects & value sets. *AC: inserting a macro with value set "5.5 kW" fills properties.*
- [ ] **P6.4** Macro projects with macro boxes → bulk macro generation. *AC: 10 macros generated.*
- [ ] **P6.5** Project options (variant on/off sections). *AC: toggling option hides devices from BOM.*
- [ ] **P6.6** Revision control: complete project, revisions, change markers, property comparison. *AC: changed page shows revision cloud.*
- [ ] **P6.7** Multilingual texts + dictionary + auto translation + missing-word export/import. *AC: project in DE/EN switching display language.*
- [ ] **P6.8** Actions registry: every command addressable by name with parameters. *AC: menu items invoke actions.*
- [ ] **P6.9** Scripting (Rhai) calling actions, plus script manager. *AC: script exports all pages to PDF.*
- [ ] **P6.10** CLI batch automation (`seized-schematic-cli run --project x --action reports.update`). *AC: headless report update.*
- [ ] **P6.11** Automated processing schemes (chain actions over many projects). *AC: batch over a folder.*
- [ ] **P6.12** External editing (export properties to XLSX, re-import changes). *AC: round-trip edits DT descriptions.*
- [ ] **P6.13** Multi-user (SQLite WAL + row-level locks/lease table, conflict notifications). *AC: two instances edit different pages simultaneously.*
- [ ] **P6.14** Subprojects & defined working sections. *AC: export/merge subproject.*
- [ ] **P6.15** Comments + PDF comment import. *AC: PDF annotation appears as comment.*
- [ ] **P6.16** Project compress/cleanup/verification/compare. *AC: compare shows property diffs.*
- [ ] **P6.17** Plugin API (stable Rust trait + dynamic loading or WASM plugins). *AC: sample plugin adds a menu item.*

## Phase 7: Extended disciplines (§15, §22, §25–§28)

Spec: 2D panel layout in [GED](spec/04-graphical-editor.md) · [FLU](spec/20-singleline-fluid.md) · topology in [CAB](spec/08-cables-topology-harness.md) · [PRE](spec/24-preplanning-pid.md) · change of standard in [TRN](spec/16-translation-standards.md) · release-note gap fills [NEWS](spec/90-news-overviews.md)

Detailed tasks with their requirements: [`plan/phase-7.md`](plan/phase-7.md); the ADRs it calls for are listed there. The items below are the original outline.


- [ ] **P7.1** 2D panel layout: mounting panel, rails, ducts, place parts by dimensions, legends. *AC: place devices from navigator; enclosure legend generated.*
- [ ] **P7.2** Single-line representation & bundles. *AC: single-line feeder with 3-phase definition.*
- [ ] **P7.3** Fluid power: DIN ISO 1219 symbols, fluid connections, fluid DT numbering, pipe/hose lists. *AC: hydraulic circuit with valve cross-references.*
- [ ] **P7.4** Topology routing paths & automatic cable routing with lengths. *AC: cable length computed via path network.*
- [ ] **P7.5** Pre-planning navigator: segments, planning objects, PCT loops, templates, detail generation. *AC: generate schematic from planning object via macro.*
- [ ] **P7.6** P&ID pages: pipings, containers, PCT loops. *AC: P&ID with pipe classes.*
- [ ] **P7.7** Change of standard (symbol allocation, frame/form swap). *AC: IEC project converted to NFPA symbols.*
- [ ] **P7.8** Operational sequence / GRAFCET pages. *AC: GRAFCET step/transition diagram.*
- [ ] **P7.9** Wire harness definitions & export. *AC: harness data export.*
- [ ] **P7.10** Rights management (users, groups, permissions). *AC: read-only user cannot edit.*

## Phase 8: 3D panel building (§29, §30)

Spec: [P3D](spec/21-panel-3d-modelviews.md) · [RTE](spec/22-panel-routing-wiring.md) · [MFG](spec/23-panel-manufacturing.md) · outline editor in [MD](spec/13-master-data-forms.md)

Detailed tasks with their requirements: [`plan/phase-8.md`](plan/phase-8.md); the ADRs it calls for are listed there. The items below are the original outline.


- [ ] **P8.1** 3D viewport (wgpu), camera, navigation cube. *AC: orbit/pan/zoom a box.*
- [ ] **P8.2** STEP import of part models (via OpenCascade bindings or `truck`). *AC: vendor STEP renders.*
- [ ] **P8.3** Layout spaces, enclosures, mounting panels, rails, ducts in 3D. *AC: place rail on panel with snapping.*
- [ ] **P8.4** Device placement with base points, mounting surfaces, collision check. *AC: collision reported.*
- [ ] **P8.5** 3D macros & mounting lists. *AC: place a 3D macro.*
- [ ] **P8.6** Model views (2D projections onto pages, auto-dimension, legends). *AC: front view generated on page.*
- [ ] **P8.7** 3D wire routing: routing paths, auto network, route connections, lengths, fill capacity. *AC: all wires routed with lengths in wire list.*
- [ ] **P8.8** Drilling patterns, outlines, 2D drilling views, NC/DXF export. *AC: DXF cut-out drawing.*
- [ ] **P8.9** Wire fabrication data export. *AC: CSV per wire with lengths and end treatments.*
- [ ] **P8.10** Copper busbars (bent rails, unfolds). *AC: unfold exported as DXF.*
- [ ] **P8.11** Thermal (power dissipation) & weight calculation. *AC: total dissipation per enclosure.*
- [ ] **P8.12** 3D export (STEP/IFC/glTF). *AC: export opens in a third-party viewer.*

## Phase 9: Ecosystem [later]

Spec: [CLD](spec/s1-cloud-services.md) (web viewer, parts portal, cloud workspace, data management) · ECLASS in [PART](spec/14-parts-rights.md) · PLC exchange in [PLC](spec/19-plc.md)

Detailed tasks with their requirements: [`plan/phase-9.md`](plan/phase-9.md); the ADRs it calls for are listed there. The items below are the original outline.


- [ ] **P9.1** WASM web viewer (read-only project viewer). 
- [ ] **P9.2** Open parts library format + public repository/sync.
- [ ] **P9.3** ECLASS import mapping.
- [ ] **P9.4** PLC configuration exchange (AutomationML and vendor formats, GSDML/EDS device descriptions).
- [ ] **P9.5** Importers for other E-CAD formats (where legally and technically feasible).
- [ ] **P9.6** Engineering configurator (rules → auto-generated projects).

## Phase 10: Harness design module [later] (spec: HLIB, HPRT, HPRJ, HWS, HDOC)

Separate 3D wire-harness / cable-assembly design workspace sharing Seized Schematic's core data.

Detailed tasks with their requirements: [`plan/phase-10.md`](plan/phase-10.md); the ADRs it calls for are listed there. The items below are the original outline.

- [ ] **P10.1** Component library and part definitions (connectors, wires, cables, accessories, 2D/3D representations). *Spec: [HLIB](spec/h1-harness-library-mgmt.md), [HPRT](spec/h2-harness-part-view.md). AC: create a connector with cavities and import it from a file.*
- [ ] **P10.2** Harness projects, variants, revisions, schematic-to-harness data exchange. *Spec: [HPRJ](spec/h3-harness-studio-projects.md). AC: create a harness project from a Seized Schematic schematic.*
- [ ] **P10.3** 3D harness workspace: place components, route wires/bundles, coverings, lengths. *Spec: [HWS](spec/h4-harness-workspace.md). AC: route a bundle and get wire lengths.*
- [ ] **P10.4** Formboard / cable drawings and harness reports. *Spec: [HDOC](spec/h5-harness-nailboard-reports.md). AC: 1:1 formboard drawing and wire list export.*

## Phase 11: Configurator [later] (spec: ECC, ECM, ECT, ECF, ECU, ECS, ECA)

Rule/formula-driven product models that generate complete Seized Schematic projects.

Detailed tasks with their requirements: [`plan/phase-11.md`](plan/phase-11.md); the ADRs it calls for are listed there. The items below are the original outline.

- [ ] **P11.1** Configurator model: modules, variables, typicals, product structure. *Spec: [ECC](spec/e1-config-concepts-workbench.md), [ECM](spec/e2-config-modules.md). AC: model with 2 options.*
- [ ] **P11.2** Formula language, regex, text generator, imports/transformations (XML/Excel/CSV). *Spec: [ECF](spec/e4-config-formula-import.md). AC: formula test suite passes.*
- [ ] **P11.3** Form UI designer and command set. *Spec: [ECU](spec/e5-config-formui-commands.md). AC: configuration form drives generation.*
- [ ] **P11.4** Scripting API and job definitions / job server. *Spec: [ECS](spec/e6-config-scripting-jobs.md). AC: headless job generates a project.*
- [ ] **P11.5** Administration, preferences, runtime options, backup. *Spec: [ECA](spec/e7-config-admin.md). AC: admin settings persisted.*
- [ ] **P11.6** Work through the worked examples as acceptance scenarios. *Spec: [ECT](spec/e3-config-tutorials.md). AC: example feeder project generated.*

## Phase 12: Services & specialized planning [later] (spec: CLD, BLD, SYS)

Detailed tasks for P12.1 and P12.2: [`plan/phase-12.md`](plan/phase-12.md). P12.3 and P12.4, parked on 2026-12-02, are
taken up by Phase 14 (2026-12-23).

- [ ] **P12.1** Building-automation planning and typicals-based generation. *Spec: [BLD-001…027](spec/s2-building-production.md).*
- [ ] **P12.2** Shop-floor production data (wiring/assembly guidance). *Spec: [BLD-028…051](spec/s2-building-production.md).*
- [ ] **P12.3** Optional seat/rights governance server. *Spec: [SYS-018…034](spec/s3-licensing-sysreq.md).*
- [ ] **P12.4** Cloud workspace, data management/PDM, parts portal, mobile & web viewer. *Spec: [CLD](spec/s1-cloud-services.md).*

## Phase 13: AI agents and the MCP server [ext] (spec: MCP)

An agent builds live in the open project: it reads the project as typed data, changes it through the same unit of
work as the user, looks at the result, checks it, and hands it over for review, while the user watches and works in
the same window. Task plan: [`plan/phase-13.md`](plan/phase-13.md). Phase 12 is not a prerequisite; the phase can start
once Phase 11's scripting and job server are in.

- [ ] **P13.1** The server, the live session and safety: MCP inside the application over loopback HTTP and stdio, requests applied between frames as labelled undo steps, permission profiles, confirmations and the audit log. *Spec: [MCP-001, MCP-002, MCP-010](spec/s5-agent-mcp.md). AC: an agent's edit appears in the open page, is one undo step named after it, and is in the audit log; a read-only agent's edit is refused.*
- [ ] **P13.2** Reading, editing, seeing and checking: every scripting action as a tool, typed model resources and queries, model-aware editing with atomic batches and dry runs, checkpoints and review, rendered images with identifier overlays, checks and explanations. *Spec: [MCP-003…007, MCP-011](spec/s5-agent-mcp.md). AC: an agent places a circuit from a rendered page's identifiers, the check finds nothing, the user accepts it in review.*
- [ ] **P13.3** Configurator, live context and guidance: configurator and generation tools, subscriptions and the user's selection as context, prompts and guidance resources, long operations with progress. *Spec: [MCP-008, MCP-009, MCP-012](spec/s5-agent-mcp.md). AC: an agent configures a feeder and generates its schematic; asked about "this", it reads the user's selection.*
- [ ] **P13.4** Several agents, headless use and conformance. *Spec: [MCP-013, MCP-014](spec/s5-agent-mcp.md). AC: a recorded agent session replays headless in CI to its golden project.*

## Phase 14: Finishing: gaps, services and release

Everything between the state of 2026-12-23 and version 1.0, as portions one agent each can take. Finished means that every
requirement counted on the product page is delivered and a release exists. Task plan with the briefs, the order and the
open decisions: [`plan/phase-14.md`](plan/phase-14.md).

- [ ] **P14.1** Honest numbers: every known gap checked against the code and counted. *AC: a requirement with a missing part no longer counts as delivered.*
- [ ] **P14.2** The gaps of the schematic, 3D, harness, configurator and production areas closed. *AC: KNOWN-GAPS holds only decided deviations with their reasons.*
- [ ] **P14.3** Remote control, the cloud platform and the seat server. *AC: the acceptance lines of API-017, API-018, CLD and SYS-018 to SYS-034 pass as tests.*
- [ ] **P14.4** Installers, manual, sample content and the 1.0 release. *AC: a new user installs it on a clean system and builds a cabinet by following the manual.*
