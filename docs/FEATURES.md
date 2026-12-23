# Seized Schematic: Functional Requirements Map

This document lists everything Seized Schematic has to do to become a full electrical, fluid and
automation engineering (E-CAD) suite, in our own words and grouped by capability. It describes
*what* the software must do.

Relevant public standards: **IEC/EN 81346** (reference designation / structuring),
**DIN EN 61355** (document classification), **IEC 60617** (graphical symbols),
**DIN ISO 1219** (fluid power symbols and designations), **IEC 61131** (PLC),
**ISO 10628 / ISO 14617** (P&ID), **EN 61439** (switchgear thermal design), **ECLASS** (part classification).

**This file is the one-page overview.** The complete, implementable requirements (2,583 of them, with
field-level detail, rules and acceptance criteria) live in [`spec/`](spec/README.md). Each section below links to its
detailed spec. Adjacent products are specified too: harness design (`spec/h*`), configurator (`spec/e*`),
cloud services (`spec/s1`), building automation and shop floor (`spec/s2`), and the extension API (`spec/s4`).

Legend: **[core]** needed for a usable v1 · **[ext]** extension module · **[later]** optional / integration.

---

## 1. Application shell & user interface [core]  · [detailed spec →](spec/01-ui-settings.md)

- Main window with ribbon or menu bar, quick-access toolbar, status bar.
- "Backstage" file view: recent projects, new/open/close, settings, help, about.
- Dockable/undockable/floating panels ("navigators"), saved as named **workspaces**.
- Navigators show data as **tree** or **list**, with configurable columns, sorting, filters and
  quick-filter input. Drag and drop from navigators onto the canvas.
- **Property dialogs** with tabs, plus a compact docked **property overview** panel.
- **Schemes**: named, saveable, importable/exportable presets for nearly every configurable
  dialog (filters, export settings, numbering formats, report settings, and so on). Some are
  project-specific.
- Full keyboard operation, user-customizable shortcuts, ribbon and toolbar customization.
- Configurable table displays (column order, width, visibility) and user-defined property
  arrangements per object type.
- Multi-level **settings**: *User*, *Station* (machine), *Company*, *Project*. Includes
  import/export, reset to defaults, and permission-controlled access.
- Add-on / plugin registration (manual and automatic).
- Integrated help, plus a context-sensitive help key.
- UI language switchable independently of project languages.

## 2. Projects & project management [core]  · [detailed spec →](spec/02-projects.md)

- Project = self-contained database (pages, devices, connections, master-data copies, settings).
- Create a project from a **template** or a **basic project** (pre-configured skeleton with
  structure, master data and settings). Create and edit basic projects.
- Project types: schematic project, macro project, basic project, revision/reference project.
- Editing modes: normal, read-only, exclusive.
- Open, close, copy, rename, delete, **import/export** (archive/exchange format), **reorganize**
  (rebuild internal data), upgrade old project versions.
- **Project management database**: a searchable/filterable list of all projects across directories,
  showing project info and properties and reading customer data from external sources.
- **Project properties**: customer, plant, job number, dates, approver, and so on. These are reportable
  and used in plot frames.
- **Compress** (remove unused master data and orphaned data) and **clean up** (repair
  inconsistencies) a project.
- **Backup / restore / unpack** (single file archive, optionally with external documents),
  automatic backup scheduling.
- **Multi-user operation**: several users edit one project at once with object/page locking,
  conflict notification and a lock overview.
- **Subprojects**: export part of a project for separate editing and merge it back.
- **Defined working sections**: split a project into areas assigned to people, with separate
  completion and revisioning.
- **Comments / annotations**: insert, edit and place comments. Import comments from PDF mark-ups
  (redlining round-trip).
- **External editing**: export project data to spreadsheet (Excel/CSV), edit it externally, re-import
  the changed properties. Templates control which properties go out.
- **Project verification**: compare a project against an incoming/reference project
  (settings comparison, property comparison, check-run schemes).
- Synchronize project master data with system master data (both directions).

