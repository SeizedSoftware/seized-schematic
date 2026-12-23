# Seized Schematic: Progress Report

*Status as of 2026-12-23. Read this first when you pick the project up again.*

This file says where the project stands, what is open and where to resume. It holds no counts: the numbers
(requirements delivered, tasks done per phase, tests, decisions) are measured from the plans and the code by
`python3 tools/progress.py` and kept in the README's progress block, so they cannot drift here. What a task built in
detail is in its plan row (the requirements it delivers, its acceptance criterion) and in the ADRs it names; what
changed and why is in the pull requests and the git history.

## Where things stand

| Phase | Plan | State |
|---:|---|---|
| 0–1 | [`plan/phase-0-1.md`](plan/phase-0-1.md) | Done |
| 2 | [`plan/phase-2.md`](plan/phase-2.md) | Done |
| 3 | [`plan/phase-3.md`](plan/phase-3.md) | Done (T3.10 moved to Phase 5) |
| 4 | [`plan/phase-4.md`](plan/phase-4.md) | Done |
| 5 | [`plan/phase-5.md`](plan/phase-5.md) | Done |
| 6 | [`plan/phase-6.md`](plan/phase-6.md) | Done |
| 7 | [`plan/phase-7.md`](plan/phase-7.md) | Done |
| 8 | [`plan/phase-8.md`](plan/phase-8.md) | Done |
| 9 | [`plan/phase-9.md`](plan/phase-9.md) | Done except **T9.7** (JT exchange, blocked by ADR-0145) |
| 10 | [`plan/phase-10.md`](plan/phase-10.md) | Done |
| 11 | [`plan/phase-11.md`](plan/phase-11.md) | Done |
| 12 | [`plan/phase-12.md`](plan/phase-12.md) | **Done:** building automation and production guidance, T12.1–T12.20; the seat server and cloud platform moved to Phase 14 |
| 13 | [`plan/phase-13.md`](plan/phase-13.md) | Done |
| 14 | [`plan/phase-14.md`](plan/phase-14.md) | **In progress:** finishing, T14.1–T14.36; the plan's task table shows what is done |

Every requirement of the [specification](spec/README.md) is assigned to the task that delivers it or to the later
phase that owns it; `tools/check_plan.py` verifies each plan's mapping, and CI runs it for every plan.
[`spec/KNOWN-GAPS.md`](spec/KNOWN-GAPS.md) lists what the specification condenses or leaves uncertain, and the
formats written without a counterpart to test against.

## What the app can do

One paragraph per phase; the plan rows and ADRs hold the detail.

- **Application shell, projects and pages (Phases 0–1).** Ribbon or classic menu bar from one customizable
  layout, *Find command*, dockable panels, flyouts and workspaces, customizable shortcuts, layered settings
  (company, workstation, user, project) with schemes, session restore, English and German UI. Projects are a
  `.ssch` file plus a SQLite database, saved on every change with undo surviving a restart; basic projects,
  backup and restore, project management and synchronization, several open projects, project groups. Pages named
  by structure identifiers, a page navigator that stays fast with 20,000 pages (see Performance), renumbering,
  copying pages between projects, external document pages, the command line and `seized-schematic-cli`.
- **2D graphical editor and output (Phase 2).** Every drawing primitive with construction aids, grid, object snap
  and coordinate entry; the editing commands, groups, blocks, stacking, seven dimension types, formats and layers;
  texts with font slots, images, hyperlinks, QR codes and referenced files; plot frames with path designations.
  Output through one drawing for the editor and every format (ADR-0015): PDF (searchable, bookmarks, PDF/A-1b),
  image files, printing through the system spooler, DXF/DWG import and export (DWG through the ODA File Converter).
- **Symbols, functions and devices (Phase 3).** The function definition library, symbols with eight variants, the
  IEC starter library and the symbol editor; placing symbols as components with device tags, the component
  properties dialog, property texts and arrangements, DT adoption, device and structure boxes, the device
  navigator, copy and swap, find and replace, block and table editing, block properties, user-defined properties,
  change and device protection, symbols as CAD blocks.
- **Electrical logic (Phase 4).** Autoconnect and connections with source and target, connection symbols,
  definition points and connection data, unplaced connections and the connections navigator, interruption points,
  potentials and signals, path function texts, cross-references and contact images; device, connection and
  terminal numbering; terminals, strips, jumpers and distributed terminals; plugs and pins; cables and shields
  with automatic cables; the PLC model, navigator, addressing and assignment list; global editing.
