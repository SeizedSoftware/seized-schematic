# Phase 14 Task Plan: finishing Seized Schematic

Everything that stands between the state of 2026-12-23 and a finished Seized Schematic, cut into portions that one agent
each can take. Each portion is a task `T14.n` with a brief below. To start one, hand an agent this line: *"Do T14.n of
`docs/plan/phase-14.md` in SeizedSoftware/seized-schematic; read the common rules and your brief there first."*

## What "finished" means

The owner's definition (2026-12-23): everything on the product page <https://seizedsoftware.com/p/seized-schematic> is
done, and whatever else is found is added. The page counts this repository's specification, so finished means:

1. All 2,583 requirements delivered, in all three scopes (v1, extensions, later) and all 24 capabilities.
2. Delivered in the page's own sense: "a requirement counts as delivered when the work for it is done and tested, and in
   part when some of it is".
3. A 1.0 release exists. The page's status changes only then.

This takes back the decision of 2026-12-02 to park the seat server, the cloud platform and the installers: the page
counts them. Seized Draft and the repository split (ADR-0033) stay parked; they are not on the page.

## Where it stands

**Confirmed** (read in the code and documents, or measured by a tool, before the first batch):

* `tools/progress.py` counted 2,332 delivered, 33 in part and 218 not started before T14.1. Phases 0 to 13 have one open
  task, T9.7.
* Of the 251 requirements not fully delivered then, 136 are the property model (PRPA, PRPB, PRPC), which no plan maps although
  T1.2 loads its definitions; 17 are in part only because no single task owns them; 98 are really open.
* **That number was too high by the page's own definition, by 792.** T14.1 gave the 373 rows of section 8 of KNOWN-GAPS a
  state: 274 name something missing, 60 are deliberate decisions, and 39 belong to T14.3 and T14.11, which settle them. It
  added two rows for gaps found in the 17 requirements no task owned (FUN-026, FUN-053). Now 1,540 requirements count as
  delivered, 825 in part and 218 not started. In part can mean one missing detail or most of the requirement: the row says.
* KNOWN-GAPS is also out of date the other way: several actions refuse because "layout spaces come with the 3D phase",
  which is finished (T14.3).
* There is no user documentation (the Help page says so), no licence, no installer, no release workflow, no application
  icon, no crash handler, no changelog and no tag.
* New projects get about 50 IEC symbols and a few forms; no macros, parts or sample projects are delivered.
* No `TODO`, `FIXME`, `todo!()` or `unimplemented!()` in the code. Ignored tests: four performance measurements, the
  loopback test of the MCP server, and the plugin template test, which CI runs separately.
* CI is green on Linux, Windows and macOS. Draft pull requests run Linux only (ADR-0312).

**Not verified:** the Acceptance lines of the delivered requirements were not re-tested one by one, and the program
was not run for this plan. The live page could not be opened from the build environment; its template and data file in
`SeizedSoftware/seizedsoftware.com` were read instead (`as_of` 2026-12-02, 2,330 delivered). The size of each portion is an
estimate from its gap rows.

## The product page, row by row

| Capability on the page | Delivered | In part | Total | Finished by |
|---|---:|---:|---:|---|
| Application, settings and installation | 54 | 4 | 89 | T14.4, T14.5, T14.6, T14.16, T14.30, T14.32, T14.33 |
| Projects, structures and revisions | 107 | 29 | 192 | T14.2, T14.7, T14.16 |
| Pages, printing and file exchange | 53 | 3 | 56 | T14.16 |
| 2D drawing and dimensioning | 72 | 18 | 90 | T14.1, T14.14, T14.15 |
| Symbols, devices and device tags | 112 | 9 | 163 | T14.1, T14.2, T14.14 |
| Schematic editing and cross-references | 56 | 7 | 63 | T14.1, T14.14, T14.16 |
| Symbol, form and title block libraries | 54 | 5 | 59 | T14.1, T14.7, T14.20 |
| Connections, potentials and numbering | 79 | 14 | 93 | T14.14, T14.18 |
| Cables, terminals and plugs | 85 | 23 | 108 | T14.18, T14.14 |
| PLC and I/O | 51 | 12 | 63 | T14.19 |
| Reusable circuits and variants | 26 | 5 | 31 | T14.14, T14.7 |
| Parts management and data exchange | 129 | 17 | 185 | T14.2, T14.20 |
| Checks and reports | 45 | 0 | 45 | T14.20 |
| Translation and drawing standards | 27 | 11 | 38 | T14.17 |
| Automation, scripting and API | 80 | 33 | 115 | T14.3, T14.4 |
| Refinements across areas | 15 | 16 | 32 | T14.14, T14.20, T14.30 |
| Fluid power and single-line diagrams | 14 | 35 | 49 | T14.21 |
| Pre-planning and P&ID | 8 | 52 | 60 | T14.22 |
| 3D panel layout, wiring and manufacturing | 27 | 118 | 147 | T14.8 to T14.13, T14.28, T14.35 |
| Wire harness design | 99 | 244 | 348 | T14.23, T14.24, T14.25, T14.5, T14.32 |
| Rule-based project configuration | 302 | 103 | 410 | T14.26, T14.27, T14.4, T14.5, T14.32, T14.35 |
| Collaboration and web viewing | 24 | 23 | 82 | T14.30, T14.31, T14.5, T14.32 |
| Building automation and production data | 19 | 32 | 51 | T14.28 |
| AI agents building live through MCP | 2 | 12 | 14 | T14.29 |

| Other claims on the page | Finished by |
|---|---|
| "each with acceptance criteria that become tests", "done and tested" | T14.1 (audit), T14.2, then every portion for its own requirements |
| Roadmap: every phase's tasks done | T14.35 for T9.7 (Phase 9), this plan for Phase 14 |
| Summary: "with PDF and DXF/DWG output" | Built (Phase 2); checked with other readers in T14.34. DWG needs the external ODA converter (ADR-0017), which the manual must say (T14.6) |
| Status: in development, changes only with a release | T14.5, T14.36 |
| Codebase facts | Generated by `progress.py --site` |

Found beyond the page and added: the user manual in full (T14.6), sample content (T14.7), crash handling, dependency audit
and security review (T14.33), validation with other programs (T14.34), and the honest count (T14.1).

## Decisions for the owner

| | Question | Recommendation | Blocks |
|---|---|---|---|
| D1 | Which licence? | AGPL-3.0-or-later, as the website uses. The licence fields of all 710 or so dependencies are permissive, MPL-2.0 or font licences; T14.33 checks this properly | Publishing in T14.5, T14.36. Building installers can start |
| D2 | May ADR-0121 change so that wires enter a duct opposite the device? Lengths of existing projects change when they are routed again | **Decided 2026-12-23: enter opposite the device** (ADR-0238) | T14.9, then T14.10 |
| D3 | Three requirements ask for licensing (ECA-017, HWS-044, CLD-015), but SYS-017 `[core]` forbids activation and licence keys. Which holds? | SYS-017. Amend the three to the optional seat server | T14.32 |
| D4 | Can you supply the outside material: JT files from two CAD systems and a reader, SAP's connector and a test system, RiTherm, documentation of the Komax, Rittal, Perforex and Steinhauer formats, a TIA Portal trial? | Supply what you have. For the rest, amend the requirement, otherwise the page can never truthfully show 100 % | T14.35 |
| D5 | Will you get a Windows code-signing certificate and an Apple Developer account? | Yes, before 1.0. Test builds go out unsigned until then | Signing in T14.5 |