## 3. Project structure & identification [core]  · [detailed spec →](spec/12-project-data.md)

- Hierarchical **structure identifiers** (aspects): function/higher-level function `==`,
  installation site `+`, mounting location `+`, function assignment `=`, document type `&`,
  user-defined, and page name.
- Configurable **project structure** per page and per device (which identifier blocks are used,
  separators, prefixes). User-defined structures.
- **Structure identifier management**: create, edit, sort, describe, find/replace, check and delete
  identifiers. Multilingual descriptions.
- Page identification per DIN EN 61355 (document kind classes).
- Rules for copying data between projects with different structures.
- Tree representation in navigators configurable (structure-based grouping).

## 4. Pages [core]  · [detailed spec →](spec/03-pages-output.md)

- **Page types**: multi-line schematic, single-line schematic, overview, graphic,
  2D panel layout, fluid power schematic, P&ID / process engineering, pre-planning,
  topology, model view, title page / cover sheet, generated report pages (many kinds),
  external document (PDF, image, office file), and so on.
- **Page navigator**: tree/list of pages by structure, with filter and a graphical preview thumbnail.
- Create, delete, open, close, copy within and between projects, move, **renumber and rename**
  pages (also in bulk), change page structure.
- Page properties: name, description (multilingual), type, plot frame, scale, grid,
  format, creator, dates, plus user-defined properties.
- Page filter (restrict the navigator to a subset).
- **Export**: PDF (with hyperlinks for cross-references, bookmarks, layers, black-and-white/color, 3D PDF),
  image files (PNG/JPG/TIFF/BMP/…), DXF/DWG.
- **Import**: DXF/DWG pages, and insert DXF/DWG into existing pages.
- **Print**: pages, ranges, attached documents. Scale-to-fit, printer setup.

## 5. Graphical editor (2D CAD core) [core]  · [detailed spec →](spec/04-graphical-editor.md)

- Coordinate systems: graphic (mm/inch, free) and electrical (grid-based logic).
  Page scale, units, movable coordinate origin.
- Zoom (window, extents, page, previous, wheel), pan, smooth navigation.
- **Undo/redo** with history.
- Display aids: grid (configurable size per page type), **object snap** (endpoint, midpoint,
  center, intersection, perpendicular, tangent), **quick snap**, **orthogonal mode**,
  increment sizes, insertion-point display, show invisible elements, empty texts,
  property names, connection point designations, external targets.
- **Input box**: exact coordinate/length/angle entry while drawing.
- **Drawing primitives**: line, polyline, rectangle, circle, arc, ellipse, ellipse arc, spline,
  perpendicular and tangential lines, polygon, hatching/fill patterns.
- **Text**: single and multi-line, multilingual, fonts, alignment boxes with auto-fit, dock/undock,
  property texts (show object properties as text that the user can move).
- Images (raster), hyperlinks, **QR codes** (static or generated from properties).
- Edit operations: select (click, window, crossing, by type, select similar), cut/copy/paste,
  duplicate/array, delete, move, rotate, mirror/flip, scale, stretch, trim, extend,
  fillet/chamfer, group/ungroup, block/unblock, z-order, align, distribute evenly,
  format painter (transfer format), explode components into plain graphics.
- Line styles, line widths, colors, layers per element. Background images.
- **Dimensioning**: linear, aligned, continued, incremental, baseline, angular, radius, center-between-points.
  Associative updates.
- **Direct editing**: edit property texts in place on the canvas.
- **Path function texts**: texts in a schematic "path" (column) that apply to all devices in it.
- **Operational sequence sheets / functional diagrams / GRAFCET** (IEC 60848) diagrams.

## 6. Symbols & symbol libraries [core]  · [detailed spec →](spec/05-symbols-devices.md)

- Symbol libraries (IEC, NFPA/ANSI, GOST, fluid, P&ID, single-line, graphic, and so on).
- A symbol has graphics, **connection points** (with direction, designation and logic), property text
  placeholders, **variants** (usually 8: four rotations × mirrored), and a function definition.
