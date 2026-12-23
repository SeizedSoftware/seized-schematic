<h1 align="center">Seized Schematic</h1>

<p align="center">
  <b>Open-source electrical engineering CAD (E-CAD), written in Rust.</b> Case #001 of the Seized family.<br>
  Schematics with device tags, symbol libraries, page structures and 2D drawing, in a native desktop app.
</p>

<p align="center">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-1.99-orange?logo=rust">
  <img alt="UI: egui" src="https://img.shields.io/badge/UI-egui%20%2F%20eframe-6c5ce7">
  <img alt="Status: pre-alpha" src="https://img.shields.io/badge/status-pre--alpha-red">
  <img alt="Requirements delivered" src="https://img.shields.io/badge/requirements-1572%20of%202583%20delivered-blue">
</p>

<p align="center">
  <img src="docs/images/schematic-editor.png" alt="Seized Schematic main window: page navigator, schematic page with placed symbols and the property panel" width="900">
</p>

## What is Seized Schematic?

Seized Schematic is a desktop application for designing electrical control systems: schematic pages organised by
plant and location, symbols placed as devices with IEC 81346-style device tags (`=A1+CP1-K1`), automatic
connections, cross-references, terminals, cables, PLC I/O, parts lists and generated reports. Its
workflow and vocabulary are meant to feel familiar to users of established E-CAD tools, while the project
itself is fully open: plain Rust, a SQLite project database and a written specification of everything it
aims to do.