- **Parts, reports and checks (Phase 5).** The central parts database (separate SQLite file) and its editor, part
  property groups, function templates, accessories and assemblies, parts exchange; part and device selection,
  device-oriented working, the device list, parts synchronization, parts on terminals, plugs, cables and other
  objects. Forms and the fill engine (ADR-0066), the form and plot frame editors, report pages and settings,
  every report type (overviews, device tag list, terminal, plug, cable, connection, PLC and potential reports),
  report templates, the BOM navigator with export and import, manufacturing and labeling export. The check-run
  engine (ADR-0070) with its rules, message management, online checks, and master data management.
- **Productivity (Phase 6).** Window, symbol and page macros with variants, the macro collection and navigator,
  part macros, macro projects and boxes, placeholder objects and value sets, PLC schematic generation; project
  options; revision control with reference projects, comparison and revision markers; the dictionary and project
  translation; comments; compress and clean-up, backup extras. The action registry (ADR-0092) with the settings,
  property, selection and data model API, Rhai scripting (ADR-0093), the command line, automated processing,
  multi-user editing (ADR-0095), the plugin API (ADR-0096), project verification, external editing and working
  sections.
- **Extended disciplines (Phase 7).** 2D panel layout with its navigator, checks, legends and panel wiring
  diagrams; single-line representation and bundles; fluid power with ISO 1219 device tags, fluid connections,
  conduits, piping and hose lines, the hose line configurator; topology, routing paths and lengths; wire harness
  and cable unit definitions; nets; pre-planning (segments, planning objects, PCT loops, graphical pre-planning,
  connection planning, detailed planning from planning objects); P&I diagrams with pipings; change of standard;
  operational sequence sheets and GRAFCET; rights management.
- **3D panel building (Phase 8).** The 3D viewport (wgpu) and layout spaces, part models from STEP, mounting
  surfaces, enclosures, panels, rails and ducts, placing devices with the 3D navigators; the routing path network,
  routed connections and lengths, the wiring manager and wire fabrication export; editing, collision checks and
  clearances, 3D macros and mounting lists; model views and their pages; routing aids and fill capacity, phase
  busbars, free routing; the outline editor, drilling patterns and machining (NC) export; copper rails with
  bending; thermal design and weight; STEP, VRML and IFC export.
- **Ecosystem (Phase 9).** PLC data exchange (export, import, drives and subdevices, by action and API), ECLASS
  BMEcat import; the self-hostable server `seized-server` and its client `seized-cloud` (ADR-0146) with project
  data management, cloud parts databases and master data, the cloud parts library and migration, the parts
  catalog portal, the web project viewer with markups and its 3D area.
- **Harness design (Phase 10).** The harness design module: component libraries and part definitions, harness
  projects with variants and revisions, the schematic-to-harness exchange, the 3D harness workspace (routing,
  coverings, cable trays, rapid prototyping parts), nailboard and cable drawings with templates and printing,
  harness reports and the wire list.