- **Symbol editor**: create, edit, copy, scale, check symbols. Manage connection points.
  Create/edit/reorganize/document/close libraries. Import/export libraries and single symbols.
- Symbol macros (symbols built from macros).
- Place symbols, choose the variant (rotate/mirror), exchange a symbol (keep data, swap graphics),
  update symbols from the library, prevent re-placement.
- **Insert center**: a unified browser/search for symbols, macros, parts and device templates, with
  favorites, **tags**, tag management, import/export of favorites and tags.

## 7. Devices, functions & device tags (DT) [core]  · [detailed spec →](spec/11-functions-part-selection.md)

- **Data model**: a *device* is made up of *functions* (main function + auxiliary functions,
  for example coil + contacts). A function has a **function definition** (category / group / definition
  hierarchy, e.g. "Coil, 2 connection points") that sets the connection point logic and behavior.
- **Representation types**: the same function can appear multi-line, single-line, overview,
  panel layout, P&ID, pair cross-reference, topology, and so on. All are linked and synchronized.
- **Device tag (DT)** = full reference designation (structure identifiers + prefix letter code + counter
  + subcounter). Formatting, prefixes, sub-identifiers.
- **DT adoption**: auto-inherit the DT from the nearest neighbor/box/structure in a search direction.
- Connection point designations (for example A1/A2, 13/14) with adoption from part/function templates.
- Edit device properties via dialog, tables, navigators, and global edit across all representations.
- Assign **parts** to devices (one or more parts per function). Exchange devices.
- **Device navigator**: tree of all devices/functions, placed and unplaced. Create unplaced functions,
  generate functions from a numbering pattern, place by drag and drop, show placed graphics.
- **Device list**: table-based device planning before drawing.
- **Device boxes** (outline around several functions forming one device), with nesting and
  device connection points. Polyline boxes.
- **Structure boxes** (assign a structure identifier to everything inside them, with nesting).
- **Black boxes / graphical / external functions** (functions without logic, or outside the project scope).
- **Mechanical devices** and assignment of function data to components.
- **Change protection & device protection**: lock devices or properties against change. Manage
  unplaced auxiliary functions at the protected main function.
- **DT syntax check** against the configured standard.
- **Find & replace** across project data (texts, properties, DTs), with placeholders/wildcards,
  a result list, editing from results, and selection sync.
- **Block editing** (edit a property for many selected objects at once) and **editing in tables**
  (spreadsheet-like editing of objects, DT subdivision columns).
- **Block properties** (properties shared by a macro or group, shown at a block).
- **User-defined properties** (custom typed fields on any object, with supplementary fields,
  import/export of definitions).
- **Global editing mode**: changes apply to all representations of a function at once,
  also from report pages ("reverse engineering" from reports back into the schematic).
- **Synchronization / correction runs**: fix surplus main functions, convert auxiliary to main,
  sync distributed representations of functions and connections.
- **Spare items**: device definitions with function templates and reserve contacts,
  and copy/delete modes for unplaced functions.

## 8. Connections, potentials & nets [core]  · [detailed spec →](spec/07-connections.md)

- **Autoconnecting**: connections arise automatically when connection points line up
  horizontally or vertically. The **connection symbols** (corners, T-nodes, crossings,
  jumpers, interruptions) define the routing logic. Directional T-nodes / daisy chains.
- Connection symbols: corners, T-junctions (with target direction), crossings, jumpers,
  **interruption points** (with cross-references, the "continues on page X" arrow),
  busbars, splice points, line connectors, angle/break.
- Dynamic connection symbols and **automatic rerouting** of connections when symbols are moved.
- **Connection definition points** (CDP): place properties on a connection
  (cross-section, color, wire number, length, type).
- **Connection properties**: cross-section/gauge (mm² / AWG), color, length, wire type,
  end treatment, source/target. Unit systems.
