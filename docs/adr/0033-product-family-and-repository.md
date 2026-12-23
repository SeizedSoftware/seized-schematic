# ADR-0033: Product family (OpenPlan Schematic and OpenPlan Draft) and repository structure

**Status:** names accepted by the owner (2026-11-05), **renamed by ADR-0036** (same day); repository structure
proposed; **parked**: the owner puts all work into the schematic application first, and the split is planned when it
is resumed · **Organisation:** SeizedSoftware

> **Amendment (2026-11-05, ADR-0036).** The names in this ADR are superseded; its structure still applies.
> * The family is **Seized**, shared crates `seized-*` (`seized-ui` for the shell); each product is a numbered case.
> * **One repository per product**, not one for both: this one is `SeizedSoftware/seized-schematic`. When Draft
>   starts, the split below takes the schematic layer out of the shared crates, and they move to a shared repository
>   that `seized-schematic` and `seized-draft` depend on by git tag. The crate structure below still applies.
> * **OpenPlan Schematic** is **Seized Schematic** (Case #001; product crates `seized-schematic` and
>   `seized-schematic-ui`, binary `seized-schematic`), and **OpenPlan Draft** is **Seized Draft** (binary
>   `seized-draft`). The CLI is `seized-schematic-cli`.
> * What is shared under "OpenPlan" below is shared under Seized: config folder `<config>/seized`, layer prefix
>   `SEIZED`. Release artifacts become `Seized-Schematic-<version>-<platform>` and `Seized-Draft-<version>-<platform>`.
> * The text below keeps the old names.

## Context

OpenPlan is the product name. The owner wants two products from it:

* **OpenPlan Schematic:** the application built so far. Schematics with functions, devices, symbols and device
  tags, and later connections, parts, reports, fluid power and panel building.
* **OpenPlan Draft:** a general 2D CAD application without the schematic layer. Most of it exists already: Phase 2
  delivered drawing and editing tools, dimensions, texts, images, layers, plot frames, PDF, image export, printing
  and DXF/DWG exchange.

Further variants (panel building, harness design) may follow under the same brand. Variant names say what the
product does, and do not mirror the naming of any other vendor's product line.

Today the schematic layer is mixed into every crate:
* `seized-core` holds the document model and the graphics, and also functions, devices, symbols and device tags.
* `seized-io` draws components in the scene.
* `seized-store` stores symbol libraries.
* `openplan-app` is one binary with every dialog.

A Draft built from this would carry the whole schematic layer.

## Decision

**One repository, one Cargo workspace, two applications.** The repository moves to the SeizedSoftware
organisation as `SeizedSoftware/openplan`. Schematic and Draft share one version, one tag and one CI. Each tag
publishes both.

```
openplan/                          SeizedSoftware/openplan
├── Cargo.toml                     workspace: shared version, lints, dependencies
├── crates/                        libraries
│   ├── seized-geom              geometry (as today)
│   ├── seized-core              document, properties, undo, settings, pages, graphics, texts, layers,
│   │                              structure identifiers, block formats, user-defined properties, find, filters
│   ├── seized-io                scene, PDF, printing, images, DXF/DWG
│   ├── seized-store             project files, settings files, backups, schemes
│   ├── openplan-ui                the shell: ribbon, docking, editors, property panel, format editor,
│   │                              find, layers, the shared dialogs
│   ├── openplan-schematic         functions, function definitions, devices, device tags, symbols and
│   │                              symbol libraries, boxes, adoption, arrangements, table editing
│   └── openplan-schematic-ui      insert center, device navigator, component dialogs, symbol editor
├── apps/                          binaries: thin, they put crates together
│   ├── schematic/                 `openplan-schematic`: "OpenPlan Schematic"
│   ├── draft/                     `openplan-draft`: "OpenPlan Draft"
│   └── cli/                       `openplan-cli` (headless; both kinds of project)
├── docs/                          spec, roadmap, plans, ADRs: one set for the product family
└── tools/
```

* **The direction of dependencies is the rule.** The shared crates (`geom`, `core`, `io`, `store`, `ui`) never
  depend on a schematic crate. `apps/draft` depends on shared crates only. A contract test reads
  `cargo metadata` and fails on any edge against that direction.
* **Crates, not Cargo features.** Building the whole workspace unifies features. A `schematic` feature on shared
  crates would compile into Draft whenever both are built together, and nothing would show it. A crate boundary
  is enforced by the compiler.
* **The shared crates offer extension points; the schematic crates fill them:**
  * property definitions and object classes (the registry is composed at start);
  * derived values (the full and displayed device tag join through a provider, as user-defined block properties
    already do, ADR-0031/0032);
  * what the scene draws for an object class (components through a painter the schematic crate registers);
  * which project format a function takes when it has no block format of its own (EDT-049 looks at its
    function definition);
  * actions, ribbon tabs, panels and dialogs (the schematic UI registers its own into the shell).
* **Projects:**
  * Both write the same project format (ADR-0001), recording which application made them.
  * Draft opens projects made by Draft. It refuses a schematic project and says it needs OpenPlan Schematic,
    because it cannot keep functions consistent without their rules.
  * Schematic opens both, and a Draft project opened there becomes a schematic project.
  * Draft gets its own file extension, so files open in the right application; the extension is chosen when
    Draft is built.
* **Settings, config folders and the layer prefix stay shared under "OpenPlan".** Company and user settings apply
  to both applications. Each application has its own window, recent projects and workspaces.
* **Releases:** artifacts named `OpenPlan-Schematic-<version>-<platform>` and
  `OpenPlan-Draft-<version>-<platform>`.

## Consequences

* The split is a large mechanical refactor. 18 of `seized-core`'s 52 modules and 12 of the app's 80 move whole.
  `find`, `filter`, `derived`, `block_format`, `props`, `settings` and the scene are cut along the extension
  points. Following the working conventions, moves and behaviour changes go in separate commits. Every phase built
  before it adds schematic code to the shared crates, so the split grows dearer the later it comes; the owner
  accepts that for now, to keep the focus on the schematic application.
* `openplan-app` and `openplan-cli` become `apps/schematic` and `apps/cli`; the binary `openplan` becomes
  `openplan-schematic`.
* Draft starts as the Phase 2 editor with its own ribbon. What Draft needs beyond that (blocks libraries, 2D panel
  layout without devices) is planned when Draft has users.
* The spec stays one document set: its requirements are the product family's. A requirement belongs to Draft when
  every crate that delivers it is shared.
