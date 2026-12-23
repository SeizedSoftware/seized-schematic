# Licensing, License Server and System Requirements

## Overview
This area has two halves. The first defines the platform Seized Schematic must run on: operating systems, hardware baseline, runtime components, database back ends, virtualised and server environments, browsers for companion web tools, and the compatibility matrix with third-party engineering systems it exchanges data with. The second covers what remains useful of a classic engineering-suite licensing stack for an open-source tool that does no license enforcement: optional module enablement, named module bundles ("profiles"), user/group rights over those bundles, shared seat servers with failover, offline borrowing, a monitor, and usage logging and reporting. Commercial topics (entitlement codes, activation, hardware binding, dongles, return/transfer of paid licenses) are out of scope. All governance features in the second half are optional administration aids for organisations that want to restrict which modules or profiles their people may start; Seized Schematic itself must run completely without any of them.

## Concepts and data model

### Platform requirement record
A supported-platform statement is a tuple (component, allowed versions, applies-to Seized Schematic release range, status, remark). Status is one of: supported, supported with restriction (remark mandatory), not supported, end of service. Seized Schematic publishes this data as a machine-readable compatibility table with every release; the application can read the table to warn at startup (see SYS-004).

### Module catalog (optional enablement)
| Entity | Attributes | Rules |
|---|---|---|
| System | name, description, quantity (integer >= 0) | a main product capability set (for example electrical engineering, fluid power, 3D panel layout) |
| Extension | name, kind (language, element/catalog access, add-on, API extension), quantity | depends on at least one System; some extensions (for example a user-interface language) are mandatory components |
| Scope | list of Systems and Extensions with quantities | in an unrestricted installation every module has unlimited quantity and no limits are applied |

### Bundle (profile)
| Attribute | Type | Rules |
|---|---|---|
| name | text | unique per server; editable later |
| kind | enum: static, variable | default when creating is static; may be switched later through the properties dialog |
| content | map module -> count | static bundle: counts are integers 1..available; variable bundle: no count editing, always "all available" |
| origin | enum: default bundle, user bundle | the default bundle contains every module of the scope, always exists, cannot be edited or deleted |
| status | enum: ok, warning, error | warning: bundle references modules that are missing from the standard scope, but may still start; error: referenced required modules are gone, bundle cannot start |
| access list | list of (principal, may-use, may-borrow) | see Rights below |

Semantics:
- **Static bundle**: counts are deducted from the pool of available modules while the bundle is defined. The pool display shows the remaining count. A module cannot be added to another static bundle (or its count raised) when the pool is exhausted. A module inside a bundle is only occupied when a function that needs it is invoked, and stays occupied until the application ends; while unoccupied it is available to other users. A static bundle with missing optional modules can still start; a missing mandatory component (a language) makes it fail.
- **Variable bundle**: adding a module does not reduce the pool. Any number of variable bundles may reference the same module. When a variable bundle is started, all its modules are reserved together; the module with the smallest quantity therefore limits how often the bundle can be started simultaneously. Useful when an add-on has fewer units than the systems that need it.
- Static bundles suit fixed work areas (for example an electrical team and an enclosure team each with its own bundle); variable bundles suit overlapping needs.

### Principal and rights
Principal = user, group or the special "everyone" principal. Each bundle starts with the "everyone" principal allowed to use and borrow. Per principal and bundle: use (allowed / not permitted) and borrow (allowed / not permitted). Newly added principals default to both allowed.

### Seat session
A seat session is (user, computer, bundle, module set, start time, last heartbeat, optional expiry for borrowed sessions). A session is released on orderly application exit, on loss of connection, on computer shutdown, or when the heartbeat timeout expires.

### Usage log record
(event id, timestamp UTC, action, state, user name, internal user id, computer name, bundle, module, counters, source server, expiry of borrow). Used by reports.

## Requirements

### SYS-001 Supported operating systems `[core]`
**Shall:** Seized Schematic shall run on current 64-bit desktop operating systems and publish an explicit list of supported OS families, editions and minimum versions per release.
**Details:**
- Baseline tiers: (1) Windows 10 (22H2 or newer servicing release) and Windows 11, Pro and Enterprise editions, x86-64; (2) mainstream 64-bit Linux distributions on x86-64 (and arm64 when feasible); (3) macOS on current releases as best effort. Windows Home editions are best effort.
- Server operating systems (Windows Server 2019, 2022, 2025 and Linux server distributions) are supported for hosting shared project/master data and the seat server; server variants without a graphical shell ("Core" installations) are not supported for the interactive application, only for headless services if documented.
- The language set the user selects for the Seized Schematic interface must be renderable by the operating system (fonts and locale present); otherwise the application falls back to English and shows a notice.
- Each release states which operating-system releases have reached end of service and removes them from the supported list; the supported list is kept per Seized Schematic release (an older Seized Schematic release stays valid on the OS releases listed for it).
- A "winver"-style About page shows the detected OS name, version and build so users can compare with the published list.
**Acceptance:** Install the release on each listed tier-1 OS and start, open a sample project, save and print to PDF; the About page shows the correct OS build.