- **Configurator (Phase 11, T11.1–T11.63).** The model store (ADR-0172), the component model with
  inheritance and interfaces (ADR-0173), the formula core (ADR-0174), the workbench with its perspectives and
  component editor, schematic generation from discipline components (ADR-0175), configurator commands as actions
  (ADR-0176), the form UI core (ADR-0177), job definitions with headless runs (ADR-0178), the tutorial's feeder
  example end to end; libraries and their imports, architecture and mechatronic components, parameter definitions
  and types (ADR-0188), extension points and interfaces (ADR-0189), inserting and deleting (ADR-0190), views, the
  finder and notes; the searches (unused objects, failed formulas, formulas with replace, files, by type), model
  maintenance (convert names, repair references, renames carrying every reference along), relation analysis and the
  formula inspector, the hierarchical message log with retention, the project data check, the file-system name
  check and navigating to a configuration object by id; the model exchange file with the three import modes and
  conflict resolution, the shared common model (publish, fetch, discard) and site merging (ADR-0184);
  project-change files with update plug-ins; authorization with roles, rules and login; the formula language's
  basic types, expressions, collections, component methods and navigation, and the host functions (utility, system,
  parts, PLC addresses), Java-compatible regular expressions and natural sort; data sources (CSV, SQLite,
  PostgreSQL, SQL Server) with connection pools, images, image registers and extensions (ADR-0183); content assist
  in formula fields, the formula cache and the base command set; the text generator and text disciplines
  (ADR-0180); the IO generator, which addresses connection points and connects sensors and actuators by type, bus
  type and effective range (ADR-0185); PLC disciplines generating calls, declarations and instance data from
  function blocks (ADR-0193); the 3D module's structure, parameter types, mates and layout-space generation and
  export, with enclosures, enclosure parts, mounting panels, planes, locked areas, cut-outs, rails, ducts, busbar
  systems and devices (lined up on rails and busbars, on grids, on other parts, as 3D macros) placed into them
  (ADR-0186); the form UI schema (one catalogue table, the generated XSD, the full nesting check) and the XML
  editor with colouring, content assist, a design view and arrows from rendered elements to their source; pages
  with images, colours and lazy formulas, tabbed panes with generated tabs and onEnter, message, file selection and
  content-area pop-ups; labels with styles and links, text, password, check, toggle, combo and radio inputs with
  value lists and references, progress bars, fonts and colours; static tables with column groups and spans, and
  data tables with sorting, filters, selection, clipboard, selection receivers and a layout kept per user; images
  with transformations, project trees with click events, loops, switches in data-table columns, instantiation on
  placeholders with the selection dialog, and embedded pages with delete and move buttons; navigation with `open`
  (links, buttons, double-click labels, modal dialogs with their commands) and `link`, Alt mnemonics, web pages
  and mail drafts through the system, and text and page tooltips; key, content and number-range validators, error
  decorators, starting on a form page (alone in the form UI perspective), and form buttons importing libraries and
  updating extension points (ADR-0177); the command catalogue in a browser with every command's signature, and the
  file and library commands (copy, zip, remove libraries with what their extension points inserted, open a page by
  `#Page:`, open a project file, save for an object, run a script file) (ADR-0176); script and native methods on
  classes and commands, run from sequence actions, forms and instantiation with `this`, `self` and `obj`, a unit of
  work of their own and the message collector, edited in the method editor's code editor, and reading the model
  from scripts (parameters, `evaluate`, `perform`, navigation getters, placeholder content, literal formulas, the
  project environment) (ADR-0181); changing the model from scripts: deleting placeholder-placed components, the
  eight `instantiate` overloads with typed failures and instantiation contexts, `CopyHelper::copy`,
  `MoveHelper::move`, and reordering and sorting a placeholder's components, whose order is now stored
  (`config_placement`, ADR-0181 amendment); native methods in WebAssembly plug-ins registered in the manifest and
  checked against the model at load and at model open, the plug-in SDK (`plugins/sdk`) with its native test
  harness for debugging, the drop-in folder, and the conformance checklist `seized-schematic-cli plugin check`; the
  job server (ADR-0199): the queue in `seized-server` with priorities, worker and global mutexes, unique job names and
  the clean-up of old results, workers (`seized-schematic-cli worker`) that register, pull jobs and run each on an
  engine of their own, the joint `job-server` process, and job definitions split into XInclude fragments; web
  service triggers, job requests by REST, URL and HTML form, the job API (status, head of queue, removal), callbacks,
  downloads, the full trigger variables, the `jobserver.*` commands and JSON written into map parameters; worker
  status and lost workers' jobs queued again, stopping jobs, queue moves, definition consistency markers, the job
  server's log and administration page, custom status pages, file triggers on the worker, the desktop's worker with
  its settings, and URL groups for the reverse proxy and the server's own `--expose`; job mails through the outbox
  and a relay command, the send-mail command, problem report archives with a mail draft to the support address, and
  the information portal; the startup file (ADR-0182) read before anything else with `%NAME%` expansion and batch
  invocations, its options overriding the settings (shown read-only), the formula nesting limit set by `-Xss` (a
  deep formula is refused, no longer a crash), the location in the title, the console log and the pause-calculation
  button; the model variables (`config_model_vars`, ADR-0182 amendment) as one catalogue with their editor, `.mdv`
  export and import and the positive-logic activation variable; the configurator's preference pages (ADR-0182
  amendment T11.60) with Restore defaults, exit confirmation, column fitting, validation colours, resource folders
  through the path rule, catalogue order, favourites, the inspector's depth, a log file sink and shortcut conflicts;
  deployment (ADR-0200): feature modules switched per installation, the folder layout with `-data` as the
  workspace, the configuration archive for update, reinstall and repair, the demo model and `docs/deployment.md`;
  the web configurator (ADR-0187): browser sessions on copies of a base model, form pages as HTML, the server
  variant set up by startup options, download links under an alias, the desktop's browser renderer, resource
  archives and the full backup cycle; the worked examples as acceptance scenarios (gripper, lamp page,
  generalization, power-supply build-up, the fifth job scenario) and the reference-solution comparison.
