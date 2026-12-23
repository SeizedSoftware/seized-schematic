# Seized Schematic Functional Specification

This folder is the implementable functional specification of Seized Schematic, written by us in our own words: what an electrical CAD suite has to do, as requirements we can implement and test.

* **Requirement format:** `PREFIX-NNN Title [tag]`, then **Shall**, **Details**, optional **UI**, and **Acceptance**.
* **Tags:** `[core]` = needed for a usable v1 electrical CAD · `[ext]` = extension module · `[later]` = optional / integration.
* **Known gaps, condensed tables and open interpretations:** [`KNOWN-GAPS.md`](KNOWN-GAPS.md).
* **Full list of every requirement:** [`INDEX.md`](INDEX.md). **Build order:** [`../ROADMAP.md`](../ROADMAP.md).

**Totals:** 2583 requirements · core 1231 · ext 849 · later 503


## Platform: foundation

| Spec | Prefix | Reqs | core / ext / later |
|---|---|---:|---|
| [User Interface, Workspaces and Settings](01-ui-settings.md) | `UI` | 55 | 47 / 3 / 5 |
| [Projects and Project Management](02-projects.md) | `PRJ` | 81 | 55 / 23 / 3 |
| [Pages, Page Navigator, DXF/DWG, PDF, Image Export and Printing](03-pages-output.md) | `PAGE` | 56 | 49 / 7 / 0 |
| [Graphical Editor, Dimensions, 2D Panel Layout and Sequence Diagrams](04-graphical-editor.md) | `GED` | 90 | 85 / 5 / 0 |

## Platform: schematic engineering

| Spec | Prefix | Reqs | core / ext / later |
|---|---|---:|---|
| [Insert Center, Symbols, Devices, Change Protection and DT Syntax Check](05-symbols-devices.md) | `DEV` | 66 | 62 / 3 / 1 |
| [Cross-references, Boxes, Find/Replace, Block and Table Editing, Properties, Global Editing](06-schematic-editing.md) | `EDT` | 63 | 59 / 4 / 0 |
| [Connection Symbols, Connections, Nets, Potentials and Signals](07-connections.md) | `CON` | 51 | 44 / 7 / 0 |
| [Cables, Topology Routing Paths and Wire Harnesses](08-cables-topology-harness.md) | `CAB` | 63 | 49 / 14 / 0 |
| [Macros, Placeholder Objects and Project Options](09-macros-options.md) | `MAC` | 31 | 29 / 2 / 0 |
| [Numbering of Connections and Devices](10-numbering.md) | `NUM` | 42 | 36 / 6 / 0 |
| [Functions, Device Navigator, Devices, Part Selection and Spare Items](11-functions-part-selection.md) | `FUN` | 55 | 53 / 2 / 0 |
| [Terminals and Plugs](18-terminals-plugs.md) | `TRM` | 45 | 44 / 1 / 0 |
| [PLC Data, PLC Schematic Generation and Address Formats](19-plc.md) | `PLC` | 63 | 53 / 9 / 1 |

## Platform: data, master data, output

| Spec | Prefix | Reqs | core / ext / later |
|---|---|---:|---|
| [Structure Identifiers, Layers, Bills of Materials and Revision Control](12-project-data.md) | `PDAT` | 56 | 56 / 0 / 0 |
| [Master Data, Symbol Editor, Forms, Plot Frames and Outline Editor](13-master-data-forms.md) | `MD` | 59 | 45 / 12 / 2 |
| [Parts Management, ECLASS Import and Rights Management](14-parts-rights.md) | `PART` | 43 | 35 / 7 / 1 |
| [Check Runs, Message Management, Reports and Manufacturing/Labeling Export](15-checks-reports.md) | `RPT` | 45 | 39 / 5 / 1 |
| [Dictionaries, Translation and Change of Standard](16-translation-standards.md) | `TRN` | 38 | 38 / 0 / 0 |
| [Automated Processing, Command Line, Scripts and Actions Catalog](17-automation-actions.md) | `AUTO` | 56 | 52 / 4 / 0 |

## Platform: extended disciplines

| Spec | Prefix | Reqs | core / ext / later |
|---|---|---:|---|
| [Single-line Representation, Fluid Power and Hose Configurator](20-singleline-fluid.md) | `FLU` | 49 | 6 / 41 / 2 |
| [Pre-planning, P&ID Diagrams and Connection Pre-planning](24-preplanning-pid.md) | `PRE` | 60 | 0 / 60 / 0 |

## Platform: 3D panel building & manufacturing