## Order

| Batch | Start when | Portions |
|---|---|---|
| 1 | Now, side by side | T14.1, T14.2, T14.3, T14.5, T14.6, T14.7, T14.11, T14.33 |
| 2 | T14.1 is merged; T14.4 after T14.3; T14.9 after D2 | T14.4, T14.8, T14.9, T14.14, T14.15, T14.16, T14.17, T14.18, T14.19, T14.20, T14.21, T14.22, T14.24, T14.25, T14.26, T14.27, T14.28, T14.29, T14.34 |
| 3 | The portions named under "Depends" are merged | T14.10, T14.12, T14.13, T14.23, T14.30 |
| 4 | T14.30, D3, D4 | T14.31, T14.32, T14.35 |
| 5 | Everything else | T14.36 |

* The owned files of different portions do not overlap (checked by script), except `docs/deployment.md`, where T14.1 goes
  before T14.5. So all portions of a batch can run at the same time.
* **Run six to eight at once.** More are hard to review and to merge side by side.
* T14.3 and T14.11 start before T14.1 is done, so they check their own gap rows and T14.1 skips those.
* If time runs short, batch 2 in the order T14.8, T14.9, T14.14, T14.20, T14.16, T14.19 gives the most to someone
  drawing and building a cabinet.

## Common rules for every portion

1. Read `docs/PROGRESS.md` (working conventions), the ADRs your code names, your requirements in `docs/spec/`, and your
   gap rows. A gap row can be out of date: check the code before building.
2. Branch from `main`. Work in several pull requests when the portion is large; keep refactoring and behaviour changes in
   separate commits. Commit as `T14.n: …`.
3. Edit the files you own. In shared files (`actions.rs`, `state.rs`, `app.rs`, `props.rs`, `settings.rs`) add
   only what you need and merge `main` before each push. If you need a change in another portion's file, ask that portion. New UI tests go into a module of your own under `app/ui_tests/`, not into `app.rs`.
4. **ADR numbers are reserved** so that parallel work does not collide: T14.n takes 0214 + 3 × (n − 1) and the two after it
   (T14.1: 0214 to 0216, T14.36: 0319 to 0321). Unused numbers stay free.
5. Write tests from the Acceptance lines first. Every new text gets its German translation, in a file of your portion
   (`crates/seized-schematic/i18n/de/t14-22.toml`), not in `general.toml`; `tools/check_i18n.py` checks them.
   A new action says what it does for agents and other programs, with `.effect(…)` or `.ui_only()` on its definition; a
   test names those that do not (ADR-0298).
6. Your gap rows are in `docs/spec/gaps/t14-n.md` (section 8 of KNOWN-GAPS explains them). When a gap is closed, delete its text
   in the same pull request; when nothing of a requirement is left, take its ID out of the state and its `~` out of the mapping
   below; a row with no open ID is deleted or becomes `Decided`, with the reason for the deviation. Touch only your own
   rows. Sections 1 to 3, 6 and 7 name your portion where something needs a look before you build. `check_plan.py` fails
   when the ledger and this plan disagree, and when a portion is ticked while it has open rows.
7. Done means: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
   `cargo test --workspace` and the plan checks pass; the change was looked at in the running application when it shows on
   screen; and Windows is green too on the last pull request of the portion: it runs once that is no draft any
   more. macOS runs on `main` after the merge. Merge when Linux and Windows are green. If `main` has
   moved since that run, first merge it in on your machine: `cargo clippy --workspace --all-targets`,
   `tools/check_i18n.py` and the plan checks must pass there. Push that merge only when there was a conflict or a repair,
   which starts CI again. Do not wait for macOS or start `ci.yml` by hand for it. Of two finished pull requests the lower
   number goes first.
8. Do not regenerate the README's numbers: T14.1 does it once, then the coordinator at milestones, because every portion
   would conflict there. Tick your row when all of its work is merged.

## Tasks

| Task | Title | Requirements | Depends | Batch |
|---|---|---|---|---:|
| [x] T14.1 | The gap ledger and honest numbers | see mapping | – | 1 |
| [ ] T14.2 | The property model, verified | PRPA-001..039 PRPB-001..042 PRPC-001..055 | – | 1 |
| [x] T14.3 | Actions and API: remove the outdated refusals | AUTO-009~ API-010~, 36 gap rows | – | 1 |
| [x] T14.4 | Remote control and the HTTP action service | API-017 API-018 UI-052 ECA-054 | T14.3 | 2 |
| [ ] T14.5 | Installers, releases and updates | see mapping | – (publishing: D1, D5) | 1 |
| [x] T14.6 | User manual and context help | UI-004 UI-005 | – | 1 |
| [x] T14.7 | Symbols, forms, macros and sample projects | PRJ-004 | – | 1 |
| [ ] T14.8 | Working in the 3D view with the mouse | 8 gap rows | – | 2 |
| [x] T14.9 | Correct wire lengths | 1 gap row | D2 | 2 |
| [ ] T14.10 | Wiring tools and wire fabrication | 8 gap rows | T14.8, T14.9 | 3 |
| [x] T14.11 | 3D rendering, STEP import and 3D exchange | 3 gap rows | – | 1 |
| [ ] T14.12 | Model views, 3D macros and enclosures | 6 gap rows | T14.8 | 3 |
| [ ] T14.13 | Manufacturing: drilling, outlines, copper, thermal | 10 gap rows | T14.8, T14.11 | 3 |
| [x] T14.14 | Symbols, devices, macros and schematic editing | 13 gap rows | T14.1 | 2 |
| [x] T14.15 | 2D panel layout, sequence sheets and GRAFCET | 4 gap rows | T14.1 | 2 |
| [x] T14.16 | Projects, pages, revisions and working together | PRJ-016~ EDT-041~ UI-012~, 14 gap rows | T14.1 | 2 |
| [x] T14.17 | Translation and change of standard | 5 gap rows | T14.1 | 2 |
| [x] T14.18 | Cables, topology, nets and harness definitions | 8 gap rows | T14.1 | 2 |
| [x] T14.19 | PLC: navigation, generation and exchange | SYS-013, 6 gap rows | T14.1 | 2 |
| [x] T14.20 | Parts, reports, labelling and rights | UI-053 PART-003 | T14.1 | 2 |
| [x] T14.21 | Fluid power and single-line diagrams | 11 gap rows | T14.1 | 2 |
| [ ] T14.22 | Pre-planning and P&ID | 14 gap rows | T14.1 | 2 |
| [ ] T14.23 | Harness: the 3D workspace | HLIB-047 HLIB-040~ HPRJ-024~, 40 gap rows | T14.8 (pick service) | 3 |
| [ ] T14.24 | Harness: nailboards, cable drawings and reports | 21 gap rows | T14.1 | 2 |
| [ ] T14.25 | Harness: component library | HLIB-024 HLIB-025, 23 gap rows | T14.1 | 2 |
| [ ] T14.26 | Configurator: workbench, model and forms | 32 gap rows | T14.1 | 2 |
| [x] T14.27 | Configurator: formulas, scripts, jobs and administration | ECA-064~, 7 gap rows | T14.1 | 2 |
| [ ] T14.28 | Project generator and production guidance | MFG-020, 18 gap rows | T14.1; T14.8 for its 3D rows | 2 |
| [ ] T14.29 | AI agents: remaining tools and views | 11 gap rows | T14.1 | 2 |
| [ ] T14.30 | Cloud platform: accounts, organizations and dashboard | CLD-001..013 CLD-016..026 UI-026 NEWS-031 SYS-016 | T14.33 | 3 |
| [ ] T14.31 | Cloud: browser pages, storage and the documentation viewer | CLD-051..059, 9 gap rows | T14.30 | 4 |
| [ ] T14.32 | Module enablement, seat server and rights governance | SYS-018..034 ECA-017 HWS-044 CLD-015 | T14.30, D3 | 4 |
| [ ] T14.33 | CI, crash handling, performance and security | SYS-010 | – | 1 |
| [ ] T14.34 | Exchange formats checked with free tools | – | T14.1 | 2 |
| [ ] T14.35 | Formats and systems that need outside material | ECA-015 MFG-044 P3D-047~ P3D-048~ | D4 | 4 |
| [ ] T14.36 | Release candidate and acceptance | – | all others | 5 |