- **AI agents and the MCP server (Phase 13).** An MCP server inside the application (ADR-0194): Streamable HTTP
  with bearer tokens and an event stream, stdio attaching to the running instance or headless
  (`--mcp --headless`). Agents read the project as typed data (resources, `objects.query`, ADR-0201), edit it
  through the user's unit of work with one named undo step per call, batches over frames, argument checks, dry runs
  with object-level diffs and coded errors (ADR-0196, ADR-0202); every scripting action is a tool (ADR-0195).
  Permission profiles, confirmation in the window and the audit log (ADR-0197); checkpoints, diffs, reverts and the
  user's review of agents' steps (ADR-0203); pages rendered for agents with numbered devices (ADR-0198); checks and
  explanations (ADR-0204); the configurator (ADR-0205); subscriptions to the project, selection and view with the
  change feed (ADR-0206); prompts, guidance and long operations with progress (ADR-0207); several agents with their
  own checkpoints (ADR-0208); the conformance suite and recorded sessions (ADR-0209). `docs/mcp.md` is the guide.

## Open items

**Resume with [`plan/phase-14.md`](plan/phase-14.md)**: everything left until 1.0, cut into portions with their briefs, order
and open decisions. The items below are covered there (T14.35, T14.9, and T14.4, T14.5 and T14.30 to T14.32).

1. **JT exchange (T9.7).** Blocked by ADR-0145: no reference JT files and no reader to verify against. The JT
   paths refuse with a message naming the ADR.
2. **The entry into the 3D routing network.** The pilot cabinet (`app::ui_tests::pilot_cabinet`) is now built through
   the user interface throughout: parts created in parts management and chosen on the Parts tab, the enclosure laid
   out and wired in 3D, and the production order made from it. It shows that wires are too long: a connection enters
   the network at its nearest node (ADR-0121), and a duct has nodes only at its ends, its middle and its junctions, so
   two devices 10 mm apart get 613 mm of wire. Entering a duct opposite the connection point would need an ADR.
   With it: a device placed from the 3D mounting layout navigator does not use the connection point pattern of its
   part (P3D-035), because the pattern is looked up on the 3D item and the part reference stays on the schematic
   function; its wires leave from points derived from the terminal designations instead.
   ADR-0182, ADR-0191 to ADR-0193, ADR-0194 to ADR-0197, ADR-0198 to ADR-0213 are taken, and Phase 14
   reserves ADR-0214 to ADR-0321 per portion, so the next free ADR outside it is ADR-0322.
3. **Phase 12** ([`plan/phase-12.md`](plan/phase-12.md)): the rule-based project generator and production guidance
   (BLD) are planned as T12.1–T12.20. By the owner's decision (2026-12-02) the seat and rights server, the cloud
   workspace and the 98 requirements earlier plans handed to Phase 12 for proprietary or platform-specific systems
   (SQL Server, licensing, federated sign-in, installers, the SAP connector, remoting) were parked; since 2026-12-23
   Phase 14 plans them.

**Phase 12 is complete** for building automation and production guidance (T12.1–T12.20); what each requirement still
lacks is in [`spec/KNOWN-GAPS.md`](spec/KNOWN-GAPS.md). The seat server, the cloud platform and the other
requirements handed over by earlier phases are planned in Phase 14.

**Focus:** everything goes to the schematic application until the owner says otherwise. Parked: the split into
Seized Schematic and Seized Draft (ADR-0033).

## Code map