| Spec | Prefix | Reqs | core / ext / later |
|---|---|---:|---|
| [3D Mounting Layout, Model Views and Viewer Mode](21-panel-3d-modelviews.md) | `P3D` | 59 | 0 / 56 / 3 |
| [3D Wire Routing and Wire Fabrication Data](22-panel-routing-wiring.md) | `RTE` | 41 | 15 / 26 / 0 |
| [Enclosure Machining, Copper Busbars, Drilling Patterns, Thermal Design, Weight, Design Space and Pipings](23-panel-manufacturing.md) | `MFG` | 47 | 0 / 42 / 5 |

## Reference data models

| Spec | Prefix | Reqs | core / ext / later |
|---|---|---:|---|
| [Property Model: Parts and Part References](80-property-model-parts.md) | `PRPA` | 39 | 8 / 31 / 0 |
| [Property Model: Functions, Connections, Symbols and Layout Objects](81-property-model-functions-connections.md) | `PRPB` | 42 | 42 / 0 / 0 |
| [Property Model: Projects, Pages, Forms and Other Objects](82-property-model-project-pages-forms.md) | `PRPC` | 55 | 23 / 32 / 0 |
| [Function Definition Taxonomy, Report Form Elements and Parts Exchange Format](83-function-definitions-exchange.md) | `FDEF` | 103 | 103 / 0 / 0 |

## Release notes & overview gap-fill

| Spec | Prefix | Reqs | core / ext / later |
|---|---|---:|---|
| [Additions and Refinements](90-news-overviews.md) | `NEWS` | 32 | 23 / 7 / 2 |

## Harness design module

| Spec | Prefix | Reqs | core / ext / later |
|---|---|---:|---|
| [Harness Design: Component Library Management, Library Views, 2D/3D Library Environments and Library Settings](h1-harness-library-mgmt.md) | `HLIB` | 76 | 0 / 48 / 28 |
| [Harness Design: Component Definition (Part View)](h2-harness-part-view.md) | `HPRT` | 47 | 0 / 18 / 29 |
| [Harness Design: Projects, Variants, Revisions, Rapid Prototyping and Cable-Assembly Specifics](h3-harness-studio-projects.md) | `HPRJ` | 97 | 0 / 71 / 26 |
| [Harness Design: 3D Harness Workspace](h4-harness-workspace.md) | `HWS` | 53 | 0 / 0 / 53 |
| [Harness Design: Formboard / Cable Drawings, Reports and Settings](h5-harness-nailboard-reports.md) | `HDOC` | 75 | 0 / 64 / 11 |

## Configurator

| Spec | Prefix | Reqs | core / ext / later |
|---|---|---:|---|
| [Configurator: Concepts, Workbench and Job Server Overview](e1-config-concepts-workbench.md) | `ECC` | 47 | 0 / 6 / 41 |
| [Configurator: Modules (Basic, Text, Schematic, 3D)](e2-config-modules.md) | `ECM` | 65 | 0 / 0 / 65 |
| [Configurator: Worked Examples and Tutorials](e3-config-tutorials.md) | `ECT` | 38 | 0 / 13 / 25 |
| [Configurator: Formula Language, Regular Expressions, Text Generator and Data Imports/Transformations](e4-config-formula-import.md) | `ECF` | 53 | 0 / 42 / 11 |
| [Configurator: Form UI Designer and Commands](e5-config-formui-commands.md) | `ECU` | 88 | 0 / 69 / 19 |
| [Configurator: Scripting Reference and Job Definitions](e6-config-scripting-jobs.md) | `ECS` | 49 | 0 / 0 / 49 |
| [Configurator: Administration, Installation, Preferences, Model Variables, Runtime Options and Backup](e7-config-admin.md) | `ECA` | 70 | 30 / 19 / 21 |

## Services & platform

| Spec | Prefix | Reqs | core / ext / later |
|---|---|---:|---|
| [Cloud Services: Cloud Platform, Data Management, Parts Catalog Portal, Cloud Storage, Mobile and Web Viewer](s1-cloud-services.md) | `CLD` | 82 | 0 / 47 / 35 |
| [Building Automation Planning and Shop-floor Production Data](s2-building-production.md) | `BLD` | 51 | 0 / 13 / 38 |
| [Licensing, License Server and System Requirements](s3-licensing-sysreq.md) | `SYS` | 34 | 8 / 1 / 25 |
| [Extension API, Add-ins, Scripting and Remote Automation](s4-api.md) | `API` | 59 | 43 / 15 / 1 |
| [AI Agent Integration: the MCP Server](s5-agent-mcp.md) | `MCP` | 14 | 0 / 14 / 0 |