### SYS-002 OS build / patch-level compatibility matrix and known-issue notices `[later]`
**Shall:** Seized Schematic shall maintain, with each release, a table of tested OS builds (with their patch identifiers and availability dates) and a remark column for known issues and the fix to apply.
**Details:**
- Rows: OS version/feature release, build number, update identifier, date the update became available. Columns: one per Seized Schematic release the build was tested with, marked supported or blank.
- A remark may reference a known issue per row (for example "application does not start until the licensing client component is updated" or "colours in some dialogs wrong until the OS update is installed"). The same issue text applies to every row it covers.
- Newer OS feature releases that are not yet approved are listed with a status of "not currently approved".
- The table is updated whenever a new monthly OS update is verified; rows older than the OS vendor's end of service are retained but flagged.
- The table is published online and in a machine-readable form that SYS-004 may consult.
**Acceptance:** The shipped compatibility file parses, contains a row with a remark, and the startup check shows that remark when run on the matching build in a test harness.

### SYS-003 Workstation hardware baseline `[core]`
**Shall:** Seized Schematic shall document and honour a minimum and a recommended workstation configuration.
**Details:**
- Recommended configuration: multicore 64-bit CPU (desktop-class 4+ cores, with the SIMD extension level that Seized Schematic's build requires, AVX2 or equivalent on x86-64); 16 GB RAM; 500 GB storage (SSD recommended); discrete GPU from a major vendor with a current driver supporting the graphics API Seized Schematic uses (performance comparable to a mid-range card with at least 4 GB video memory); two monitors of at least 1920 x 1080, with 2560 x 1440 recommended.
- Processors older than roughly ten years commonly lack required instruction sets; the startup check (SYS-004) must detect this and report it clearly rather than crash.
- Minimum configuration (documented, lower than the recommended one) is defined by a tested lowest-spec machine per release; 3D-heavy features (panel layout, harness 3D) state a higher GPU requirement.
- A single-monitor setup works; dialogs and docking must adapt (see the user-interface area).
**Acceptance:** On a machine matching the recommended configuration a 500-page project opens, scrolls and zooms without visible stalls; on a CPU lacking the required instruction set the program exits with the diagnostic from SYS-004.

### SYS-004 Startup environment self-check `[core]`
**Shall:** Seized Schematic shall verify at startup that the machine and its runtime components satisfy the requirements and report any deficiency in a clear, actionable message.
**Details:**
- Checks: CPU instruction-set level; graphics driver and API availability; presence of the embedded web-view component if any feature (sign-in, help, web content) depends on one; supported OS family/version; free disk space for temp and settings directories; ability to write the settings directories; optionally comparison of OS build against the shipped compatibility table (SYS-002).
- Each failed check yields: a short title, what was found, what is required, and a link or instruction to fix. Fatal checks abort startup; others show a dismissible warning and are logged.
- When Seized Schematic runs on a hypervisor, two processor-compatibility options that mask CPU features (the "compatibility for older operating systems" and "compatibility for migration" switches of the Hyper-V virtual-CPU settings) must be off; the diagnostic mentions this when a missing CPU feature is detected on a virtual machine.
- A command-line option runs the checks and prints a report without starting the UI.
**Acceptance:** Launch with a simulated missing web-view component; the program reports it by name and offers the remedy.

### SYS-005 Runtime components and add-in/API compatibility `[ext]`
**Shall:** Seized Schematic shall minimise external runtime dependencies and define a versioned compatibility contract for scripts and add-ins.
**Details:**
- The core application is a self-contained native executable; installers bundle any needed runtime redistributables (graphics runtime, C/C++ runtime) and detect/install missing ones. Setup must show which components it will add.
- The extension API carries a version number. Rules: scripts/add-ins built (compiled) against a newer runtime generation only run on equal or newer Seized Schematic releases; uncompiled/source-level add-ins remain loadable in the release they were written for and all later ones; offline programs that were built against an older generation must be rebuilt once after a major runtime change, and the rebuilt form runs on both the new and the previous releases when documented as such.
- Each release publishes a short "what changed in the extension API" note including required runtime generation.
- Loading an add-in whose declared minimum API version exceeds the host's refuses to load it with a message naming both versions.
**Acceptance:** Load an add-in declaring a too-new API version; it is refused with both versions in the message; an older-version add-in loads.

### SYS-006 Project storage location rules `[core]`
**Shall:** Seized Schematic shall warn against, and where detectable block, keeping multi-user project data in file-synchronisation folders.
**Details:**
- Personal cloud-sync folders (consumer file sync that replicates partially written files) can corrupt projects when several people work on them. When a project or shared master-data directory is detected inside such a folder (known sync-client marker folders or reparse points), Seized Schematic shows a warning before opening for multi-user use and requires explicit confirmation.
- Shared project storage must be a real file share, a local drive, or the project database server of SYS-007; locking semantics must be documented per storage type.
- Network paths must be supported for project, master data and settings directories.
**Acceptance:** Place a project in a folder carrying a sync-client marker; opening it shows the warning and requires confirmation.

### SYS-007 Database back ends for parts, project management and dictionary `[core]`
**Shall:** Seized Schematic shall store parts, project-management and dictionary data in an embedded database by default and optionally in a server database.
**Details:**
- Default: an embedded, single-file database needing no installation and no office suite component (the legacy desktop-database file format is not used).
- Optional server back ends: Microsoft SQL Server (64-bit; the currently supported release lines are 2017, 2019, 2022 and 2025 at their stated cumulative update levels, older lines being dropped as they reach end of support) and, as open-source alternatives, PostgreSQL via native or ODBC driver. SQL Server on cloud-hosted virtual machines is supported.
- For SQL Server the parts management connects over ODBC; supported driver generations are two consecutive major versions (the user may pick between them from a given release on); an older native-client driver is accepted for older releases. The required driver is checked by the startup check when a server database is configured.
- Each Seized Schematic release lists which server-database versions it supports; support by version-and-release is a matrix row as in the platform requirement record.
- 32-bit versus 64-bit mix-ups (a 32-bit office or driver with a 64-bit application) must not be a problem for the embedded default; for ODBC drivers the architecture must match and a mismatch is reported precisely.
**Acceptance:** Create parts, project-management and dictionary databases on the embedded back end and on one server back end; round-trip a sample dataset on each.

### SYS-008 Office-suite independence and spreadsheet interchange `[core]`
**Shall:** Seized Schematic shall not require any installed office suite for its exports and imports.
**Details:**
- Reports and data exchange in spreadsheet format are written and read by Seized Schematic itself (xlsx and csv); any compatible spreadsheet program may open the result.
- No office desktop-database runtime is required.
- Features that deliberately automate an office word processor (for example a configuration-engine discipline that fills word-processor documents) are optional and state the office version they were tested with; those are `[later]` and must be hidden when the office program is absent.
**Acceptance:** On a machine with no office suite, export a report to xlsx and re-import it.

### SYS-009 Unicode user, computer and path names `[core]`
**Shall:** Seized Schematic shall support non-ASCII user names, computer names and file paths everywhere.
**Details:**
- Non-Latin characters (Chinese, Cyrillic, etc.) in user names, computer names, project paths and settings directories must work in the application, the seat server and its tools.
- Seized Schematic handles names as UTF-8 internally and shows them correctly.
**Acceptance:** Run with a user account and share path containing Cyrillic and Chinese characters; open, save and seat-connect succeed.

### SYS-010 Server, virtualised and remote-desktop environments `[later]`
**Shall:** Seized Schematic shall document and test operation on server operating systems, virtual machines and terminal/app-virtualisation farms.
**Details:**
- Interactive operation on a server OS (Windows Server 2022 and 2025; older server releases such as 2016 and 2019 only for hosting the seat server and for project/master data storage in later releases) is supported with the "no Core variant" rule of SYS-001.
- Application-virtualisation platforms (for example Citrix-style published desktops/apps with a stated long-term-service release) are listed per Seized Schematic release; the seat server and seat client components are explicitly not supported inside such farms unless listed.
- Cloud hosting (for example virtual machines on a public cloud) is supported; the documentation states that functionality or performance may deviate there due to the environment and can usually be compensated through VM sizing and the client's connection.
- Remote-desktop sessions: the "borrow license" function (SYS-025) is disabled when running inside a remote-desktop session.
**Acceptance:** Compatibility table includes server and virtualisation rows with footnotes; borrow is disabled in a remote session.

### SYS-011 Companion and third-party integration compatibility matrix `[later]`
**Shall:** Seized Schematic shall publish and enforce, per release, which versions of companion tools and third-party systems it interoperates with.
**Details:**
- Matrix families (rows = Seized Schematic release, columns = partner version): 3D harness and cable design tool; shop-floor manufacturing/wiring guidance suite (including its data-import path from the project export format); web-based parts/project services; terminal-block marking and online engineering tools from a terminal manufacturer (marking tool, web engineer tool, plus version numbers); the configuration-engine module (generator that builds projects from variants) together with its development environment (an Eclipse-family IDE plus a JRE of a stated LTS generation) and its optional web server (Apache Tomcat release lines), with entries per Seized Schematic release; PLC engineering systems used by the configuration engine (Siemens SIMATIC Manager, CoDeSys V3 and V2.1 where V2 supports only structured text and statement-list formats, a Beckhoff-style PLC environment); office products for the word-processing discipline.
- ERP/PDM/PLM connector matrix: Siemens Teamcenter (several numbered releases combined with an EDA gateway version), PTC Windchill (12.x/13.x), PRO.FILE by Revalize (8.x with minimum service pack, 10.x with minimum service pack; some rows not applicable to the harness tool), Dassault Systemes 3DEXPERIENCE (on-premises, year releases). Footnotes carry minimum update or service-pack requirements; "not applicable" cells are explicit.
- Entries are tagged with the Seized Schematic release range; entries for obsolete Seized Schematic releases move to an archive page.
- The application's About/Compatibility page lists the matrix rows relevant to the running release.
**Acceptance:** The compatibility file holds at least one row per family; querying a release returns exactly its supported partner versions.

### SYS-012 Browser-based companion services and data-service version policy `[later]`
**Shall:** Seized Schematic's web companion services shall state supported browsers, project-size limits and the parts-data version window.
**Details:**
- Supported browsers: current Chromium-based browsers (Chrome, Edge) are the tested set; others best effort.
- Project viewer and data-management services work without restriction for projects up to roughly 10,000 pages of average content; larger projects may be slower.
- Parts-data service: serves parts data to the three most recent Seized Schematic platform versions; when a new platform version appears, the oldest supported one loses access. A version-window table is shown in the client.
- Companion services work with a stated range of Seized Schematic releases; the oldest releases' compatibility is "not guaranteed" and the UI recommends upgrading.
- Parts management with a hosted stock-keeping tool is deprecated from a stated release (shown with a deprecation mark in the matrix); a newer release adds a parts-data area to the data-management service.
**Acceptance:** Version-window logic: with three released versions the oldest loses access when a fourth is published (test via the service's version table).

### SYS-013 PLC data exchange standard `[later]`
**Shall:** Seized Schematic shall exchange PLC configuration data with vendor PLC engineering tools via the AutomationML standard.
**Details:**
- Rockwell Studio 5000 Architect (from V3.0), Beckhoff TwinCAT 3 (from build 4024), Logi.CAD 3 and Mitsubishi iQ-Works all offer AutomationML; vendor-proprietary exchange formats for older tool generations are not implemented.
- Simple assignment-list transfers (tabular address/symbol lists) remain available independently of AutomationML.
- Detailed functional content belongs to the PLC area.
**Acceptance:** Export a PLC project to AutomationML and re-import it; export an assignment list as table.

### SYS-014 3D and harness design runtime and hardware `[later]`
**Shall:** Seized Schematic's 3D harness/cable module shall declare its runtime prerequisites and recommended hardware.
**Details:**
- Required runtime: a Direct3D 11-class graphics API (or Vulkan/Metal equivalent on other OSes) and the platform's C/C++ runtime; setup detects and installs missing ones.
- Recommended: dedicated graphics card with at least 4 GB video memory, at least 16 GB RAM, CPU no older than three years.
- The module is a separate installable add-on with its own compatibility entries (SYS-011).
**Acceptance:** Setup on a clean OS installs missing runtimes and reports them.

### SYS-015 Shop-floor server and shared-data hardware `[later]`
**Shall:** Seized Schematic shall document requirements for hosting the web shop-floor/wiring guidance service and shared data.
**Details:**
- Server OS: Windows Server 2022 and 2025 (and Linux equivalent); an older server release needs a specific .NET Framework 4.8 style prerequisite when applicable, translated to the runtime Seized Schematic uses. The latest C++ redistributable is required on Windows.
- Shared-data workstation/server: multicore x64 with AVX2-class instruction set, 8 GB RAM, 500 GB storage.
- Client workstations of the service: same recommended configuration as SYS-003; mobile devices need at least 8 GB RAM and a current GPU, and use a current Chromium-based browser.
- The newest seat client component must be installed where the service checks seats (SYS-023).
**Acceptance:** Deploy the service on a documented minimum server and connect a browser client.

### SYS-016 Network security baseline, proxy and sign-in client `[later]`
**Shall:** Seized Schematic shall require modern TLS for every outbound connection and provide a settings tool for proxy, connectivity test and sign-in behaviour.
**Details:**
- Minimum protocol: TLS 1.2 (HTTP/2 enabled in the OS network stack where required); by default Seized Schematic adopts the operating system's TLS defaults and the user may force a specific protocol only for troubleshooting.
- A small settings tool (also startable directly if the sign-in dialog does not appear) has tabs: **Proxy** (address, port, credentials, bypass), **Connection** (a "Start test" button probing every external web resource Seized Schematic uses, status messages per resource, and an export of the results to CSV for IT/support; link to a service health page), **General** (log file path; log level INFO by default and ALL for diagnosis; embedded browser engine for cloud sign-in with the platform web-view as default and an alternative engine as fallback; option to let the embedded browser use the signed-in OS account for single sign-on; TLS protocol selection).
- Menu commands in the tool: reset settings to defaults, export settings, import settings, delete embedded browser data.
- Changes are normally only needed behind a proxy or when troubleshooting.
- Online activation of anything is not required (SYS-017); this tool concerns optional online services (cloud parts catalog, update checks, optional sign-in).
**Acceptance:** Run the connection test with the network disabled; every resource shows failure and the CSV export contains one row per resource.

### SYS-017 Fully offline operation without activation `[core]`
**Shall:** Seized Schematic shall install and run completely without activation, license keys, hardware dongles, license servers or internet access.
**Details:**
- The reference licensing needs the internet only once for activation and then works offline, but binds a license to computer hardware, OS reinstall, computer rename and virtual-machine moves, and may need a hardware dongle and driver. None of this exists in Seized Schematic: no activation, no hardware binding, no re-hosting, no periodic renewal, no dongle driver.
- Optional online services (SYS-016) must degrade gracefully when offline: features that need them are disabled with an explanation, everything else works.
- The optional governance stack (SYS-018 .. SYS-034) is a separate, switchable layer: with it absent, all modules are available to everyone.
**Acceptance:** On an air-gapped machine, install and use every core feature; no dialog asks for a key.

### SYS-018 Module catalog and optional module enablement `[later]`
**Shall:** Seized Schematic shall let an organisation optionally restrict which modules (systems and extensions) a user may start.
**Details:**
- The catalog (see data model) lists systems and extensions, each with an enabled quantity. With no governance configured, every module is enabled for everyone.
- With a seat server (SYS-022) configured, the client obtains the allowed module set from the server at startup instead of from local policy.
- A local-only mode (single computer) can still use a signed or plain policy file that enables or disables modules, so that an organisation can ship a restricted build without a server.
- Hidden modules disappear from menus; their data in projects is preserved and shown read-only where possible.
**Acceptance:** Disable the 3D panel module via policy; its commands disappear but a project containing 3D data still opens.

### SYS-019 Bundles: kinds, status and semantics `[later]`
**Shall:** Seized Schematic shall support named bundles of modules of kind static or variable with the pool-accounting rules in the data model.
**Details:**
- Default bundle: always present, contains the whole scope, cannot be edited; shown in the pool list; has status ok/warning/error depending on whether its modules are still present in the scope.
- Static bundle (default kind): content deducted from the pool; display of remaining count; cannot exceed available quantity.
- Variable bundle: content not deducted; cannot set a count; all-or-nothing reservation; start limited by the smallest module quantity.
- Status icons: ok, warning (references modules absent from the standard scope; can still start), error (modules no longer available; cannot start).
- Bundle UI: a list of bundles ("Defined bundles") and a pool ("Available systems and extensions"); moving modules between them by double-click or arrow buttons: right arrow adds one unit of the selection, left arrow subtracts one unit and removes the module at zero. Systems and extensions have distinct icons.
- Toolbar and context menu: New, Copy, Edit number of licenses (hidden for variable bundles), Bundle properties (rename; toggle variable), Delete (deletes bundle or removes selected modules), Import, Export, Update (adds new release modules to bundles), Delete unavailable modules.
- Multi-select with modifier keys.
**Acceptance:** Create a static bundle consuming the last unit of a module; adding it to a second static bundle is rejected, while a variable bundle accepts it.

### SYS-020 Bundle administration operations `[later]`
**Shall:** Seized Schematic shall provide create, copy, edit, delete, export and import for bundles.
**Details:**
- **Create**: dialog with name and a "variable bundle" checkbox; then select the bundle, select modules and move them; commit with Apply; push to clients with "Update service". Clients see new bundles after their next connection.
- **Copy**: dialog with new name and variable checkbox; copy is editable afterwards.
- **Edit**: add/remove modules; static bundle number-of-licenses dialog with a count field (max = available; 0 removes the module); properties dialog for name and variable flag.
- **Delete**: only bundles from which no license is currently borrowed should be deleted (warn if sessions exist); removes bundle on Apply.
- **Export**: writes the defined bundles to a bundle file (Seized Schematic's own extension); **Import** reads one, mapping unknown modules to the warning status.
- Edits are staged until Apply; Update service publishes them.
- The default bundle can be blocked for everyone by setting use and borrow to not permitted for the everyone principal (SYS-021), so only custom bundles start the application.
**Acceptance:** Export bundles, delete them, import the file; contents and kinds are identical.

### SYS-021 Bundle rights management `[later]`
**Shall:** Seized Schematic shall let an administrator grant or deny use and borrow rights on each bundle to users and directory groups.
**Details:**
- Tab with: checkbox "Activate rights management" (rights ignored when off); checkbox "Recognise changes in group membership automatically" (default on): membership is resolved when a session starts and cached for 15 minutes; when off, membership is resolved once when the service starts and new users only appear after a service restart; list of bundles; table of principals with columns principal name, Use, Borrow (values Allowed / Not permitted).
- Toolbar: add users/groups (opens the OS or directory picker), remove selected principal, add the "everyone" principal. Added principals get both rights allowed; the values can then be changed per column.
- "Everyone" covers all users inside and outside the directory domain; it is present on every bundle by default. The block-default-bundle procedure removes both rights from "everyone" on the default bundle.
- Cross-domain universal groups are supported when domains have full trust; users from outside the domain need credentials accepted by the server.
- Principals are removed with the remove button followed by Apply.
- Editing an existing group is the same dialog as adding.
- When a user matches several entries, explicit "Not permitted" wins over "Allowed" (Seized Schematic decision; document it).
**Acceptance:** Deny "everyone" on the default bundle and allow one group on a custom bundle; a non-member cannot start, a member can.

### SYS-022 Seat server: concepts, properties and licensed-edition features `[later]`
**Shall:** Seized Schematic shall offer an optional seat server that hands out a limited number of concurrent module sessions to clients.
**Details:**
- Role: distributes concurrent ("floating") seats; recommended on a dedicated server; only one seat server instance per host. Service name is user-visible; a separate reporting service (SYS-031/032) runs independently and may be stopped without affecting distribution.
- Client component: installed with the application, updatable independently, only one client component version per computer, always use the newest; shows the seat/bundle selection dialog and connects to the server.
- Properties page shows: maximum number of computers allowed simultaneously; maximum number of computers that may borrow simultaneously; maximum borrowing period in days; cross-domain usage flag; expiry date of the configured scope if any; connection settings (type, port); monitoring interval; buttons Create report, Borrow, Change password, Monitor.
- Monitoring interval: if a client does not answer within the timeout (for example it crashed), the server releases the seat so another user can take it; the effective delay can reach eight minutes depending on the last heartbeat.
- Feature tiers of the server product (to be mapped to the Seized Schematic edition of the server): bundling, borrowing, cross-domain access in every tier; rights management and failover from the middle tier; event log and reports in the top tier only.
- Seat usage is held only while the network link is active: on link loss, application exit or shutdown the seat is returned automatically.
**Acceptance:** Start N+1 clients on an N-seat server: the last is refused; kill one client and the seat is freed within the monitoring interval.

### SYS-023 Client connection to a seat server `[later]`
**Shall:** Seized Schematic clients shall connect to and disconnect from a seat server.
**Details:**
- Connect: via the seat dialog, enter "server:port" in one field (example form `host:1234`) or use the picker button to choose the server version and fill the required fields; confirmation message on success. Available at first start (initial installation) and from a hidden menu reachable by starting the application with the Shift key held (existing installation).
- A first connection to a new server version may show an error; disconnect once and reconnect.
- Disconnect: dialog lists current server connections; choose one; the seat is returned and the application cannot be used afterwards (unless another source is configured); reconnect later with the connect function.
- When connecting a client previously attached to an older server generation, disconnect first.
- Specifying the port is mandatory from the current server generation on.
**Acceptance:** Connect, run, disconnect; the monitor shows the session appear and disappear.

### SYS-024 Borrowing configuration on the server `[later]`
**Shall:** The seat server shall let administrators define what can be borrowed, by whom and for how long.
**Details:**
- Borrow page: "Number of systems allowed per computer" (default unlimited), list of bundles from the Bundles tab, and per bundle or module: number to borrow, allowed borrowing period, systems per computer. Multi-select allowed. Apply, then Update service.
- Global limits come from the properties page (SYS-022): max borrowing computers, max days.
- Standby servers have their own borrow settings used while they are active.
- Server error categories to log (see SYS-031): cannot borrow, borrow quota of users reached, user quota reached, no systems/extensions available.
**Acceptance:** Set one bundle to a 5-day maximum; a client requesting 10 days is limited to 5 or refused.

### SYS-025 Borrowing workflow on the client, online and offline `[later]`
**Shall:** Seized Schematic clients shall borrow a module set from the seat server for offline use, extend the period and return it.
**Details:**
- Borrowed seats work without a connection until the borrow period ends; afterwards the application cannot run until the user obtains a seat again. The period is capped by the server maximum.
- **Online borrow**: choose "borrow from seat server", enter server:port (or use picker), choose server, serial/scope, duration and bundle(s); Borrow; confirmation, then a check dialog shows the borrow period. Available on first start and from the Shift-start hidden menu.
- **Offline borrow** (no network to the server): the client creates a request file (extension of Seized Schematic's choosing) containing the chosen period, saved to a path; it is sent to the administrator; the administrator creates a confirmation file (SYS-025 admin part below) which the user receives and loads via "Load confirmation file"; the loaded systems and extensions are listed; a check dialog shows the period.
- **Admin confirmation**: on the server's Properties page "Borrow": select request file, choose modules and borrowing period, optional checkbox to ignore rights management (to grant bundles to users not covered by rights); on success shows the path of the confirmation file.
- **Extend**: online: change period and click Extend; offline: create a request file with the "extend borrowed license" choice and process like an offline borrow.
- **Return**: only with a direct connection to the server (command "Return license to the seat server" showing the contents and a Return button). Without a connection, early return is impossible; the seat comes back automatically when the period ends.
- Not available in a remote-desktop session.
- The first connection after a server upgrade may need disconnect/reconnect.
**Acceptance:** Offline borrow via files for 2 days; the app runs disconnected; returning is refused offline and succeeds online.

### SYS-026 Server administration tool `[later]`
**Shall:** Seized Schematic shall provide an administration tool for the seat server.
**Details:**
- Reachable via a desktop shortcut after installation. Number of tabs depends on tier (Properties, Bundles, Borrow, Event log, Rights management, Failover).
- Common controls: Apply (save and keep dialog open), Update service (publish changes to the running service so they appear in clients' selection dialogs), dialog language selector (restart required), Monitor button, Change password.
- **Password**: Change password dialog with Old password (empty when none set), New password and Confirm; afterwards the tool asks for it at every start before allowing changes.
- Standby tool: shows only connection to clients, connection to the primary with a connection test, Borrow settings, password, monitor (not usable until the connection test succeeded), language, update service.
- Operating modes chosen at install: primary or standby.
**Acceptance:** Set a password; reopening the tool demands it; Apply keeps dialog open.

### SYS-027 Seat monitor `[later]`
**Shall:** Seized Schematic shall provide a monitor for current seat usage.
**Details:**
- Built into the administration tool and also installable separately on servers or clients in the same environment; displayed content depends on user permissions, so a separate monitor may show less than the admin tool.
- Tabs: **Users** (connected users with computer names; selecting one shows client version, systems and modules in use), **Licenses** (used and available systems/extensions with bundle names and current assignment; selecting an entry shows its users), **General** (status of the connected server; primary/standby state).
- Controls: refresh interval, language (restart), Create report button (SYS-032).
- Connect: field "name:port" then Enter, or picker with version choice (the port is required for the current server generation; older ones accepted a host name only); Disconnect button.
- Installation: separate installer in the tools directory; shortcut on desktop.
**Acceptance:** Connect, see a client appear in Users, disconnect.

### SYS-028 Failover with a standby server `[later]`
**Shall:** Seized Schematic shall support a primary seat server with a standby server that takes over on failure.
**Details:**
- Both servers must be the same version, in the same directory domain, firewalled for each other, and installed primary first.
- Registration validity: the standby is registered with the primary for 30 days, extended automatically while connected; within the validity the standby may actively issue seats for at most 7 days; if it issues for 24 hours or more a lock period starts during which no synchronisation occurs and it cannot issue seats should the primary fail again; once reconnected and the lock expires, validity is recomputed.
- Failover tab (primary): function drop-down **Switch on** (connect and replicate), **Switch off** (pause replication; connection stays, standby does not issue), **Switch off and sign out from the standby** (primary asks standby to deregister, needs standby reachable; used to replace the standby server); connection type (DNS name or IP) and port to the standby (default distinct from the client port); static IP recommended.
- Standby configuration: its own listening connection and port (must equal the port the primary expects), and connection to the primary (name or IP, same port as set on the primary).
- Changing connection type or server: only when pairing validity is exceeded or empty; steps: set new address on primary, Update service on primary and standby; replacing the standby: switch off and sign out, install the new standby, configure it.
- Status check: Monitor shows primary active with standby name and connection OK, and standby state with primary name.
- Standby logs events while active.
**Acceptance:** Stop the primary: clients reconnect to the standby; after 7 days the standby stops issuing.

### SYS-029 Network ports and firewall `[later]`
**Shall:** Seized Schematic's seat server shall use at most three configurable TCP ports and document the firewall rules.
**Details:**
- Ports by role (defaults chosen by Seized Schematic, not copied): client-to-server, primary-to-standby, reporting; all inbound TCP on the receiving host; no port ranges, no dynamic port negotiation.
- Documentation includes a ready script to create rules (inbound on each port, outbound counterpart on the peer) for the domain and private profiles, plus GUI steps; an allow-rule for the server executables is an alternative.
- Optional diagnostic: enable firewall drop logging, then inspect entries marked DROP for the client's address and port.
- Legacy remote-object interface (DCOM) with dynamic ports is not implemented.
**Acceptance:** With only the three rules present, client, standby and reporting traffic all work.

### SYS-030 Seat server installation, update and version compatibility `[later]`
**Shall:** Seized Schematic shall define installation order, update order and compatibility rules for the seat server and clients.
**Details:**
- Prerequisites: current OS security updates, installer started with administrative rights, firewall ports open, supported OS, TLS 1.2 and HTTP/2 enabled.
- Install: unpack package, run setup (English UI), choose mode primary or standby, connection type automatic (DNS or IP; static IP recommended; with DNS give the FQDN, for example `elmserver.mycompany.com`) and port; shortcut is created.
- Update without removing the old version; existing scope preserved; only software changes. Without failover: install, set connection type and port on Properties, refresh service with Update service and verify services. With failover: check Monitor on both; deactivate primary service (start type disabled) so standby takes over; verify clients appear on standby; update primary; reconnect clients to primary; then update and reconfigure standby.
- Clients first: update all clients to the new generation before the server; a new-generation server only accepts new-generation clients and cannot be downgraded; update briefly interrupts all clients; borrowed seats should be returned or expired before re-activating scope.
- Legacy transports of earlier generations (DCOM) are not carried forward.
- A small data-update tool upgrades only server data instead of reinstalling.
**Acceptance:** Update a primary/standby pair per the sequence with a client connected; no seat is lost beyond the reconnect interruption.

### SYS-031 Usage event log `[later]`
**Shall:** The seat server shall write a per-day usage event log with configurable retention.
**Details:**
- Event log tab: directory (browse button), retention: unlimited, until a given date (older tier), or last N days (files older than N days are deleted, e.g. N = 10 removes the eleventh day's oldest), checkbox to use the reporting service on its port.
- Default retention is 30 days. One file per day, created only on days with events. Files are internal and not format-stable between versions.
- Actions: occupied (in), released (out), borrowed, returned, server start, server stop. On server start/stop events earlier sessions are treated as ended at the stop time.
- State: OK or FAILURE with a coded reason; the log records who acted (server vs user) and a text such as "borrow period expired". Error categories: borrow not possible, borrow quota of users reached, user quota reached, no system/extension available for borrow or use, required system/extension unavailable.
- A standby logs events while it is serving.
**Acceptance:** Run a day of sessions; the daily file holds in/out events with state and the retention setting deletes files older than N.

### SYS-032 Usage report definition and output `[later]`
**Shall:** Seized Schematic shall generate usage reports from the event log according to a user-authored output definition file.
**Details:**
- Create report dialog: output definition file chooser, period group (see SYS-033). Triggered from Properties or the monitor; runs manually or automated (SYS-034).
- Output definition: an XML document with a root element (log file) with attributes: result name, extension, directory (each may contain macros), output encoding (utf8 or utf16; default utf16 little-endian), default date format, default time format, separator (tab default, comma, semicolon). Child sections: head, list, summary, default-bundle summary. A document mixing list and summary types is rejected with "The output definition contains different reports".
- **head**: free text lines (may use macros) and line-spacing (number of blank lines).
- **list** (events): value "action" (default; events caused by actions) or "action_complete" (all licences with and without actions); the older "all" is not supported. Columns: user name, internal user id (server itself = 0; ids reassigned on restart), computer, logged time, action time, action, state, bundle, module, event id (starts at 1 each day, incremented per simultaneous event; sort by time then id in a spreadsheet), changing counter (1 for first start of a seat, 0 for further starts of the same seat), source server (primary/standby), expiry time of a borrow.
- **summary** (bundles) and **default-bundle summary**: value "action" or "action_complete" (the "current" and "all" values are no longer supported). Columns: total issued, total in use, total borrow-issued, total borrowed, total free, bundle, module, source server, plus event id, time and changing counter. Bundle id > 0 means self-defined bundle, 0 means unbundled default; totals can be a placeholder when exact count cannot be determined (static bundle without module column).
- Each column element takes: header text; value (all, or a regular expression, anchored with ^ and $ for exact match; integer filters with a semicolon list or a minus range); format (a time format overriding the default).
- Examples of filters: computer exactly "WS-XY-3"; state OK; totalfree in {0,1} or 0-2.
- Column headers come only from the first block when blocks are combined; both blocks should list the same variables in the same order.
- Output rows are line-by-line and unsorted. Two output types: list (events) and summary (counts).
- **Macros** for name/extension/path: start and end of the listing period (year, month, day, hour, minute, second), moment the function was started (same parts), and for text: server serial number, dongle serial number, version, scope end date, server name with domain, creator name, date, time, time zone, domain, user. Date/time format macros follow common strftime letters: weekday name, short/long month name, locale date and time, day 01-31, hour 24h and 12h, day of year, month 01-12, minute, am/pm, second, week numbers with Sunday or Monday start, weekday number 0-6, 2- and 4-digit year, time zone.
**Acceptance:** Run a list report with a computer filter; only matching rows appear, using the configured separator and encoding.

### SYS-033 Report period and time-zone semantics `[later]`
**Shall:** Report periods shall be interpreted precisely in UTC or local time.
**Details:**
- The server logs in UTC regardless of locale. A Time zone choice: UTC, or Computer time (convert; file contents then use the computer time zone).
- Period options: from/to timestamps; or the last N full days (00:00:00 to 23:59:59 independent of start time); or last N days/hours measured back from the start moment. Evaluation is to the minute: one day is from 00:00:00 to 23:59:59 inclusive, not up to 00:00:00 of the next day, otherwise the first minute of the next day leaks in.
- Example: in a zone at UTC+2, a three-day report started 21.05.2015 02:00:00 with Computer time yields 18.05.2015 00:00:00 through 20.05.2015 23:59:59 and shows times in local zone.
**Acceptance:** Run the example above; boundaries match.

### SYS-034 Report automation by command line `[later]`
**Shall:** Reports shall be creatable unattended through command-line parameters.
**Details:**
- Entry points: the administration tool or the monitor executable; the monitor route requires the reporting service enabled on the event-log tab.
- Parameters (case sensitive): create-report switch; server name and port; output definition file; time zone (UTC or Computer); last-full-days; from; to (format DD.MM.YYYY HH:MM:SS); last-days; last-hours; language (numeric or culture code, e.g. 1031 / de-DE for German, 1033 / en-US for English US; supported: Czech, Danish, German, English, Spanish, French, Hungarian, Italian, Korean, Dutch, Polish, Portuguese (Brazil, Portugal), Russian, Swedish, Chinese (PRC), Japanese; none = last used); read-directly switch (monitor route only) with the directory of the daily log files (default: server's public data directory; not needed on the server itself); silent (no messages).
- Precedence: last-days / last-hours / last-full-days override from / to when both are given.
- When started through the admin tool, the server name parameter is ignored (the local server is used).
- Typical use: one scheduled run per day for last-full-days = 1 (previous day), not before 02:00 in a zone ahead of UTC; no shorter intervals (load); the definition should use the "action_complete" variant to also list seats without actions.
- Two reporting modes: current usage (query via monitor, by bundle or user), long-term usage (historical, automated).
**Acceptance:** A scheduled command with last-full-days=1 produces yesterday's file with correct name macros.