- **Unplaced connections**, connection update/recalc (the connection data is derived from graphics).
- **Net-based connections**: nets with definable target order (daisy chain), net definition points.
- **Potentials & signals**: potential definition points (L1, L2, L3, N, PE, 24V, …), potential types,
  signal names. Highlight potentials/signals/nets across pages.
- Multi-discipline connection property tabs (electrical, hydraulics, pneumatics, cooling, lubrication,
  gas, process).

## 9. Cables & wire harnesses [core]  · [detailed spec →](spec/08-cables-topology-harness.md)

- **Cable definition lines** drawn across connections. Shields. Cable conductor assignment
  (manual or automatic from the part's conductor list).
- Automatic cable generation (between two device groups), delete auto-generated cables.
- Prefabricated cables, cables with different diameter units.
- Cable properties: type, length, colors/numbers per conductor, source/target calculation.
- Graphical display of cables and shields, property positioning.
- **Cable assignment diagrams** and cable reports. Sum up cable lengths.
- **Wire harnesses / cable units**: definitions, import/export of harness data.

## 10. Terminals & plugs [core]  · [detailed spec →](spec/18-terminals-plugs.md)

- **Terminal strips**: definition, terminals (main/auxiliary), multi-level terminals,
  distributed terminals, terminal accessories (end plates, covers, labels).
- **Terminal strip navigator / editor**: table-based create, generate, sort,
  move, renumber terminals. Define strip structure. Manual and saddle **jumpers**.
- Terminals with variable structure. PLC address on terminals.
- **Plugs**: plug definitions, pins (male/female), plug navigator, sort/edit pins, modular plugs.
- Terminal diagrams, terminal-strip overviews, plug diagrams (reports).

## 11. PLC [core]  · [detailed spec →](spec/19-plc.md)

- **PLC data model**: PLC box/card, PLC connection points (digital/analog in/out,
  bus ports, power supply), channels, subdevices, rack/slot structure.
- **Addressing**: address formats per manufacturer (configurable), automatic addressing,
  start addresses per card, symbolic addresses, reuse and return of addresses.
- **PLC navigator** with several views (by card, by address, by channel).
- **Assignment lists**: export/import/sync I/O lists with symbolic names.
- **PLC configuration exchange** with PLC programming tools (AutomationML-based format and vendor-specific
  formats), plus device description files (GSD/GSDML, EDS, …).
- Bus systems and network structures (bus ports, pluggable bus ports, network topology).
- **PLC schematic generation**: generate schematic pages from PLC data using macros.
- PLC cross-references and PLC overviews.

## 12. Cross-references [core]  · [detailed spec →](spec/06-schematic-editing.md)

- Automatic cross-references between related representations: main function ↔ auxiliary functions
  (contact images showing which contacts are used where), interruption points,
  pair cross-references, PLC cross-references, device-tag-list cross-references, panel-layout
  cross-references.
- **Contact images**: in path (beside the coil), at the position, or form-based (table).
  Configurable representations.
- Cross-reference format and display settings (page/column, separators). Manual cross-references.
  Optimizing the display.
- Cross-references become hyperlinks in PDF export.

## 13. Numbering [core]  · [detailed spec →](spec/10-numbering.md)

- **Online numbering of devices** (DTs assigned on insert): format per category,
  prefixes, handling for macros/copies (renumber or keep), exclusions.
- **Offline numbering** (renumber a range afterwards): format schemes, ranges,
  unplaced main functions, nested devices.
- **Connection (wire) numbering**: format groups (by potential, signal, connection point, page/column, and so on),
  net extensions, place numbering CDPs, designate, realign/format, delete.
- **Numbering with PLC data** (wire/device numbers derived from PLC addresses).
- Custom **connection point designations** and **identifier sets** (letter codes for DT prefixes,
  per IEC 81346-2 or custom).
- Page numbering and renaming.

## 14. Macros & templates [core]  · [detailed spec →](spec/09-macros-options.md)

- **Macros**: reusable chunks of schematic (window macros, symbol macros, page macros) with all
  data. Insert with renumbering and variable substitution.
- **Macro projects**: author macros in a project with **macro boxes**, then generate macro files in bulk.
- **Variants** (A–P) and representation types per macro. Exchange placed macro variants.
- **Placeholder objects**: parameter sets / **value sets** that fill properties when a macro
  is inserted (configurable macros).
- Protected groups in macros. Update placed macros from source.
- Generate macros from DXF/DWG.
- **Project options**: optional parts of a project that can be switched on or off
  (variant management), with option groups and sections.

## 15. 2D panel layout [core]  · [detailed spec →](spec/04-graphical-editor.md)

- Mounting panels, mounting rails, cable ducts (from parts with dimensions).
- Place devices on the panel from the schematic (navigator drag and drop) or without a schematic.
- Placement properties, locked areas, placement checking (collisions, missing placements).
- Enclosure legends (item lists on the layout), legend editing.
- Update part dimensions and main elements. Jump between schematic and layout.
- Generate connection (wiring) diagrams.

## 16. Parts (article) management & master data [core]  · [detailed spec →](spec/14-parts-rights.md)

- **Parts database**: parts with commercial data (manufacturer, order number, price, …),
  technical data, dimensions/graphics (macro reference, image, 3D model), connection point
  patterns, drilling patterns, accessories, **function templates** (which functions the part has),
  multilingual texts.
- Assemblies, modules, supplemental parts, accessory lists with main-part assignment and
  placement rules.
- Create, copy, compare, check, export/import (XML, CSV/Excel, ECLASS), manufacturer/supplier
  master data (person/company data).
- Multiple database sources (local file, SQL server, cloud). Tree view configuration.
- **Part selection** at devices: filters, preselection, store part reference data on the function,
  sync stored parts with the database, generate parts from schematic data, part definition points.
- **Master data management**: symbols, forms, plot frames, macros, function definition
  libraries, outlines. Data storage paths, finding missing master data, sync project ↔ system,
  preview images.
- **ECLASS import** with property mapping. **[ext]**

## 17. Forms, plot frames & reports [core]  · [detailed spec →](spec/15-checks-reports.md)

- **Plot frame editor**: title blocks with placeholder texts (project/page properties),
  column/row designations, special texts. Create/edit/copy/document plot frames.
- **Form editor**: templates for report pages (parts list, terminal diagram, cable overview,
  table of contents, and so on), with placeholders, next forms, dynamic forms (rows grow),
  conditional forms, reporting direction, dynamic graphics depending on properties or function
  definitions, special forms (connection diagram, cable assignment, terminal/plug diagrams),
  form functions (dynamic text boxes, alignment boxes), summarized parts lists.
- **Report types** (non-exhaustive): title page, table of contents, structure identifier overview,
  device tag list, parts list / BOM, summarized parts list, order list, terminal diagram,
  terminal strip overview, terminal connection diagram, plug diagram, plug overview, cable
  diagram, cable overview, cable assignment diagram, connection list, device connection
  diagram, PLC diagram, PLC overview, bus overview, potential overview, revision overview,
  enclosure legend, placeholder overview, symbol overview, form/plot frame documentation,
  pipe/hose lists, topology reports, and so on.
- Report generation from **report templates** (saved per project), manual placement as embedded
  reports, page sorting, report blocks, frozen report pages, automatic/manual update,
  reports from source projects, deviating forms per report.
- **Bill of materials** navigator: BOM groups, items from schematic and panel layout,
  add/renumber items, export/import BOM.
- **Manufacturing data export / labeling**: export any object list (devices, terminals, wires,
  cables, …) to text/CSV/Excel/XML in configurable formats with header, label and footer
  definitions, for label printers and wire-processing machines. External reports.

## 18. Check runs & message management [core]  · [detailed spec →](spec/15-checks-reports.md)

- Rule-based **check runs** (offline on demand, plus online while editing): hundreds of checks
  grouped by category (devices, connections, cables, terminals, PLC, parts, structure, fluid, …),
  each with a number, class (error, warning, note) and configurable severity in schemes.
- **Message management** navigator: list, filter, jump to the source, mark as done or ignored,
  show message markers on the canvas.
- Checks against part master data. System messages log.

## 19. Revision control [core]  · [detailed spec →](spec/12-project-data.md)

- Mark a project/page/working section as **complete** (write-protect), then create **revisions**
  with tracked changes.
- **Revision markers** (change clouds/bars, deletion markers) on pages, configurable display.
- Reference projects and **property comparison** between projects/revisions. Comparison settings.
- Revision overview reports. Alternative identification. Remove write protection.

## 20. Translation & multilingual [core]  · [detailed spec →](spec/16-translation-standards.md)

- Multilingual texts for every translatable property (keep any number of languages in parallel).
- **Dictionary**: keywords and segments, separator suggestions, import project/part texts.
- **Automatic translation** (whole words, sentences, segments) and **translation while typing**.
- Define source, translation and display languages. Translation fonts.
- Missing-word list export/import (send to translators). Remove a translation.
- Mark texts/properties/page types as translate or do-not-translate. AutoCorrect.

## 21. Layers [core]  · [detailed spec →](spec/12-project-data.md)

- Layer management: layers per element type, color/line style/visibility/print/lock.
- Find layers, import/export layer configuration. Layer selection dialog.

## 22. Change of standard [ext]  · [detailed spec →](spec/16-translation-standards.md)

- Convert a project from one standard to another: exchange symbol libraries
  (with allocation schemes), plot frames, forms, function definition libraries, rotate/flip
  pages, change project structure and device numbering.

## 23. Automation, scripting & API [core → ext]  · [detailed spec →](spec/17-automation-actions.md)

- **Actions**: every command is an addressable "action" with parameters, callable from the
  command line, scripts, the UI and other actions (export, print, check, generate reports,
  renumber, backup/restore, compress, translate, import/export, set/get property, …).
- **Command line**: run headless/batch with parameters (open a project, run actions, quit).
- **Automated processing**: schemes that chain actions and run them over one or many projects.
- **Scripts**: user scripts that call actions, read and write settings, register new actions
  and menu entries. Load/unload/execute.
- **Public API** (plugin SDK) for third-party add-ons.
- *Seized Schematic choice:* embed a scripting language (Rhai / Lua / Python via PyO3) plus a stable
  Rust plugin API.

## 24. Rights management [ext]  · [detailed spec →](spec/14-parts-rights.md)

- Users and permission groups, import users from the OS directory, rights per function/setting.

## 25. Single-line representation [ext]  · [detailed spec →](spec/20-singleline-fluid.md)

- Single-line schematics: one line represents several conductors (for example 3-phase), with plant
  overviews, bundle connections, terminals/cables/PLC in single-line, network structures,
  definitions of multi-line connections behind a single-line one.

## 26. Fluid power (hydraulics / pneumatics / lubrication / cooling) [ext]  · [detailed spec →](spec/20-singleline-fluid.md)

- Fluid page types and symbol libraries (DIN ISO 1219), fluid device structure,
  fluid DT syntax and numbering (DIN ISO 1219-2), trades/disciplines,
  valve actuation cross-references, complex devices, fluid PLC functions,
  connection logic of fluid functions, hose/pipe conduits and line definitions, routing,
  interruption points, colored fluid lines, pipe/tube/hose lists, fluid-specific checks.
- **Hose configurator**: configure hose lines and fittings, exchange hose data. **[later]**

## 27. Topology / routing paths (schematic-level) [ext]  · [detailed spec →](spec/08-cables-topology-harness.md)

- 2D topology pages with routing points and routing paths (cable trays, ducts with length and
  height). Topology functions. Route connections/cables automatically through the path network.
  Calculate lengths and order lengths, fill capacity, splices, connection point patterns.

## 28. Pre-planning & P&ID (process engineering) [ext]  · [detailed spec →](spec/24-preplanning-pid.md)

- **Pre-planning navigator**: hierarchical *segments* (plant structure) holding *planning objects*,
  PCT loops (process control loops) and loop functions, containers, connection planning objects,
  links between objects. Segment templates, protected segments.
- Pipe classes and substances templates. Building automation objects.
- Generate detail planning (schematics) from pre-planning via macros and drag and drop. Sync both directions.
- Import pre-planning data from spreadsheets. Hook-up outputs. Pre-planning reports.
- **P&ID diagrams**: PCT loops in P&ID, pipings with piping-oriented connection logic,
  junctions, containers and container connection points, fill patterns, macro variants,
  interruptions, coloring by linked segments.
- **Connection pre-planning**: generate functions from patterns, unplaced connections, place
  connected functions.

## 29. 3D panel building (layout space) [ext, large]  · [detailed spec →](spec/21-panel-3d-modelviews.md)

- **3D mounting layout**: layout spaces holding enclosures, mounting panels, rails, ducts
  and devices as 3D models (STEP import). Navigation cube, views.
- Place components with **base points**, snapping and positioning aids, mounting surfaces,
  collision checks. **Device logic** (mounting surfaces, clearances, drilling patterns).
- **3D macros**, mounting lists, automatic interpretation of placements.
- Busbar systems. 3D export (STEP, IFC, 3D PDF) and import.
- **Model views**: generate 2D views of the 3D layout onto pages (automatic generation,
  enclosure legends, automatic dimensioning).
- **Routing connections in 3D**: routing paths, curves, wiring cut-outs, routing ranges,
  automatic routing-path network, net optimization, fill capacity, bundling, wire termination
  processing, phase busbars.
- **Copper / busbar engineering**: bent copper rails, copper parts, unfolds and their export.
- **Pipings** in the layout space (free routing, elbows, export).
- **Outline editor**: define device outlines/cut-outs for machining, NC outline records.
- **Drilling patterns** generation. 2D drilling views and cut-out legends.
- **Thermal design**: total power dissipation per enclosure, climate control sizing.
- **Total weight** calculation.
- **Design space import/export**.

## 30. Manufacturing outputs [ext / later]  · [detailed spec →](spec/23-panel-manufacturing.md)

- **NC data export** for enclosure machining (generic DXF and vendor-specific machine formats),
  drilling templates.
- **Wire fabrication** data (wire lists for automated cutting/stripping/crimping machines).
- AutomationML manufacturing data export. Shop-floor production data packages.

## 31. Viewer [later]  · [detailed spec →](spec/s1-cloud-services.md)

- Lightweight read-only viewer: open projects, browse pages, find, view project data,
  view 3D layout and model views, print/export. *(Seized Schematic: the main app in read-only mode
  plus a WASM web viewer.)*

## 32. Cloud & data portal integration [later]  · [detailed spec →](spec/s1-cloud-services.md)

- Cloud project sharing, cloud master-data source, online parts catalog/data portal,
  e-commerce/sourcing. *(Seized Schematic: an open parts-library format and optional sync service.)*

---

## Adjacent products on the same portal (out of scope for v1, but fully specified)

| Area (detailed spec) | Scope (one line) |
|---|---|
| Cable / harness design ([spec/h1–h5](spec/README.md#harness-design-module)) | 3D wire-harness and cable design: libraries, 3D/2D environments, nailboard/formboard drawings, variants, harness reports |
| Engineering configuration ([spec/e1–e7](spec/README.md#configurator)) | Model-based configurator: functional product models, variant rules, formula language, auto-generation of projects, job server |
| Data management / PDM / ERP integration | Version control and lifecycle of projects, ERP/PDM part and BOM synchronization |
| Building / infrastructure module | Building automation planning |
| Viewer (web/cloud) | Browser-based project viewing and red-lining |
| Cloud storage & mobile field viewer | Cloud project storage, mobile viewing in the field |
| Shop-floor production data | Shop-floor data for panel building (wiring, assembly guidance) |
| License manager | Licensing (not applicable: Seized Schematic is open source) |
| API documentation | Extension SDK reference |
