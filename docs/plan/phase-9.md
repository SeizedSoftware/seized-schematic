# Phase 9 Task Plan: Ecosystem

Small, ordered tasks, as in [`phase-8.md`](phase-8.md): each names the requirements it delivers (from
[`../spec/`](../spec/README.md)), the code it touches, what it depends on, and its tests. Tests come from the
requirements' **Acceptance** lines. The roadmap's items P9.1–P9.6 ([`../ROADMAP.md`](../ROADMAP.md)) are spread over
these tasks.

Status: `[x]` done · `[ ]` todo · *(partial)* = the task delivers the named part; the rest is listed in the mapping below.

**Definition of done for every task:** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and
`cargo test` pass; the model gets unit tests, editor behaviour headless `egui_kittest` tests; every exchange format
(AutomationML PLC data, BMEcat, JT, the service API's JSON) gets round-trip or golden-file tests on fixture projects;
every new action a test through the registry with a calling context, and every command-line path a test that runs
`seized-schematic-cli` on a fixture project; every service endpoint an integration test against an in-process server on
a temporary directory, with no network beyond the loopback interface; the web viewer's rules unit tests in `seized-core`
(ADR-0147 decided against a `wasm32-unknown-unknown` build). Architectural decisions get an ADR before the code that depends
on them. Formats we write without a counterpart to test against are recorded in KNOWN-GAPS as not verified against
the receiving tool.

**Core first.** The `[core]` work of this phase is the PLC configuration data exchange handed over by Phase 4
(PLC-039…043): the exchange model, the export checks and the export and import of configuration files. It forms the
vertical slice (T9.1–T9.3). Its `[ext]` remainder (AutomationML details, drives, subdevices, configuration values,
pluggable ports, the action and the API) follows (T9.4, T9.5), then the local `[ext]` importers (ECLASS, T9.6) and the
`[later]` JT format (T9.7). The online services come last (T9.8–T9.15): they are `[ext]`, and each builds on the
self-hostable server of T9.8.

**Split of the cloud area (CLD).** The roadmap names the web viewer, the parts portal, the cloud workspace and data
management for Phase 9 and again for Phase 12 (P12.4). The split follows the spec's tiers: the `[ext]` services
(project data management, cloud parts databases and master data, the parts catalog portal, the cloud parts library and
the web project viewer, CLD-027…050 and CLD-060…082) are built here, with the account model they need (users,
organizations, teams and access tokens on the self-hosted server). The `[later]` platform services (identity
registration and federation, the dashboard and AI assistant, licensing, downloads and the full organization
administration, CLD-001…026) and the mobile machine documentation viewer (CLD-051…059) go to Phase 12 with the other
online services (P12.4).

**Moved out of the roadmap's Phase 9 list:** the engineering configurator (P9.6) is Phase 11, which the spec covers in
full (ECC, ECM, ECT, ECF, ECU, ECS, ECA). Importers for other E-CAD formats (P9.5) are limited to formats with a public
specification: JT (ISO 14306) here; native project formats of other E-CAD programs have no public specification and
are not built.

## Architecture decisions due in this phase

| ADR | Decides | Needed by |
|---|---|---|
| ADR-0144 | PLC configuration exchange: one neutral exchange model built from the project (stations, racks, cards with their single identification, subdevices, bus ports, physical and logical networks, the symbol table), the export checks as a check-run message class over that model, object GUIDs as a stored property assigned on export, the AutomationML AR APC reader and writer in `seized-io` per format version with its gated options, the PLC configuration program list as format entries, and the import as a diff of the model against the project (create, update by GUID or identification, mark for deletion) | T9.1 |
| ADR-0145 | JT: not built until reference files from CAD systems and a JT reader are available to test against; T9.7 stays open, blocked; the refusal names the ADR | T9.7 |
| ADR-0146 | The online services: one self-hostable server crate (`seized-server`, an HTTP JSON API over the project's own stores on a data directory), accounts, organizations, teams and personal access tokens as the minimal identity model, the role and share permission model as one tested function, and one client crate (`seized-cloud`) the desktop application and the command line use; the server's dependencies and how it runs in tests (in-process on the loopback interface) | T9.8 |
| ADR-0147 | The web project viewer: the published form of a project (its pages as SVG drawn by the output drawing code, their texts for the search, the 3D layout as glTF) written by the desktop on publishing; numbered versions on the server, seen and shared as their data-management item; the viewer a static application the server serves (decided against a wasm build: see the ADR); markups stored on the server per project version | T9.14 |
| ADR-0148 | Project storage: items as SHA-256 blobs, streamed transfers, older-format copies through `seized_store::downgrade`, share grants and hashed external links | T9.9 |
| ADR-0149 | Cloud parts databases as whole files in revisions with base-checked uploads and server-side editing through the editor's session; cloud master data schemes as path maps mirrored into write-protected directory schemes | T9.10 |
| ADR-0150 | The cloud parts library: elements (part variants, documents, accessory lists, placements) as rows with draft and released content, one visibility function by role, validation per element, collections and saved filters; the desktop using a collection as a generated read-only parts database | T9.11 |
| ADR-0151 | The parts catalog portal: a server-wide catalog of single-part packages loaded by the operator, its own query syntax, per-account access, download list, feedback and requests on the server, and import through the parts package import with its behaviours | T9.13 |
| ADR-0152 | Viewer markups: the rules as one module, red-linings and green-linings stored per viewer version, notifications as a mail outbox the operator relays, and the 3D area as a hand-written WebGL renderer of the published glTF with a 3 × 3-cell navigation cube | T9.15 |

## Execution order

A **vertical slice** first, so every later PLC task works on a real exported and re-imported configuration:

1. **Slice:** T9.1 (exchange model and checks, ADR-0144) → T9.2 (export) → T9.3 (import). Result: a project with a CPU,
   a card and a networked device passes the PLC checks, exports to an AutomationML file, and imports back into a clean
   project with parts assigned and no duplicates.
2. **PLC exchange extras:** T9.4 → T9.5.
3. **Local importers:** T9.6 (ECLASS) → T9.7 (JT, ADR-0145).
4. **Services:** T9.8 (server, ADR-0146) → T9.9 (project data management) → T9.10 (cloud parts databases and master
   data) → T9.11 (parts library) → T9.12 (library migration) → T9.13 (parts catalog portal) → T9.14 (web viewer,
   ADR-0147) → T9.15 (markups and 3D area).

---

| Task | Title | Requirements | Depends | Code |
|---|---|---|---|---|
| [x] T9.1 | PLC exchange model and export checks (ADR-0144): the exchange model built from a configuration project (stations, racks, positions, cards and their single identification by type designation or description file with object description or index, bus ports, physical and logical networks, the symbol table); the export preconditions for hardware, networks, I/O and racks as PLC/bus check-run messages; the cleanup that copies a physical network name from master to slaves; filling empty data types from identifiers. AC: a card with both description file and type designation exports only the file identification; the PLC checks report a point without symbolic address before export | PLC-039 PLC-040 PLC-017 *(rest)*: UDT symbolic addresses in the address model, PLC-025 *(rest)*: the identifier assigned during AutomationML import | – | core, app |
| [x] T9.2 | PLC data export: the Export PLC data dialog (configuration project, language, configuration program, format, file or directory); the AutomationML AR APC writer with GUIDs assigned and kept, external interfaces for points, all languages of function texts, unique module names, accessory parts with GUIDs, port-specific interconnection, free symbolic addresses; the bus-system property matrix as export preconditions; the options dialog gated by format version; the other bus system name; the per-station files of the classic tool entry. AC: two stations for the classic entry write two files named by station ID; exporting twice keeps the GUIDs; an Ethernet port without bus interface name fails the check; format 1.1 enables configuration values but not drives | PLC-041 PLC-044 PLC-045 PLC-046 NEWS-016 | T9.1 | core, io, app |
| [x] T9.3 | PLC data import: the Import PLC data dialog (format detected from the file, language, the part check option with the copyable list of missing parts); creating and updating stations, cards and points from the file, parts allocated by type designation or description file with index or object description, a plain PLC box with a message when none fits; connection point designations from function templates or ?1…?n; the cross-representation merge of symbolic address, plug and channel designations; devices and points absent from the file marked for deletion with a check listing them; imported symbolic addresses; terminal strips written to and read from the exchange file. AC: a file without designations on a card without a matching part yields points ?1…?n; with the part check on, an unknown order number is listed once and nothing is imported | PLC-042 PLC-043 PLC-024 *(rest)*: imported symbolic addresses, TRM-001 *(rest)*: the terminal strip interchange format | T9.2 | core, io, app |
| [x] T9.4 | Drives, subdevices, configuration values and pluggable ports: the indexed Drive property and the drive device type from part reference data, the drive view of the PLC navigator; up to 12 subdevices with name, position, start addresses and data lengths, the subdevice index of points and ports, addressing from the subdevice's start address; device-specific configuration values through the template identifiers and the "PLC data" user-defined part reference properties; bus ports managed at the superior device; drives in the export when enabled. AC: a motor and a converter on drive 3 are listed under drive 3; two subdevices address their points from their own start addresses; a part with two user properties yields two configuration values without the first prefix; plugged adapter ports appear under the superior device; with export drives off no drive entries appear | PLC-004 PLC-023 PLC-047 PLC-048 PLC-049 | T9.3 | core, io, app |
| [x] T9.5 | PLC exchange by action and API: `plcservice` (export, import with IMPORTMATCH, schematic generation) and the PLC data exchange API. AC: exporting with the AutomationML converter and re-importing with match by ids updates functions rather than duplicating them | AUTO-034 API-055 | T9.3 | app, cli |
| [x] T9.6 | ECLASS (BMEcat) import: BMEcat catalog files read into parts through configurable schemes (ECLASS classification and features to part properties, units through the unit groups, prices and order data), with the add/update behaviour of the parts import. AC: a BMEcat catalog of three articles imports three parts with their ECLASS class and mapped features | PART-039 PART-036 *(rest)*: ECLASS import | – | core, io, app |
| [ ] T9.7 | JT import and export (ADR-0145): JT files of the tessellated subset read as part models and imported into layout spaces like STEP, and written from the 3D export's meshes; `export3D` and `import3d` accept JT. AC: a layout space exported to JT imports back with the same item count; a JT file without tessellated segments is refused with a message. **Blocked (ADR-0145):** no reference JT files or reader to verify against | P3D-047 *(rest)*: JT export, P3D-048 *(rest)*: JT import | – | geom, io, app |
| [x] T9.8 | The self-hostable server and its client (ADR-0146): `seized-server` with its data directory, accounts, organizations, teams and personal access tokens; the four data-management roles and the Edit/Limited/View and Download/View share grants with periods and chain sharing as one permission function; `seized-cloud` and the cloud tab of the desktop client showing the data-management view. AC: from the desktop client the data-management view opens inside the application; a Guest cannot see the "Shared with" panel, a User can but cannot change it; View to a team does not reduce a member's Edit | CLD-027 CLD-028 CLD-029 | – | server, cloud, app |
| [x] T9.9 | Project data management: project archives uploaded (up to 2 GB, overwrite on the same folder, documents and images unpacked), downloaded and opened offline, generated for an older version, published to the viewer, deleted for all grantees; folders and files with the share dialog and time-limited access. AC: two uploads of one project leave only the second; a larger archive is rejected; a project opened after download makes no network calls; moving a folder onto a same-named child is refused; an external link stops working after its end date | CLD-030 CLD-031 CLD-032 CLD-033 CLD-034 CLD-035 CLD-036 CLD-037 | T9.8 | server, cloud, app |
| [x] T9.10 | Cloud parts databases and master data: parts databases created online or uploaded, chosen as the desktop's database source with a local copy, synchronized at start and around parts management; editing parts in the server; master data schemes and directory trees uploaded and synchronized with the comparison dialog. AC: editing a part on the server prompts the client to synchronize on start; uploading through directory settings stores at the root; a scheme with a UNC path is refused; a cloud-only item transferred appears locally as identical | CLD-038 CLD-039 CLD-040 PART-038 MD-004 MD-006 PART-002 *(rest)*: the cloud database as source | T9.8 | server, cloud, store, app |
| [x] T9.11 | Cloud parts library: Designer and User roles and settings; search with saved filters; parts with draft and released states, variants, duplication and discarding; properties by data category; import from parts packages and the catalog; collections; documents; accessory lists and placements; the desktop client consuming collections and uploading parts, library-sourced parts read-only locally. AC: the comma setting shows 1,5; removing a property turns a part to Draft; a shared collection hides Draft parts from Users; editing a library-sourced part locally is blocked; a document name with `?` is rejected | CLD-060 CLD-061 CLD-062 CLD-063 CLD-064 CLD-065 CLD-066 CLD-068 CLD-069 | T9.10 | server, cloud, app |
| [x] T9.12 | Library migration: the four-step dialog migrating a collection into data-management parts databases and master data. AC: a part with Released 1.0 and Draft 1.1 migrates as 1.1 | CLD-067 | T9.11 | server, cloud, app |
| [x] T9.13 | Parts catalog portal: the catalog served by the server with search operators and filters, selectors, the part detail view and macro viewer, the download list, inserting and importing parts with the import types, inserting macros, commercial CSV, DXF and data-sheet downloads, feedback and part requests; the portal in the insert center and part selection, and its search in the parts editor. AC: `valve +fuse -blue` excludes parts with blue and requires fuse; select-all on a 20-row page of 50 yields 20; "Add new only" leaves existing parts untouched; a failed search offers a request with the term filled in; with pre-filtering on the portal icon is absent | CLD-041 CLD-042 CLD-043 CLD-044 CLD-045 CLD-046 CLD-047 CLD-048 CLD-049 CLD-050 DEV-012 PART-007 *(rest)*: the portal search, PART-034 *(rest)*: the portal icon | T9.10 | server, cloud, app |
| [x] T9.14 | Web project viewer (ADR-0147): publishing writes the viewer form; the viewer application with its roles and permissions, display options, full-text search, settings and keyboard shortcuts; projects and versions added, shared and deleted; the offline cache. AC: searching "x1" finds "X1.2"; adding a second version keeps the first in the older-versions list; deleting the latest version makes the previous one current with its markups | CLD-070 CLD-071 CLD-072 CLD-073 CLD-074 CLD-075 CLD-076 CLD-077 | T9.9 | server, viewer |
| [x] T9.15 | Markups and the 3D area: red-lining comments of several elements with the Draft, Review, Approved, Done and Rejected workflow and its notifications, personal defaults and shared text templates; green-lining progress marks; the 3D area with the navigation cube. AC: a non-creator cannot delete a Draft red-lining; rejecting sends one mail to the creator; a team of 101 members cannot be a notification target; a private green-lining is invisible to another Designer; clicking a cube corner gives an isometric view | CLD-078 CLD-079 CLD-080 CLD-081 CLD-082 | T9.14 | server, viewer |

---

## Requirement mapping (machine-checked)

Every CLD requirement is assigned below: to a task, or to the phase that owns it. Every requirement the Phase 3,
Phase 4, Phase 5, Phase 6, Phase 7 and Phase 8 plans handed to Phase 9 is assigned too. Check with
`python3 tools/check_plan.py docs/plan/phase-9.md CLD --inherit docs/plan/phase-3.md "Phase 9" --inherit
docs/plan/phase-4.md "Phase 9" --inherit docs/plan/phase-5.md "Phase 9" --inherit docs/plan/phase-6.md "Phase 9"
--inherit docs/plan/phase-7.md "Phase 9" --inherit docs/plan/phase-8.md "Phase 9"`. A trailing `~` marks the
*remaining part* of a requirement a task only partly delivers.

```
T9.1: PLC-039 PLC-040 PLC-017~ PLC-025~
T9.2: PLC-041 PLC-044 PLC-045 PLC-046 NEWS-016
T9.3: PLC-042 PLC-043 PLC-024~ TRM-001~
T9.4: PLC-004 PLC-023 PLC-047 PLC-048 PLC-049
T9.5: AUTO-034 API-055
T9.6: PART-039 PART-036~
T9.7: P3D-047~ P3D-048~
T9.8: CLD-027 CLD-028 CLD-029
T9.9: CLD-030..037
T9.10: CLD-038 CLD-039 CLD-040 PART-038 MD-004 MD-006 PART-002~
T9.11: CLD-060..066 CLD-068 CLD-069
T9.12: CLD-067
T9.13: CLD-041..050 DEV-012 PART-007~ PART-034~
T9.14: CLD-070..077
T9.15: CLD-078..082
Phase 14 (services: the cloud platform's identities, sign-in and federation, dashboard and AI assistant, settings,
credentials, two-factor authentication, licensing, downloads and organization administration, P12.4; the mobile
machine documentation viewer, P12.4): CLD-001..026 CLD-051..059
```