**Part of the Seized family.** SeizedSoftware's products are named "Seized <Name>", one repository each, and
filed as numbered cases on [seizedsoftware.com](https://seizedsoftware.com). **Case #001 is Seized Schematic**, the
E-CAD application described here. **Seized Draft**, a general 2D CAD application built on the same drawing editor
without the schematic layer, follows later; when it starts, the shared `seized-*` crates move to a repository of their
own that both products build on ([ADR-0033](docs/adr/0033-product-family-and-repository.md),
[ADR-0036](docs/adr/0036-seized-family.md)). For now all work goes into Seized Schematic.

**Goals.** A complete engineering suite built in small, tested steps: electrical schematics and their logic
(connections, potentials, numbering, terminals, PLC), parts management and reports, fluid power, 2D panel layout,
3D panel building, wire harnesses and rule-based configuration. Each step is driven by the functional
specification in [`docs/spec/`](docs/spec/README.md): 2,583 numbered requirements, each with *Shall*,
*Details* and *Acceptance* criteria that become tests.

**Current state (December 2026): pre-alpha.** The tasks of phases 0 to 13 are done except JT exchange, which is
blocked until there are files to test it against. Every area except the cloud platform and the seat server works, but
many requirements still miss a part: the numbers below count those as partially delivered, and
[`docs/spec/KNOWN-GAPS.md`](docs/spec/KNOWN-GAPS.md) names what is missing. Phase 14
([plan](docs/plan/phase-14.md)) closes these gaps and adds what is not started: the property model's verification,
the user manual, sample content, installers, the cloud platform and the seat server. There is no release and no
installer yet; run it from source. Not ready for production work.

## Screenshots

All screenshots are taken from the running app (Linux, 1400×900).

<table>
  <tr>
    <td width="50%"><img src="docs/images/insert-center.png" alt="Insert center with symbol tiles"></td>
    <td width="50%"><img src="docs/images/component-properties.png" alt="Component properties dialog of a coil"></td>
  </tr>
  <tr>
    <td><b>Insert center</b> (Insert key): browse symbol libraries as tiles with previews, favourites and a details table; double-click a tile to place the symbol.</td>
    <td><b>Component properties</b>, opened by every placement: displayed and full device tag, connection point designations, function text, symbol data, placed properties and format.</td>
  </tr>
  <tr>
    <td><img src="docs/images/device-navigator.png" alt="Device navigator listing devices by device tag"></td>
    <td><img src="docs/images/graphical-editor.png" alt="Graphical editor with circles, dimensions, texts and a QR code"></td>
  </tr>
  <tr>
    <td><b>Device navigator</b>: devices by structure and device tag; the coil and the NO contact tagged <code>-K1</code> form one device.</td>
    <td><b>2D graphical editor</b>: shapes, linear and radius dimensions, texts and a QR code in the page's plot frame; the selected circle's geometry in the property panel.</td>
  </tr>
  <tr>
    <td><img src="docs/images/layer-management.png" alt="Layer management panel"></td>
    <td><img src="docs/images/pdf-export.png" alt="Export PDF dialog"></td>
  </tr>
  <tr>
    <td><b>Layer management</b>: standard and user layers with line type, thickness, colour and text settings, import and export.</td>
    <td><b>PDF export</b>: vector pages with searchable text, bookmarks by structure or page type, PDF/A-1b, page filters and saved schemes.</td>
  </tr>
</table>

## Progress

Every requirement of the spec is assigned, in the phase plans under [`docs/plan/`](docs/plan/), to the task
that delivers it or to the later phase that owns it. `tools/progress.py` reads those plans and counts a
requirement as **delivered** only when a finished task owns it and no part of it is still open; when a task
delivered only part of it and the rest is assigned to an open task or a later phase, it counts as
**partially delivered**, whether one detail is missing or most of it. Status as of 2026-12-23 (updated at milestones):

<!-- progress:start -->
`████████████░░░░░░░░` **60.9 %** delivered  
`██████████████████░░` **91.7 %** delivered or partially delivered

| Requirements in the spec | Count | Share |
|---|---:|---:|
| Delivered | 1572 | 60.9 % |
| Partially delivered | 796 | 30.8 % |
| Not started | 215 | 8.3 % |
| **Total** | **2583** | |

| By spec tag | Delivered | Partial | Total |
|---|---:|---:|---:|
| `[core]` (needed for a usable v1) | 1009 | 147 | 1231 |
| `[ext]` (extension modules) | 340 | 443 | 849 |
| `[later]` (optional, integration) | 223 | 206 | 503 |

| Phase | | Tasks done | |
|---:|---|---:|---|
| 0 | Application shell | 14 / 14 | `██████████` |
| 1 | Core model, persistence, undo | 29 / 29 | `██████████` |
| 2 | 2D graphical editor | 28 / 28 | `██████████` |
| 3 | Symbols, functions, devices | 23 / 23 | `██████████` |
| 4 | Electrical logic | 29 / 29 | `██████████` |
| 5 | Parts, reports, checks | 35 / 35 | `██████████` |
| 6 | Productivity | 39 / 39 | `██████████` |
| 7 | Extended disciplines | 43 / 43 | `██████████` |
| 8 | 3D panel building | 29 / 29 | `██████████` |
| 9 | Ecosystem | 14 / 15 | `█████████░` |
| 10 | Harness design module | 83 / 83 | `██████████` |
| 11 | Configurator | 63 / 63 | `██████████` |
| 12 | Services & specialized planning | 20 / 20 | `██████████` |
| 13 | AI agents and the MCP server | 14 / 14 | `██████████` |
| 14 | Finishing: gaps, services and release | 5 / 36 | `█░░░░░░░░░` |
<!-- progress:end -->

<details>
<summary>Progress by spec area</summary>

<!-- areas:start -->
| Area | Prefix | Delivered | Partial | Total |
|---|---|---:|---:|---:|
| User Interface, Workspaces and Settings | `UI` | 48 | 3 | 55 |
| Projects and Project Management | `PRJ` | 57 | 24 | 81 |
| Pages, Page Navigator, DXF/DWG, PDF, Image Export and Printing | `PAGE` | 53 | 3 | 56 |
| Graphical Editor, Dimensions, 2D Panel Layout and Sequence Diagrams | `GED` | 72 | 18 | 90 |
| Insert Center, Symbols, Devices, Change Protection and DT Syntax Check | `DEV` | 63 | 3 | 66 |
| Cross-references, Boxes, Find/Replace, Block and Table Editing, Properties, Global Editing | `EDT` | 56 | 7 | 63 |
| Connection Symbols, Connections, Nets, Potentials and Signals | `CON` | 37 | 14 | 51 |
| Cables, Topology Routing Paths and Wire Harnesses | `CAB` | 41 | 22 | 63 |
| Macros, Placeholder Objects and Project Options | `MAC` | 26 | 5 | 31 |
| Numbering of Connections and Devices | `NUM` | 42 | 0 | 42 |
| Functions, Device Navigator, Devices, Part Selection and Spare Items | `FUN` | 49 | 6 | 55 |
| Structure Identifiers, Layers, Bills of Materials and Revision Control | `PDAT` | 51 | 5 | 56 |
| Master Data, Symbol Editor, Forms, Plot Frames and Outline Editor | `MD` | 54 | 5 | 59 |
| Parts Management, ECLASS Import and Rights Management | `PART` | 30 | 13 | 43 |
| Check Runs, Message Management, Reports and Manufacturing/Labeling Export | `RPT` | 45 | 0 | 45 |
| Dictionaries, Translation and Change of Standard | `TRN` | 27 | 11 | 38 |
| Automated Processing, Command Line, Scripts and Actions Catalog | `AUTO` | 50 | 6 | 56 |
| Terminals and Plugs | `TRM` | 44 | 1 | 45 |
| PLC Data, PLC Schematic Generation and Address Formats | `PLC` | 51 | 12 | 63 |
| Single-line Representation, Fluid Power and Hose Configurator | `FLU` | 14 | 35 | 49 |
| 3D Mounting Layout, Model Views and Viewer Mode | `P3D` | 9 | 50 | 59 |
| 3D Wire Routing and Wire Fabrication Data | `RTE` | 6 | 35 | 41 |
| Enclosure Machining, Copper Busbars, Drilling Patterns, Thermal Design, Weight, Design Space and Pipings | `MFG` | 16 | 29 | 47 |
| Pre-planning, P&ID Diagrams and Connection Pre-planning | `PRE` | 8 | 52 | 60 |
| Function Definition Taxonomy, Report Form Elements and Parts Exchange Format | `FDEF` | 99 | 4 | 103 |
| Additions and Refinements | `NEWS` | 16 | 15 | 32 |
| Configurator: Concepts, Workbench and Job Server Overview | `ECC` | 32 | 15 | 47 |
| Configurator: Modules (Basic, Text, Schematic, 3D) | `ECM` | 22 | 43 | 65 |
| Configurator: Worked Examples and Tutorials | `ECT` | 33 | 5 | 38 |
| Configurator: Formula Language, Regular Expressions, Text Generator and Data Imports/Transformations | `ECF` | 51 | 2 | 53 |
| Configurator: Form UI Designer and Commands | `ECU` | 73 | 15 | 88 |
| Configurator: Scripting Reference and Job Definitions | `ECS` | 49 | 0 | 49 |
| Configurator: Administration, Installation, Preferences, Model Variables, Runtime Options and Backup | `ECA` | 42 | 23 | 70 |
| Harness Design: Component Library Management, Library Views, 2D/3D Library Environments and Library Settings | `HLIB` | 26 | 46 | 76 |
| Harness Design: Component Definition (Part View) | `HPRT` | 25 | 22 | 47 |
| Harness Design: Projects, Variants, Revisions, Rapid Prototyping and Cable-Assembly Specifics | `HPRJ` | 26 | 71 | 97 |
| Harness Design: 3D Harness Workspace | `HWS` | 8 | 44 | 53 |
| Harness Design: Formboard / Cable Drawings, Reports and Settings | `HDOC` | 14 | 61 | 75 |
| Cloud Services: Cloud Platform, Data Management, Parts Catalog Portal, Cloud Storage, Mobile and Web Viewer | `CLD` | 24 | 23 | 82 |
| Building Automation Planning and Shop-floor Production Data | `BLD` | 19 | 32 | 51 |
| Licensing, License Server and System Requirements | `SYS` | 9 | 0 | 34 |
| Extension API, Add-ins, Scripting and Remote Automation | `API` | 53 | 4 | 59 |
| AI Agent Integration: the MCP Server | `MCP` | 2 | 12 | 14 |
<!-- areas:end -->

</details>

Regenerate these tables with `python3 tools/progress.py --readme` (which rewrites them here in place;
without the option it prints the summary, `--areas` adds the per-area table). `--site` prints the progress file that
[seizedsoftware.com](https://seizedsoftware.com) shows (its `data/progress/seized-schematic.toml`): the same numbers,
with the spec areas grouped into generic electrical-CAD capabilities (`CAPABILITIES` in the script) instead of their
titles. What is open and where work resumes is in [`docs/PROGRESS.md`](docs/PROGRESS.md).

## What works today

- **Application shell.** Ribbon or classic menu bar from one customizable layout, quick access toolbar, a
  *Find command* box that runs any action, dockable panels, flyouts and named workspaces, customizable
  shortcuts, layered settings (company, workstation, user, project) with named schemes, session restore, and an
  English and German UI.
- **Projects.** A project is a `.ssch` file plus a SQLite database; every change is saved immediately and undo
  history survives a restart. Basic projects (templates), backup and restore, project management, synchronizing
  settings between projects, several projects open at once, and project groups.
- **Pages and structure.** Pages named by structure identifiers (`==`, `=`, `++`, `+`, `&`), a page navigator
  (tree and configurable list, filters, drag and drop) that stays fast with 20,000 pages, renumbering and
  renaming with preview, copying pages between projects, external document pages.
- **2D graphical editor.** Lines, polylines, polygons, rectangles, circles, arcs, ellipses and splines; grid,
  object snap and coordinate input; move, copy, rotate, mirror, scale, stretch, fillet and chamfer; groups and
  blocks; seven dimension types; texts with font slots, images, hyperlinks and QR codes; formats and layers;
  plot frames with column and row designations and path numbering.
- **Output and exchange.** PDF (vector, searchable, bookmarks, PDF/A-1b), image export (BMP, GIF, JPG, PNG,
  TIFF), printing through the system spooler with preview, and DXF import and export (DWG through the external
  ODA File Converter).
- **Symbols, functions and devices** (Phase 3, done). A library of 1,357 function definitions, symbols
  with eight variants, a starter library and a catalogue for IEC, NFPA, GOST, GB, fluid power and P&I, the symbol editor, the insert center, placing symbols as
  components with device tags and connection point designations, the component properties dialog, placed
  property texts with saved arrangements, device tag adoption, device and structure boxes, the device navigator,
  copy and swap of functions, find and replace with result lists and filters (T3.17), block editing of mixed
  selections and table editing with spreadsheet copy and paste (T3.18), block properties computed from
  formats made in the format editor, also as symbol formats and as the device navigator's tree format (T3.19),
  the project's own user-defined properties with lists, block properties and XML exchange (T3.20), change and
  device protection (T3.21), the device settings (T3.22), and symbols in groups and blocks with property values
  placed as hyperlinks (T3.23), and placed symbols exported to DXF/DWG as CAD blocks with their properties as
  renamable attributes (T3.24).
- **Connections (Phase 4).** Connection points facing each other autoconnect, with a live preview while
  placing and moving and quick snap onto connection lines; every edit updates the connections of its pages, with
  source and target by point logic, placement or device tag order (T4.1, ADR-0037). Out-of-date connections show
  as "#" and "*" in the status bar until updated; Shift regenerates every connection (T4.2). Angles, T-nodes,
  double junctions and jumpers from the delivered special library route connections in their target order, also
  drawn as points; break points cut lines, diagonal connections cross them, and multi-connect places a symbol
  under every stack in one drag (T4.3, ADR-0042). Connection definition points placed on lines give connections
  their data (designation with the next free one on Ctrl+N, colour from the project's colour table, cross-section and
  length with units, cable DT, function definition, representation type, line format) over the project defaults;
  exchanging source and target swaps the end-dependent data (T4.4, ADR-0043). The connections navigator lists every
  connection under both its devices or as a sortable list; unplaced connections are created there, left behind by
  deleting a definition point's placement and placed again onto lines (T4.5, ADR-0044). Interruption points of one
  name join connections across pages, as chains or stars, with cross-references to their partners (T4.6, ADR-0045).
  Potential definition and connection points name potentials and signals, which a project-wide update carries through
  connections, terminals, splicers and busbars to every connection; tracking highlights them (T4.7, ADR-0046). A path
  function text gives the components of its schematic path their function text (T4.8, ADR-0047). The placements of a
  device refer to each other with plot frame locations, pair cross-references included, and PDF exports link them
  (T4.9, ADR-0048); coils show their contacts as contact images (T4.10, ADR-0049).
  New and pasted devices are numbered by formats per device group (T4.11, ADR-0038); existing ones are renumbered
  in batches per identifier through an editable preview (T4.12, ADR-0050). Connections get definition points and
  designations through numbering schemes (T4.13, ADR-0051). Terminals form strips with areas, multi-level terminals
  and their own designations (T4.14, ADR-0039), joined by saddle, wire and switching jumpers (T4.15, ADR-0052), and distributed over several placements (T4.16, ADR-0053). A strips navigator lists them, and the Edit terminal strip
  table orders, sorts, jumpers and renames a strip's terminals (T4.17, ADR-0054); Number terminals designates them in
  a sequence with the spec's rules for PE, multiple, alphabetical and marked terminals (T4.18, ADR-0055). Plugs pair male and female pins by DT and
  designation, with their own navigator and Edit plug table (T4.19, ADR-0056). Cable definition lines and shields drawn across
  connections make them cable connections, with source and target by rule (T4.20, ADR-0057); cables are generated and numbered by schemes, with a cable
  navigator and Edit cable (T4.21, ADR-0058). PLC boxes and connection points model cards, CPUs, racks, channels and
  bus ports, cross-referenced and kept in step between schematic and overview pages (T4.22, ADR-0040); the PLC
  navigator shows them by DT, address, channel, rack or drive, re-uses unplaced points and moves I/O data
  (T4.23, ADR-0059). PLC addresses come from counter formats and schemes, on insertion or by the Address dialog,
  with symbolic addresses from the wired sensors and actuators (T4.24, ADR-0060); the assignment list edits,
  reassigns, imports and exports a CPU's addresses as text or XLSX (T4.25, ADR-0061). Properties (global) edit a
  function with all its representations, which can also be synchronised and corrected (T4.26, ADR-0062).
  Connections, definition points and interruption points work in the general tools. They have user-defined
  properties, protection, table editing and block properties. Every navigator has filters, list columns and the
  shared commands (T4.27). Cable DTs pass along rows of definition points, lines and shields show
  cross-references and arranged DTs, cables get formatted report properties, and PDF jumps frame their target
  (T4.29). Terminals, pins and devices can be numbered from their PLC points, and DTs generated from
  identifier subclasses (T4.28, ADR-0063).
  Planned in
  [`docs/plan/phase-4.md`](docs/plan/phase-4.md).
- **Icons.** Every command has an icon: Tabler Icons (MIT) plus own electrical icons in their style (ADR-0041).
- **Automation.** Every action runs from the command line, also without a window; `seized-schematic-cli` creates,
  inspects, exports and reorganizes projects headlessly.

- **Parts, reports and checks** (Phase 5). The central parts database and its editor, part and device selection,
  parts on terminals, plugs, cables and other objects; forms with their editor, plot frames, every report type,
  report templates, the bill of materials navigator, manufacturing and labeling export; the check-run engine with
  message management and online checks; master data management.
- **Productivity** (Phase 6). Macros with variants, macro projects, placeholder objects and value sets; project
  options; revision control and comparison; dictionary and translation; comments; the action registry, API,
  Rhai scripting, automated processing, multi-user editing and plugins.
- **Extended disciplines** (Phase 7). 2D panel layout, single-line diagrams and bundles, fluid power, topology and
  routing, harness definitions, nets, pre-planning and P&ID, change of standard, GRAFCET and rights management.
- **3D panel building** (Phase 8). Layout spaces with STEP part models, enclosures, rails and ducts, 3D wire
  routing and fabrication data, collision checks, model views, drilling and NC export, copper rails, thermal
  design, and STEP, VRML and IFC export.
- **Ecosystem** (Phase 9). PLC data exchange, ECLASS import, and the self-hostable server with project data
  management, cloud parts databases, the parts catalog portal and the web project viewer.
- **Harness design** (Phase 10). Component libraries, harness projects with variants and revisions, the 3D
  harness workspace, nailboard and cable drawings and harness reports.
- **Configurator** (Phase 11). Rule- and formula-driven models that generate Seized Schematic projects: the model
  store, components with inheritance and extension points, the formula and text generator languages, form UIs, data
  imports, schematic, PLC, macro and 3D generation, Rhai scripting, headless job runs, the job server and its
  administration.
- **Project generator and production guidance** (Phase 12). A library of typicals with macros, rules and
  configuration variables that generates projects, and production orders that guide the assembly of an enclosure
  step by step, with check mode and monitoring.
- **AI agents** (Phase 13). An MCP server in the running program: agents read, edit, check and generate in the open
  project under permissions, confirmation and review ([`docs/mcp.md`](docs/mcp.md)).

What is open, and where work resumes, is in [`docs/PROGRESS.md`](docs/PROGRESS.md). [`docs/FEATURES.md`](docs/FEATURES.md) maps every capability area of
the full suite.

## Build and run

Requires Rust; the exact toolchain (1.99.0) is pinned in [`rust-toolchain.toml`](rust-toolchain.toml) and
installed by `rustup` on first build.

```sh
cargo run -p seized-schematic                           # launch the desktop app
cargo run -p seized-schematic-cli -- new ./demo Demo    # create ./demo/Demo.ssch without a window
cargo run -p seized-schematic -- project.open /path:./demo/Demo.ssch
```

Canvas: the mouse wheel zooms around the cursor (or scrolls, by setting), the middle button pans, `Z` zooms to
a window, `Alt+3` shows the whole page. `Insert` opens the insert center.

### Command line

The desktop app takes general parameters, then at most one action with its parameters:

```sh
seized-schematic [/Auto] [/Quiet[:0|1|2]] [/Frame:0|1|2|3] [/Language:de_DE] [/User:name]
                 [/NoLoadWorkspace] [/UseLastOpenedProjects:0|1|2] [action /Param:value ...]

# Back up a project without a window and exit (exit code 1 on failure):
seized-schematic /Auto /Quiet project.backup /project:Plant.ssch /target:/backups/Plant.sschbak
```

Action names are those of *Find command* (for example `project.open /path:…`, `page.new /name:…`,
`settings.set /path:… /value:…`). `/project:<file>` opens a project first; without it, an action that needs a
project gets the most recently opened one. `seized-schematic --self-check` runs the environment check without a window.

`seized-schematic-cli` needs no window at all: `new`, `info` (properties and page list), `export-json` and
`reorganize` (also for projects that no longer open). See `seized-schematic-cli help`.

## Documentation

| Document | What it holds |
|---|---|
| [`docs/manual/`](docs/manual/en/README.md) | The user manual in English and German; the program shows it with F1 |
| [`docs/PROGRESS.md`](docs/PROGRESS.md) | Where the project stands, what is open, where to resume, working conventions |
| [`docs/FEATURES.md`](docs/FEATURES.md) | One-page map of every capability area of the full suite |
| [`docs/ROADMAP.md`](docs/ROADMAP.md) | Phases 0–14 with their roadmap items and acceptance criteria |
| [`docs/plan/`](docs/plan/) | Task plans for Phases 0–14, with the machine-checked requirement mapping |
| [`docs/spec/`](docs/spec/README.md) | The functional specification: 2,583 requirements, [index](docs/spec/INDEX.md), [known gaps](docs/spec/KNOWN-GAPS.md) |
| [`docs/adr/`](docs/adr/) | Architecture decision records (storage, properties, undo, graphics, symbols, device tags, …) |

## Project layout

| Path | Contents |
|---|---|
| `crates/seized-core` | Data model without UI: values and units, the property catalog, objects and commands with undo, pages, symbols, devices, connections, parts, reports, checks, macros, actions and scripting, 3D, harness and the configurator |
| `crates/seized-geom` | 2D geometry of page content (no UI, no storage) |
| `crates/seized-store` | Project files and locks, the SQLite project database, settings files, schemes, symbol library folders, and the parts, master data, dictionary, rights, harness library and configurator model stores |
| `crates/seized-io` | Output and exchange: PDF, images, QR codes, DXF/DWG, 3D formats, PLC and ECLASS exchange, machining files, configurator form UI documents |
| `crates/seized-server` | The self-hostable online services: HTTP JSON API, data management, parts catalog, web viewer |
| `crates/seized-cloud` | The client of `seized-server` for the desktop application and the command line |
| `crates/seized-schematic` | The egui/eframe desktop application (binary `seized-schematic`) |
| `crates/seized-schematic-cli` | Headless command-line tool (binary `seized-schematic-cli`) |
| `docs/` | Specification, roadmap, plans, progress report, ADRs, README images |
| `tools/` | `check_plan.py` (verifies a plan's requirement mapping), `progress.py` (progress numbers; `--readme` updates this file, `--site` prints seizedsoftware.com's progress file), `gen_props.py` (property catalog generator) |

## Contributing and tests

Each task names the requirements it delivers; their *Acceptance* lines become tests (unit tests for the model,
headless UI tests with `egui_kittest` for the editor). Before a change is done, all three must pass:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

When a task is ticked in a plan, check the plan mappings (the "Phase plans map every requirement" step of
[`.github/workflows/ci.yml`](.github/workflows/ci.yml) has the command for every plan) and refresh the numbers above:

```sh
python3 tools/progress.py --readme
```

## License

Seized Schematic is free software under the GNU Affero General Public License, version 3 or (at your option) any
later version: see [`LICENSE`](LICENSE). Whoever offers a changed version over a network has to offer its source too.

The command icons are [Tabler Icons](https://tabler.io/icons) under the
[MIT licence](crates/seized-schematic/icons/LICENSE-tabler.txt), and own drawings in their style.