| Crate | Contents |
|---|---|
| `seized-core` | The model without UI: values and units, the property catalog, objects, commands and undo, pages, function definitions, symbols, devices, connections, terminals, cables, PLC, parts, forms and reports, checks, macros, revisions, translation, actions and scripting, panel layout, fluid, pre-planning, 3D, harness and the configurator (`config_*` modules) |
| `seized-geom` | 2D geometry of page content (no UI, no storage) |
| `seized-store` | Project files and locks, the SQLite project database, settings files, schemes, symbol library folders; the parts, master data, dictionary, rights, harness library and configurator model stores; the XML exchange files |
| `seized-io` | Output and exchange: the shared page drawing (ADR-0015), PDF, images, DXF/DWG, QR codes, 3D exchange, PLC and ECLASS exchange, machining and bending files, harness reports, configurator form UI documents |
| `seized-server` | The self-hostable online services (ADR-0146): HTTP JSON API, data management, parts catalog, web viewer |
| `seized-cloud` | The client of `seized-server` for the desktop application and the command line |
| `seized-schematic` | The egui/eframe desktop application |
| `seized-schematic-cli` | The headless command-line tool |

## Performance (PAGE-001)

Measured with 20,000 pages in 100 function designations, release build:

```sh
cargo test --release -p seized-core -- --ignored --nocapture perf_        # core operations
cargo test --release -p seized-schematic -- --ignored --nocapture perf_   # whole-window frame times
```

| | Before | Now |
|---|---|---|
| Frame, tree view | 150 ms | 0.4 ms |
| Frame, list view | 146 ms | 0.2 ms |
| Frame, all pages selected | 362–387 ms | 3.1–3.3 ms |
| Sort all pages (`PageIndex::build`) | 83 ms, every frame | 22–25 ms, once per edit |
| Rename + the frame after it | – | ~42 ms (index 22, navigator rows 11, rename 2.5) |
| Plan renumbering of all pages | O(rows × pages) | 28 ms |
| Delete all pages | O(pages × objects) | 4 ms |

How: pages sort by a key built once per page (`NaturalKey`/`PageKey`); `Document::revision()` changes on every
mutation; `AppState::page_index()` and the navigator's rows are cached per revision; the navigator draws with
`ScrollArea::show_rows`; the selection is an `IndexSet`.

Remaining cost is the ~42 ms frame after an edit. Measured options, not done:
- The sort spends its time in key comparisons (callgrind: ~400 instructions each). Ranking each column's
  distinct values and sorting integer tuples was only ~30% faster (hashing 140k strings), so it was not kept.
- `PropertyBag::get` allocates a `String` per lookup (`(key.to_string(), slot)` map key). A per-key nested map
  showed no measurable gain in the sort; it may matter for the row rebuild (~200k lookups).
- Real fix if needed: update the page order incrementally for single-page edits instead of re-sorting.

**Measuring in a cloud container:** on the Firecracker VMs used by Claude Code on the web, glibc's AVX-512
`memcmp` is ~45x slower for zero-length compares, which inflates every string-heavy number (the sort read
155 ms instead of 83). Run perf tests there with
`GLIBC_TUNABLES=glibc.cpu.hwcaps=-AVX512F,-AVX512BW,-AVX512VL,-EVEX`; with it, the baseline matched the laptop.

## Working conventions

- Each task: read the requirements and the code, record architectural decisions as ADRs before the code that
  depends on them, write tests from the requirements' acceptance lines, implement core then app.
- Before a change is done: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`, and the plan checks (the "Phase plans map every requirement" step of
  [`.github/workflows/ci.yml`](../.github/workflows/ci.yml) has the command for every plan). Look at the change in
  the real app where it shows on screen (under xvfb; a fresh cloud container needs
  `apt-get install -y libxkbcommon-x11-0 mesa-vulkan-drivers libegl1 libgl1-mesa-dri` first, and after a real-app
  run delete `~/Documents/Seized Schematic Symbols`).
- Commit as `T<id>: …`, tick the plan with the remainders handed to later tasks or phases, then regenerate the
  README's numbers with `python3 tools/progress.py --readme` (the README's prose by hand). Update this file when a
  phase's state, an open item or the resume point changes.
- The website's progress page: `python3 tools/progress.py --site` prints
  `data/progress/seized-schematic.toml` for `SeizedSoftware/seizedsoftware.com`; replace that file whole at
  milestones (the site's decision 0004 has the rules).
- Use the Edit tool (or asserted script edits) for code changes; unasserted find-and-replace silently missed edits
  before.
- Internal failures go through `AppState::report_error`. Test guards fail if any are reported.
- Performance work: measure first (`perf_` tests), and keep a change only if the measurement improves.
- Tests never touch the real home or config folders. Use `AppState::with_env` with a temporary folder, and set
  `SEIZED_CONFIG_DIR` for smoke runs.