## Briefs

### T14.1 The gap ledger and honest numbers

**Goal.** Make the numbers on the product page mean what the page says they mean.

**Scope.** Check each of the 373 rows of section 8 of KNOWN-GAPS against the code and give it one of three states: *closed* (built since: remove the text), *decided* (a deliberate replacement that still meets the requirement's Acceptance: keep, with the reason) or *open* (part of the requirement is missing). Enter every requirement with an open remainder as `ID~` under its portion in this plan's mapping, so `progress.py` counts it as in part until that portion is done. Also route sections 1 to 3, 6 and 7 of the file to portions. Settle the 17 requirements listed in the mapping: every piece of them belongs to a finished task, but no task owns the whole, so they count as in part for ever; read each Acceptance line, find or write its test, and hand real remainders on. Correct stale prose (README "Current state" and its Phase 11 text, the requirement count 2,569, `deployment.md` speaking of packages that do not exist). Documentation and tools only; no behaviour changes.

**Owns.** Shared documents and tools: `docs/spec/KNOWN-GAPS.md`; `tools/progress.py`; `tools/check_plan.py`; `README.md`; `docs/plan/phase-14.md`; `docs/deployment.md`.

**Done when.** Every row has a state and, when open, a portion; a CI check fails when an open row has no `~` in this plan; the regenerated numbers are in the README and a pull request updates the website's progress file. The delivered count will drop: say by how much. The common rules hold.

**Depends on.** Nothing.

### T14.2 The property model, verified

**Goal.** Bring the 136 property-model requirements from "not started" to delivered, truthfully.

**Scope.** T1.2 loads every property definition, but no plan maps PRPA, PRPB or PRPC, so all 136 count as not started, 73 of them `[core]`. Go through them one by one: write a test from each Acceptance line, and build what is missing (computed properties that nothing computes, read-only flags, indexing, properties that no dialog, form or filter can reach). Replace the roughly 2,000 generated "meaning" texts (KNOWN-GAPS section 4) with real descriptions, because users see them in the property lists. Where the missing behaviour belongs to another portion's files, hand it over as a `~` there instead of editing them.

**Owns.** `seized-core`: props; `docs/spec/80-property-model-parts.md`; `docs/spec/81-property-model-functions-connections.md`; `docs/spec/82-property-model-project-pages-forms.md`; `tools/gen_props.py`; `crates/seized-core/props/catalog.toml`.

**Done when.** Each of the 136 has a test named after it; the catalogue is regenerated by the tool, never by hand. The common rules hold.

**Depends on.** Nothing.

### T14.3 Actions and API: remove the outdated refusals

**Goal.** Every action does what its catalogue entry says.

**Scope.** Several actions still refuse with "layout spaces come with the 3D phase", although Phase 8 is done. Confirmed in the code: `edit` with INSTALLATIONSPACE or DEVICENAME3D (`project_actions.rs`), `check` TYPE INSTALLATIONSPACE (`engineering_actions.rs`), `reports` UPDATEMODELVIEWPAGES, CREATEMODELVIEWS, CREATECOPPERUNFOLDS and CREATEDRILLINGVIEWS (`output_actions.rs`), `selectionset` LAYOUTSPACES (`automation.rs`) and `CabinetTotalWeight` (`routing_ui.rs`). Connect them to the existing functions first. Then add the parameters and actions the gap rows list (filter schemes, terminal numbering options, macro folders, NEWS-027 additions, the actions missing from automated processing), and the plugin contributions of API-002. Regenerate `docs/actions.md`. The remoting parameters of AUTO-009 and API-010 belong to T14.4, the licensing ones to T14.32.

**Owns.** `seized-schematic`: output_actions, project_actions, engineering_actions, maintenance_actions, automation, automated_ui, engine, scripting, plugins, host_api, addons.

**Gap rows.** 36, all settled.

**Done when.** No message in the code names a finished phase as the reason for a refusal; each action has a test through the registry; a contract test fails on "comes with phase" texts. The common rules hold.

**Depends on.** Nothing.

### T14.4 Remote control and the HTTP action service

**Goal.** Another program can control a running instance.

**Scope.** Build API-017 (client library with connect, list installations and servers, start an instance, run an action synchronously or asynchronously, exchange parameters, set a selection) and API-018 (ping and call-action over HTTP), with the setting UI-052 and `/NoRemoting` and `/ServerPort`. ADR first: reuse the MCP server's listener, request queue, tokens and permission profiles (ADR-0194, ADR-0196, ADR-0197) instead of a second stack. Off by default, loopback by default, token required beyond the ping. The spec's Windows-only steps (registry, URL reservation) are described as not needed and the requirement text amended.

**Owns.** `seized-schematic`: cmdline; `crates/seized-schematic/src/remote.rs` (new); `docs/remote.md` (new).

**Done when.** The Acceptance lines of API-017 and API-018 run as tests against an in-process instance; a call without a token is refused. The common rules hold.

**Depends on.** T14.3.

### T14.5 Installers, releases and updates

**Goal.** A person can download, install, update and remove Seized Schematic on Windows, macOS and Linux.

**Scope.** Nothing exists today: no release workflow, installer, application icon, `windows_subsystem` attribute (a console window opens on Windows), changelog, licence file or git tag, and every crate is 0.1.0. Build a tag-driven workflow for a Windows installer (interactive and silent, with the ECA-014 parameters), a signed-when-possible macOS bundle in a disk image, and Linux packages, holding the desktop program, the CLI and the server. Add a release profile, one workspace version, icons, file associations for the project formats, third-party notices, checksums and a compatibility table per release (SYS-002, SYS-011 to SYS-015). Then the update check (UI-002, off by default, no personal data) and service installation for the server. Signing steps read secrets and are skipped, visibly, when these are missing. `docs/deployment.md` is shared with T14.1: T14.1 corrects the old text first, this portion then describes the real packages.

**Owns.** `seized-schematic`: main; `.github/workflows/release.yml` (new); `packaging/` (new); `CHANGELOG.md` (new); `crates/seized-schematic/build.rs`; `Cargo.toml`; `docs/release.md` (new); `docs/deployment.md`.

**Done when.** A dry-run tag builds all artifacts; each installs, starts, opens a sample project and uninstalls on its system in CI; the silent install follows ECA-014. The common rules hold.

**Depends on.** – (publishing: D1, D5).

### T14.6 User manual and context help

**Goal.** A user can learn the program without reading its source.

**Scope.** The Help page says "The user documentation is not written yet". Write the manual by chapter (Basics, Proceed as follows, Reference) for every capability on the product page, in English and German, starting with a first project that follows the pilot cabinet (`app::ui_tests::pilot_cabinet`). F1 in a dialog opens its topic; the manual ships with the program and works offline, with search, category filter, language switch and copyable addresses (UI-005). Generate the reference tables (actions, properties, shortcuts) from the code so that they cannot drift. Describe what the program does, checked in the running application, not what the specification says.

**Owns.** `seized-schematic`: backstage; `docs/manual/` (new); `crates/seized-schematic/src/help.rs` (new).

**Done when.** Every dialog has a topic, enforced by a contract test; links are checked in CI; the first-project chapter has been followed step by step in the real application. The common rules hold.

**Depends on.** Nothing.

### T14.7 Symbols, forms, macros and sample projects

**Goal.** A new installation holds enough master data to draw a real cabinet.

**Scope.** Today a project starts with one IEC starter library of about 50 symbols, small single-line, NFPA and P&ID libraries, and six plain table forms. No macro collection, parts or sample project is delivered. Compare the 754 function definitions with the symbols and list the definitions without one; close the gaps for IEC, NFPA, fluid power, GOST and GB. Add forms for every report type in the program, plot frames, macros for common circuits, generic sample parts, GRAFCET and safety symbols, the piping and hose macros, and sample basic projects for IEC structure, sequential numbering and GOST (PRJ-004). Everything is drawn by us; no vendor content.

**Owns.** `seized-core`: symbol_starter, form_starter; `crates/seized-core/content/` (new).

**Done when.** A test shows that every function definition has a symbol or a recorded reason, and every report type a form; the sample projects open and pass the check run. The common rules hold.

**Depends on.** Nothing.

### T14.8 Working in the 3D view with the mouse

**Goal.** Panel layout is done in the 3D view, not by typing coordinates in a tree.

**Scope.** Confirmed: no layout space module reads a click; only the harness modules use `view3d.clicked`. Items are selected in the navigator and placed by typed numbers. The parts exist (`Click` in `viewport3d.rs`, `ray_mesh` and `ray_hit` in `seized-geom`), so build one shared pick service (item, face, edge, snap point, mounting surface) with an ADR, and use it for selection, hover, placing onto the surface under the cursor with handles and preview, moving, aligning, distributing, measuring, axis and direction picking, and base points. Then the remaining rows: navigator list view, filters and drag and drop, the part placement tab, saved views, superior handles. The harness portions reuse the service, so its interface comes first, in a pull request of its own.

**Owns.** `seized-schematic`: viewport3d, layout_space_ui, devices3d_ui, edit3d_ui, logic3d_ui, collision3d_ui, mechanics3d_ui, layout_copy_ui; `seized-core`: edit3d, logic3d, placement3d, devices3d, collision3d, saved_views3d.

**Gap rows.** 8, marked `Open T14.8` in section 8 of KNOWN-GAPS.

**Done when.** The pilot cabinet test places its rails, ducts and devices through clicks in the view; no placing command requires typed coordinates. The common rules hold.

**Depends on.** Nothing.

### T14.9 Correct wire lengths

**Goal.** A computed wire length can be cut and fits.

**Scope.** A connection enters the routing network at its nearest node, and a duct has nodes only at its ends, middle and junctions, so two devices 10 mm apart get 613 mm of wire (measured by the pilot cabinet). Amend ADR-0121: a connection enters a duct opposite its connection point, along the point's direction, and the duct is split there. Look up the part's connection point pattern through the schematic function when the 3D item has no part reference (P3D-035). Add the dynamic entry distance, minimum bending radius and diagonal entry of RTE-027 and the finer track placement of RTE-003. Lengths in existing projects change only on *Route*; mark affected layouts as outdated.

**Owns.** `seized-core`: routing3d, route3d.

**Gap rows.** 1, marked `Open T14.9` in section 8 of KNOWN-GAPS.

**Done when.** Hand-calculated cases as tests, among them two devices 10 mm apart, opposite sides of a duct, and across a junction; the pilot cabinet's lengths are checked against values worked out by hand. The common rules hold.

**Depends on.** D2.

### T14.10 Wiring tools and wire fabrication

**Goal.** Route, check and export a cabinet's wires without leaving the view.

**Scope.** The remaining routing rows: routing a selection, drawing curves, ranges, cut-outs and free routes with the pick service of T14.8, the wiring manager's columns, context menu and live updates, termination matching by technical data, filter tables, bundling dialogs, and the export scheme dialogs. Native machine files wait for T14.35.

**Owns.** `seized-schematic`: routing3d_ui, routing_aids_ui, wiring3d_ui, wiring_tools3d_ui, wirefab_ui, wirefab_machine_ui; `seized-core`: wiring3d, wirefab, wirefab_machine, routing_aids3d, route_control3d, free_route3d, phase_busbar, net_chain, wire_bundles; `seized-io`: wirefab.

**Gap rows.** 8, marked `Open T14.10` in section 8 of KNOWN-GAPS.

**Done when.** Every row is closed; the wiring manager follows changes without reopening. The common rules hold.

**Depends on.** T14.8, T14.9.

### T14.11 3D rendering, STEP import and 3D exchange

**Goal.** Vendor models load, look right and leave the program intact.

**Scope.** Transparency, feature edges and smooth shading in the renderer (the scene pipeline draws opaque and flat today); STEP files with offset surfaces, trimmed curves, faceted B-reps and voids, which are refused now; STEP colours; import on a background thread with progress and cancel; the export schemes and IFC options of the gap rows. `viewport3d.rs` belongs to T14.8: ask for hooks there. Measure frame times before and after.

**Owns.** `seized-schematic`: render3d, import3d_ui, export3d_ui; `seized-io`: step, mesh_formats, export3d; `seized-core`: export3d, design_space.

**Gap rows.** 3, all settled.

**Done when.** A set of freely licensed STEP files from several CAD systems imports, with the refusals counted; a cabinet of 500 items stays interactive (number recorded). The common rules hold.

**Depends on.** Nothing.

### T14.12 Model views, 3D macros and enclosures

**Goal.** Drawings from the 3D model that a workshop can use.

**Scope.** Drawing the view frame on the page, item and visibility dialogs, dimensioning schemes, legends, cross-references between placements and views, templates; 3D macros with handles, previews and placing through the part; enclosure templates; the device and connection list import with terminals, plugs and cables.

**Owns.** `seized-schematic`: model_view_ui, macro3d_ui, interpret3d_ui, legend_ui, list_import_ui; `seized-core`: model_view, macro3d, interpret3d, mounting_list, list_import, simplified3d.

**Gap rows.** 6, marked `Open T14.12` in section 8 of KNOWN-GAPS.

**Done when.** Every row is closed; a model view of the pilot cabinet is a golden image. The common rules hold.

**Depends on.** T14.8.

### T14.13 Manufacturing: drilling, outlines, copper, thermal

**Goal.** The manufacturing module without typed coordinates and unfinished dialogs.

**Scope.** The outline editor with the mouse, drilling pattern selection, cut-out symbols and legend, drilling views with item outlines, copper rails manipulated in the view, the remaining thermal inputs and views, and scheme options. Machine file formats that need documentation from the maker are T14.35.

**Owns.** `seized-schematic`: drilling3d_ui, drilling_frame_ui, outline_ui, copper_ui, machining_ui, thermal_ui; `seized-core`: drilling, drilling_frame, drilling_view, outline, copper, copper_unfold, bending, bending_export, machining, nc_machines, thermal, enclosure_weight; `seized-io`: nc_machines, nc_import, bending_files, drill_template.

**Gap rows.** 10, marked `Open T14.13` in section 8 of KNOWN-GAPS.

**Done when.** Every row is closed; the exports of the pilot cabinet are golden files. The common rules hold.

**Depends on.** T14.8, T14.11.

### T14.14 Symbols, devices, macros and schematic editing

**Goal.** The daily schematic work has no missing commands.

**Scope.** Device groups (hover colour, re-placing, the block format element), smart connect through connection symbols and per-trade symbols, placing by a choice of macros, macro dialogs with preview, placeholder options, identifier letters for all categories, arranged property values on the Display tab, and the other editor rows.

**Owns.** `seized-schematic`: component_ui, symbol_select_ui, symbol_editor, insert_center, device_nav, device_insert_ui, macro_ui, macro_nav, macro_box_ui, macro_generation_ui, placeholder_ui, placeholder_nav, groups_ui, autoconnect, connection_symbols_ui; `seized-core`: macros, macro_box, macro_placement, placeholder, smart_connect, device_insert, numbering.

**Gap rows.** 13, marked `Open T14.14` in section 8 of KNOWN-GAPS.

**Done when.** Every row is closed; each command is looked at in the real application. The common rules hold.

**Depends on.** T14.1.

### T14.15 2D panel layout, sequence sheets and GRAFCET

**Goal.** 2D panel layout with real part graphics and complete GRAFCET.

**Scope.** Placements drawn with the part's graphical macro, macro-based dimensions, free rotation, legends on the cursor, wiring diagram selection; functional placements synchronised with their source; the arrow, signal and logic commands; GRAFCET divergences and convergences. Symbols and forms themselves come from T14.7.

**Owns.** `seized-schematic`: panel_layout_ui, panel_layout_nav, sequence_ui; `seized-core`: panel_layout, report_panel, sequence, grafcet.

**Gap rows.** 4, marked `Open T14.15` in section 8 of KNOWN-GAPS.

**Done when.** Every row is closed; a GRAFCET with a divergence round-trips and exports to PDF. The common rules hold.

**Depends on.** T14.1.

### T14.16 Projects, pages, revisions and working together

**Goal.** Project handling and several users at once, complete.

**Scope.** Compression and clean-up of the categories that now have data (3D, routing, pre-planning, PLC), comments from any PDF, revision settings, read-only display of data another user holds, search entry locking (EDT-041), project management on a database server (PRJ-016), read-only and web-optimised PDF, external editing formats, subproject checks, and the status bar remainder (UI-012).

**Owns.** `seized-schematic`: management_ui, compress_ui, comment_ui, revision_ui, working_sections_ui, subprojects_ui, external_edit_ui, verification_ui, multi_user_ui, pdf_ui, find_ui, project_exchange_ui; `seized-core`: compress, cleanup, comment, revision, working_section, external_edit, verification, find; `seized-store`: management, multi_user, backup, project_xml; `seized-io`: pdf, pdf_comments, device_page.

**Gap rows.** 14, marked `Open T14.16` in section 8 of KNOWN-GAPS.

**Done when.** Every row is closed; two instances edit one project in an automated test. The common rules hold.

**Depends on.** T14.1.

### T14.17 Translation and change of standard

**Goal.** Translate and convert whole projects.

**Scope.** Dictionaries on SQL Server for editing and translating, excluded text fragments, language names, and the change of standard copying replacement master data, offering every structure and numbering option of TRN-031 to TRN-038. The NFPA symbols it maps onto come from T14.7.

**Owns.** `seized-schematic`: dictionary_ui, translation_ui, sync_texts_ui, standard_change_ui; `seized-core`: dictionary, translation, standard_change; `seized-store`: dictionary_store, dictionary_exchange.

**Gap rows.** 5, marked `Open T14.17` in section 8 of KNOWN-GAPS.

**Done when.** Every row is closed; an IEC sample project converts to NFPA and passes the check run. The common rules hold.

**Depends on.** T14.1.

### T14.18 Cables, topology, nets and harness definitions

**Goal.** Topology routing and nets as the specification describes them.

**Scope.** Topology commands in the navigator, missing function connection points created on routing, routing point and path generation, connection filters, reports, net project options and tracking, the harness definition navigator and its data exchange. The action `CabinetTotalWeight` in `routing_ui.rs` is T14.3's.

**Owns.** `seized-schematic`: topology_ui, topology_nav, routing_ui, cable_ui, cable_nav, net_ui, harness_nav; `seized-core`: topology, topology_structures, routing, net, harness, report_topology, cable.

**Gap rows.** 8, marked `Open T14.18` in section 8 of KNOWN-GAPS.

**Done when.** Every row is closed; a three-level topology routes and reports its lengths in a test. The common rules hold.

**Depends on.** T14.1.

### T14.19 PLC: navigation, generation and exchange

**Goal.** PLC data that a PLC tool accepts.

**Scope.** The generation dialog, bus data checks, structured symbolic addresses, multi-function points, merging of plug and channel designations, versions of parts, and generation after import. Validate the files against the published AutomationML schemas (SYS-013). The trial in a vendor's tool is T14.35.

**Owns.** `seized-schematic`: plc_ui, plc_nav, plc_generation_ui, plc_exchange_ui, plc_list_ui, plc_address_ui; `seized-core`: plc, plc_exchange, plc_import, plc_generation, plc_list, plc_symbolic; `seized-io`: plc_aml.

**Gap rows.** 6, marked `Open T14.19` in section 8 of KNOWN-GAPS.

**Done when.** Every row is closed; the exported file validates against the public schema in CI. The common rules hold.

**Depends on.** T14.1.

### T14.20 Parts, reports, labelling and rights

**Goal.** Parts data and reports without missing options.

**Scope.** Database checks and upgrades, lookup tables, assemblies in reports, the missing report placeholders, filters and sorts for labels, the report project, ECLASS dictionary selection, directory users and an administrator-only rights location, SQL Server logins and named instances (tested against a real server by T14.34).

**Owns.** `seized-schematic`: parts_editor, parts_ui, parts_tab, parts_exchange_ui, parts_sync_ui, reports_ui, form_editor, labeling_ui, bom_nav, rights_ui, sql_server_ui, device_selection_ui; `seized-core`: parts, parts_exchange, report, form_fill, report_template, bom, labeling, rights, bmecat; `seized-store`: parts_store, parts_xml, rights_store, sql_server; `seized-io`: bmecat.

**Gap rows.** None left (ADR-0271 to 0273).

**Done when.** Every row is closed; the parts database upgrade is tested from every older schema. The common rules hold.

**Depends on.** T14.1.

### T14.21 Fluid power and single-line diagrams

**Goal.** Fluid and single-line work at the depth of the electrical side.

**Scope.** Fluid devices in boxes, function overview pages, connection dimensions taken from parts, the hose configurator's tables, previews and exchange, bundle tabs and navigator, single-line placing choices and computed values. Symbols come from T14.7.

**Owns.** `seized-schematic`: fluid_ui, hose_ui, bundle_ui, trade_ui; `seized-core`: fluid_tag, fluid_check, fluid_line, hose, bundle, multi_line, trade.

**Gap rows.** 11, marked `Open T14.21` in section 8 of KNOWN-GAPS.

**Done when.** Every row is closed; the hydraulic sample project reports complete hose lines. The common rules hold.

**Depends on.** T14.1.

### T14.22 Pre-planning and P&ID

**Goal.** From process diagram to schematic without manual repair.

**Scope.** The navigator's list, drag and drop, icons and rename; dialogs where rules are JSON text today; placing choices; synchronisation options; PCT markers; piping logic, gaps and numbering; reports with times, costs and hook-ups. P&I symbols come from T14.7.

**Owns.** `seized-schematic`: preplanning_ui, preplanning_import_ui, planning_ui, segment_template_ui, piping_ui; `seized-core`: segments, segment_template, segment_graphics, segment_import, planning, planning_update, planning_depth, pct, piping, report_preplanning; `seized-store`: preplanning_macro.

**Gap rows.** 14, marked `Open T14.22` in section 8 of KNOWN-GAPS.

**Done when.** Every row is closed; no setting requires typing JSON. The common rules hold.

**Depends on.** T14.1.

### T14.23 Harness: the 3D workspace

**Goal.** Harness design by direct manipulation.

**Scope.** The largest group of gaps: dragging points and handles, snapping in the scene, rectangle selection, content of cables, trays and ducts laid out, parts following their paths, attached parts, the tasks list in full, the hub, the exchange with the schematic, and reading a 3D mouse (HLIB-047; use an open driver interface and record platforms without one). Work in several pull requests, one per group of rows: placing and drawing, cables and protections, tasks, hub and exchange, project files.

**Owns.** crates/seized-schematic/src/harness_*_ui.rs except those of T14.24 and T14.25; crates/seized-core/src/harness_*.rs except those of T14.24 and T14.25.

**Gap rows.** 40, marked `Open T14.23` in section 8 of KNOWN-GAPS.

**Done when.** Every row is closed; a recorded test builds a harness with a branch, a tray and a ribbon cable through clicks. The common rules hold.

**Depends on.** T14.8 (pick service).

### T14.24 Harness: nailboards, cable drawings and reports

**Goal.** Production drawings that need no redrawing.

**Scope.** Picking and dragging on the page, branches and coatings in cable drawings, all tables with their common properties and filters, display configurations that act on every object kind, templates, multi-sheet printing, dimensions of shrunk segments, computed keywords in reports, and the missing settings. Check rows that say "no cable drawings are generated": `harness_cable_drawing.rs` exists.

**Owns.** `seized-schematic`: harness_board_ui, harness_board_compare_ui, harness_nailboard_ui, harness_report_ui, harness_doc_settings_ui, harness_translation_ui, harness_draw_ui; `seized-core`: harness_board, harness_board_bound, harness_board_dims, harness_board_layers, harness_board_raster, harness_board_segments, harness_board_tables, harness_board_template, harness_board_compare, harness_nailboard, harness_cable_drawing, harness_display, harness_reports, harness_report_types, harness_report_keywords, harness_translation, harness_table; `seized-io`: harness_report.

**Gap rows.** 21, marked `Open T14.24` in section 8 of KNOWN-GAPS.

**Done when.** Every row is closed; a nailboard and a cable drawing are golden PDFs. The common rules hold.

**Depends on.** T14.1.

### T14.25 Harness: component library

**Goal.** Create any component type without typed coordinates.

**Scope.** The 2D and 3D library windows with previews, dragging and snapping, function definition mapping, category tree commands, table editor, symbol derivation preview, import options, textured materials, and the synchronizer for separately stored libraries (HLIB-024, HLIB-025). By ADR-0153 the library is the parts database, so the synchronizer only serves libraries kept elsewhere: ADR first.

**Owns.** `seized-schematic`: harness_library_ui, harness_library_view_ui, harness_window2d_ui, harness_window3d_ui, harness_window3d_tools_ui, harness_window3d_logic_ui, harness_query_ui, harness_part_extras_ui, style_ui; `seized-core`: harness_library, harness_library_ops, harness_library_exchange, harness_part, harness_part_extras, harness_part_logic, harness_pins, harness_import, harness_window2d, harness_window3d, harness_window_exchange, harness_symbol, harness_style, harness_queries; `seized-store`: harness_library.

**Gap rows.** 23, marked `Open T14.25` in section 8 of KNOWN-GAPS.

**Done when.** Every row is closed; a connector is built and exported through the windows in a test. The common rules hold.

**Depends on.** T14.1.

### T14.26 Configurator: workbench, model and forms

**Goal.** A model author never needs a script for what the workbench should offer.

**Scope.** Model servers (refused in `config_model.rs` although the server exists), regeneration into an existing project, replacing and moving installed components, action and data source editors, the import wizards, value sets, form attributes read but not applied, graph views, and the 3D generation options (holders, doors, relative placement, sizes from the parts database).

**Owns.** `seized-schematic`: config_workbench_ui, config_form_ui, config_form_source_ui, config_generate_ui, config_import_ui, config_exchange_ui, config_layout3d_ui, config_commands_ui, config_resource_ui, config_text_ui, config_io_ui, config_parts_ui; `seized-core`: config_model, config_component, config_form, config_discipline, config_extension, config_placement, config_layout3d, config_layout3d_gen, config_resource, config_exchange, config_analysis; `seized-io`: config_form_ui, config_form_schema, config_imx, config_table.

**Gap rows.** 32, marked `Open T14.26` in section 8 of KNOWN-GAPS.

**Done when.** Every row is closed; every form attribute in the XSD has a rendering test. The common rules hold.

**Depends on.** T14.1.

### T14.27 Configurator: formulas, scripts, jobs and administration

**Goal.** Headless configuration runs as a dependable service.

**Scope.** Remaining formula methods and types, script lifecycle, media and data source handling, model variables connected to the settings they stand for, preference pages, job scenarios one and three as tests, incremental backups, and the debug options of ECA-064. The SAP connector is T14.35.

**Owns.** `seized-schematic`: config_script_ui, config_method_ui, config_jobs, config_assist_ui, model_vars_ui, prefs_ui, job_worker, job_worker_ui, web_config; `seized-core`: config_formula, config_method, config_job, config_source, config_prefs, config_model_vars, config_io, config_plc, config_search, startup; `seized-server`: jobs; `seized-store`: data_source, config_model_store; `seized-io`: job_definition.

**Gap rows.** 7, marked `Open T14.27` in section 8 of KNOWN-GAPS.

**Done when.** Every row is closed; all five job scenarios of the tutorial run in CI. The common rules hold.

**Depends on.** T14.1.

### T14.28 Project generator and production guidance

**Goal.** The workshop client and the generator are usable by people, not only by scripts.

**Scope.** Start with settings that are stored but have no effect (colour, compact buttons, shortcuts, button schemes, property lists, automatic log-out): they mislead users now. Then the authoring area for variables, rules and elements (today only through actions), wires and real part models in the production view, label and machine transfer, monitoring, mail, and the production package of MFG-020.

**Owns.** `seized-schematic`: bld_ui, bld_area_ui, prod_client_ui, prod_order_ui, prod_view3d; `seized-core`: bld, bld_groups, bld_layout, bld_plan, bld_rules, bld_typicals, bld_vars, bld_exchange, prod_admin, prod_check, prod_devices, prod_notes, prod_order, prod_schemes, prod_work; `seized-server`: orders, production; `seized-store`: bld_store, orders.

**Gap rows.** 18, marked `Open T14.28` in section 8 of KNOWN-GAPS.

**Done when.** No setting is without effect, shown by a test per setting; a typical is authored entirely in the window. The common rules hold.

**Depends on.** T14.1; T14.8 for its 3D rows.

### T14.29 AI agents: remaining tools and views

**Goal.** An agent can build, see and check everything a user can.

**Scope.** Curated tools for macros, connections, parts, cables and numbering, rendered 3D views, fixes an agent can apply, progress for generation and reports, notifications over stdio, elicitation, tokens kept in the system's key store instead of plain text, a session list, and checkpoints saved with the project.

**Owns.** `seized-schematic`: mcp, mcp_check, mcp_config, mcp_edit, mcp_live, mcp_prompts, mcp_read, mcp_review, mcp_view, mcp_conformance.

**Gap rows.** 7 left of 11, marked `Open T14.29` in section 8 of KNOWN-GAPS.

**Done when.** The conformance suite covers each new tool; a second recorded session (a wired cabinet) replays in CI. The common rules hold.

**Depends on.** T14.1.

### T14.30 Cloud platform: accounts, organizations and dashboard

**Goal.** A self-hosted server that an organization can run for its people.

**Scope.** Registration and sign-in with passwords and two factors, federation through OpenID Connect (Microsoft Entra ID and Google need test tenants), organizations, teams, roles, invitations, policies, tokens, the dashboard with notifications, and the cloud entries in the desktop (UI-026, NEWS-031). The AI assistant (CLD-008) uses the MCP tools with a key the organization supplies. This was parked on 2026-12-02 and is included because the product page counts it. ADR first, security review last.

**Owns.** `seized-server`: lib; `seized-cloud`: lib; `seized-schematic`: cloud_ui; `crates/seized-server/src/accounts.rs` (new); `crates/seized-server/viewer/`.

**Done when.** Every Acceptance line has a test against an in-process server; federation is tested against a local OpenID provider; a security review is recorded. The common rules hold.

**Depends on.** T14.33.

### T14.31 Cloud: browser pages, storage and the documentation viewer

**Goal.** The browser offers what today only the desktop and the API can do.

**Scope.** The machine documentation viewer (locations, QR codes, the add wizard, templates, sending and sharing), and the open rows of the existing services: browser upload, parts library and catalog pages, background transfers, markups in the desktop, colours in the 3D area, and mail delivery. Include automated browser tests, which do not exist today.

**Owns.** `seized-server`: storage, parts, library, catalog, schemes, viewer, markups; `seized-schematic`: cloud_storage, cloud_parts, cloud_library, cloud_master_data, catalog_ui, viewer_publish, library_migration; `seized-core`: cloud, cloud_library, cloud_access, catalog, viewer, markup.

**Gap rows.** 9, marked `Open T14.31` in section 8 of KNOWN-GAPS.

**Done when.** Every row is closed; Playwright tests cover the viewer, upload and markups. The common rules hold.

**Depends on.** T14.30.

### T14.32 Module enablement, seat server and rights governance

**Goal.** An organization can govern who uses which module, and nobody else notices.

**Scope.** Bundles, borrowing, the seat monitor, standby server, usage log and reports, as the optional layer the specification's overview describes. SYS-017 `[core]` rules out activation and licence keys, while ECA-017, HWS-044 and CLD-015 ask for licensing: D3 settles how these three are amended. Without the server, every module stays available to everyone.

**Owns.** `seized-schematic`: features_ui; `seized-core`: features; `crates/seized-server/src/seats.rs` (new).

**Done when.** With no seat server configured the program behaves exactly as before, shown by a test; failover and offline borrowing are tested with two in-process servers. The common rules hold.

**Depends on.** T14.30, D3.

### T14.33 CI, crash handling, performance and security

**Goal.** Failures show up before users see them.

**Scope.** Pull requests run Linux only; the weekly Windows and macOS run failed five Mondays in a row before it was fixed. Run Windows and macOS on `main` or before each merge and report failures. The loopback tests for MCP and the server never run in CI (`mcp.rs`, `#[ignore = "needs loopback sockets"]`); find a runner where they do. The performance tests are ignored: record a baseline and compare weekly. Add a dependency audit and licence check, a crash report with recovery (there is no panic hook), the 500-page acceptance of SYS-003, virtual and remote desktops (SYS-010), and a security review of the server, the file importers and the plugin host with fuzzing of the parsers.

**Owns.** `seized-schematic`: lib, support_ui; `seized-server`: main; `.github/workflows/ci.yml`; `deny.toml` (new).

**Done when.** A failing Windows build is visible within a day; the audit runs in CI; a forced crash leaves a report and an undamaged project. The common rules hold.

**Depends on.** Nothing.

### T14.34 Exchange formats checked with free tools

**Goal.** Every file we write opens somewhere else.

**Scope.** Many rows say "not verified against the receiving tool". Check what can be checked without buying anything: PDF/A with veraPDF, STEP with Open CASCADE, IFC with IfcOpenShell, glTF with the Khronos validator, DXF with a second reader, XLSX with LibreOffice, SQL Server and PostgreSQL in containers, OpenID Connect with a local provider. Report defects to the portion that owns the writer; fix those in `seized-io` files nobody else owns.

**Owns.** `tools/validate/` (new); `.github/workflows/validate.yml` (new).

**Done when.** A weekly workflow runs all validators on the pilot project's output. The common rules hold.

**Depends on.** T14.1.

### T14.35 Formats and systems that need outside material

**Goal.** Close the last items that code alone cannot close.

**Scope.** JT import and export (T9.7, blocked by ADR-0145 until JT files from two CAD systems and a reader are available), the SAP connector (SAP's library and a test system), the climate-sizing hand-off (the tool and its interface), native files of the wire and drilling machines, a trial in a PLC vendor's tool, VDMA 66413 (the schema or a sample). Native formats without a public specification stay refused. One pull request per item, only when its material exists.

**Owns.** depends on what is supplied.

**Done when.** Each item is verified against the real counterpart, or its requirement is amended by a decision of the maintainer. The common rules hold.

**Depends on.** D4.

### T14.36 Release candidate and acceptance

**Goal.** Version 1.0.

**Scope.** Install each package on a clean system, follow the manual from the first page to a finished cabinet, repeat with the sample projects of every discipline, run the full matrix, the validators and the performance baseline, and have the maintainer do a pass too. File what is found to the owning portion. Then tag the release, change the status on the website (`data/register.toml`: only when a release exists) and replace its progress file.

**Owns.** `docs/PROGRESS.md`; `docs/ROADMAP.md`; `docs/acceptance.md` (new).

**Done when.** The product page shows every row full because it is true, and 1.0 is available for download. The common rules hold.

**Depends on.** all others.

## Requirement mapping (machine-checked)

Every requirement that `progress.py` does not count as delivered is assigned here. An `ID~` is what is left of a requirement
an earlier task built in part: mostly the open rows of the gap ledger (section 8 of KNOWN-GAPS). Check with the command in
`.github/workflows/ci.yml`, which also compares this block with the ledger.

```
T14.1: DEV-057 EDT-003 EDT-007 EDT-011 EDT-015 EDT-017 EDT-018 FUN-022 FUN-023 FUN-026 FUN-027 FUN-053 GED-022 GED-059
  MD-012 PDAT-026 PDAT-034
T14.2: PRPA-001..039 PRPB-001..042 PRPC-001..055
T14.3: API-002~ API-010~ API-035~ API-047~ AUTO-002~ AUTO-014~ AUTO-018~ AUTO-021~ AUTO-022~ AUTO-024~
  AUTO-025~ AUTO-027~ AUTO-030~ AUTO-032~ AUTO-033~ AUTO-035~ AUTO-038~ AUTO-039~ AUTO-041~ AUTO-043~ AUTO-044~
  AUTO-051~ UI-054~
T14.4: API-017 API-018 ECA-054 UI-052 AUTO-009
T14.5: CLD-014 ECA-003 ECA-014 HLIB-001 SYS-002 SYS-011 SYS-012 SYS-014 SYS-015 UI-002 ECA-002~ ECA-007~ ECA-016~
  ECA-052~
T14.6: UI-004 UI-005
T14.7: PRJ-004
T14.8: DEV-040~ DEV-053~ EDT-011~ EDT-018~ EDT-021~ FDEF-084..087~ FUN-015~ GED-003~ GED-013~ GED-018~ GED-050~
  NEWS-017~ P3D-002..004~ P3D-006..008~ P3D-010~ P3D-012..018~ P3D-020~ P3D-022~ P3D-023~ P3D-027..033~
  P3D-036~ P3D-038..042~ P3D-045~ PART-022~ PART-023~ PART-031~ PDAT-018~
T14.10: API-052~ CON-014~ CON-025~ CON-026~ CON-030~ CON-039~ FLU-034~ FLU-044~ MFG-046~ RTE-004..007~ RTE-009..011~
  RTE-014..018~ RTE-020..024~ RTE-026..039~
T14.11: MFG-019~ MFG-039~ MFG-040~ P3D-026~ P3D-048~
T14.12: API-044~ AUTO-045~ GED-065~ MFG-034~ MFG-035~ P3D-005~ P3D-034~ P3D-044~ P3D-046~ P3D-049..051~ P3D-053~
  P3D-054~ P3D-056..058~ PAGE-045~ PAGE-046~ PART-017~
T14.13: AUTO-036~ MD-054..056~ MD-058~ MFG-001~ MFG-006..008~ MFG-010~ MFG-012..014~ MFG-016..018~ MFG-022~
  MFG-024..028~ MFG-030~ MFG-032~ MFG-036..038~ MFG-041~ MFG-042~ MFG-045~ MFG-047~ P3D-011~ P3D-019~ P3D-021~
  PART-027~
T14.15: GED-072 GED-073 GED-075 GED-078 GED-080..084 GED-086..089 PDAT-025
T14.16: EDT-041~ PAGE-047~ PDAT-048~ PDAT-049~ PDAT-052~ PRJ-016~ PRJ-026~ PRJ-040..043~ PRJ-045~ PRJ-046~ PRJ-054~
  PRJ-056~ PRJ-058~ PRJ-059~ PRJ-061..065~ PRJ-074~ PRJ-076..081~ UI-012~ UI-032~
T14.17: TRN-001 TRN-004 TRN-014 TRN-031..038
T14.18: AUTO-042 CAB-041 CAB-043..048 CAB-050 CAB-052..054 CAB-056 CAB-058 CAB-060..063 CAB-070 CAB-071
  CAB-073..075 CON-009 CON-039 CON-043..047 CON-050
T14.19: SYS-013 API-055 AUTO-034 PLC-004 PLC-017 PLC-023..025 PLC-040..044 PLC-047 PLC-054
T14.20: UI-053 PART-003
T14.21: CON-015 FLU-002 FLU-005..007 FLU-009 FLU-012..016 FLU-018 FLU-020..022 FLU-024 FLU-025 FLU-028
  FLU-029 FLU-031..033 FLU-035 FLU-036 FLU-038..041 FLU-043 FLU-045..049 PART-037
T14.22: API-054~ EDT-006~ EDT-051~ EDT-054~ MAC-022~ NEWS-026~ NEWS-028~ PRE-002~ PRE-005..007~ PRE-009..015~
  PRE-017..032~ PRE-034..052~ PRE-054..056~ PRE-058..060~
T14.23: HLIB-047 HLIB-004~ HLIB-040~ HPRJ-003..005~ HPRJ-007~ HPRJ-008~ HPRJ-011~ HPRJ-012~ HPRJ-016~ HPRJ-017~
  HPRJ-019~ HPRJ-021..024~ HPRJ-026~ HPRJ-028..031~ HPRJ-033~ HPRJ-034~ HPRJ-038~ HPRJ-043~ HPRJ-045..048~
  HPRJ-051..056~ HPRJ-058..063~ HPRJ-065..074~ HPRJ-076..085~ HPRJ-087..092~ HPRJ-095..097~ HPRT-011~ HPRT-012~
  HPRT-022~ HWS-001..006~ HWS-008~ HWS-010..014~ HWS-017..021~ HWS-023~ HWS-025..043~ HWS-046..049~ HWS-051..053~
T14.24: HDOC-001~ HDOC-006..010~ HDOC-012..015~ HDOC-019~ HDOC-020~ HDOC-022~ HDOC-023~ HDOC-025..037~ HDOC-039..044~ HDOC-046..050~
  HDOC-052..054~ HDOC-056~ HDOC-057~ HDOC-060..062~ HDOC-064~ HDOC-066..075~ HLIB-065~ HLIB-067..069~ HLIB-071~
  HLIB-072~
T14.25: HLIB-024 HLIB-025 HDOC-017~ HDOC-045~ HLIB-009~ HLIB-010~ HLIB-023~ HLIB-028~ HLIB-029~ HLIB-031~ HLIB-032~
  HLIB-038~ HLIB-045~ HLIB-054~ HLIB-055~ HLIB-057~ HLIB-058~ HLIB-060..064~ HPRJ-042~ HPRJ-075~ HPRJ-086~ HPRT-018~
  HPRT-021~ HPRT-029~ HPRT-032~ HPRT-034..036~ HPRT-039~ HPRT-041~ HPRT-043~ HPRT-045~
T14.26: ECA-013~ ECA-027~ ECA-038~ ECA-041..043~ ECA-069~ ECC-009~ ECC-013~ ECC-015~ ECC-022~ ECC-023~ ECC-026..030~
  ECC-034~ ECC-035~ ECC-043..045~ ECF-039~ ECM-002~ ECM-004~ ECM-005~ ECM-008..010~ ECM-012~ ECM-013~ ECM-015..017~
  ECM-019..022~ ECM-024..028~ ECM-030~ ECM-031~ ECM-035..037~ ECM-040..044~ ECM-046~ ECM-048..050~ ECM-052~ ECM-053~
  ECM-056~ ECM-057~ ECM-059~ ECM-060~ ECM-062~ ECM-065~ ECT-030~ ECU-010~ ECU-014~ ECU-015~ ECU-018~ ECU-019~ ECU-021~
  ECU-022~ ECU-029~ ECU-032~ ECU-034~ ECU-036~ ECU-052~ ECU-056~ ECU-061~
T14.27: ECA-064
T14.28: MFG-020 BLD-001~ BLD-006..009~ BLD-012~ BLD-014~ BLD-020~ BLD-022..025~ BLD-028~ BLD-029~ BLD-032..039~
  BLD-041~ BLD-042~ BLD-044..051~
T14.29: MCP-004..008~ MCP-011~ MCP-012~
T14.30: CLD-001..013 CLD-016..026 NEWS-031 SYS-016 UI-026
T14.31: CLD-051..059 CLD-029~ CLD-030~ CLD-038..044~ CLD-046~ CLD-060~ CLD-061~ CLD-064..067~ CLD-070~ CLD-072~
  CLD-074~ CLD-075~ CLD-078~ CLD-080~ CLD-082~ DEV-012~ MD-006~ PART-038~
T14.32: CLD-015 ECA-017 HWS-044 SYS-018..034 AUTO-009~
T14.33: SYS-010
T14.35: ECA-015 MFG-044 P3D-047~ P3D-048~
```
