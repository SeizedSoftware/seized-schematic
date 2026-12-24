# Configurator: Administration, Installation, Preferences, Model Variables, Runtime Options and Backup

## Overview
This area covers everything an administrator or configurator developer needs to deploy, tune, migrate and protect the Seized Schematic configurator, the rule- and formula-driven engine that generates projects from an engineering model. It defines the supported deployment topologies (single workstation, shared installation, model server with browser front end, job server with workers, background service), the unattended installer, the on-disk layout, the user preference pages, the model-wide "model variables" that bind the model's parameter names to discipline generators, the startup/runtime option mechanism, version-migration steps and backup/restore procedures. The settings documented here are consumed by the generators of the schematic (E-CAD), 3D panel layout, PLC and document disciplines; those generators themselves are specified in other areas.

## Concepts and data model

**Deployment variants**

| Variant | Process model | Model storage | Notes |
|---|---|---|---|
| Stand-alone | One process on one workstation | Model file (single-file container) | Several versions can live side by side in different folders; model file may be opened read-only |
| Shared (client-server) | Application and resources on file shares, one process per workstation | Model file on share, read-only or read-write | Each client has its own startup configuration file and its own local state folders |
| Model server | Stand-alone installation configured as a network service | Folder of base models and folder of per-session models | Serves generated data and form UIs to the web server |
| Web server | Servlet-style HTTP host with the browser application | n/a | Talks to the model server over a TCP port; supports TLS |
| Job server | Stand-alone installation plus job-server feature | Repository folder tree | Watches a folder for job definitions; can run headless / as an OS service |
| Worker | Stand-alone installation plus worker feature | as stand-alone | Executes jobs; separate process or joint process with job server |
| Background (OS) service | Stand-alone installation as a service | as stand-alone | Runs a development-time model and returns target data via a REST interface |

**Configuration layers (lowest to highest precedence)**: built-in defaults < preference pages (per user workspace) < model variables (stored in the model, shared by all users of the model) < startup configuration file options. Where a preference and a startup option cover the same item (worker autostart, worker concurrency) the startup option wins and the preference page shows the startup value.

**Model variable** — name (string, hierarchical path such as Disciplines > ECAD > Schematic generation), value type (string, boolean, integer, enumeration, list, secret), optional default, owning area. Model variables are saved inside the model, are exported/imported as a model-variable file, and are read when generators run (parts-database variables are read at application start).

**Parameter-name binding** — most model variables of the generator groups hold the *name of a parameter*. The user adds a parameter of that name to discipline components; the value of that parameter on a component then drives one attribute of the generated output.

**Resource path resolution** — an absolute local or UNC path is used as is. A relative path is appended to the global resource root (startup option); if no root is configured, it is appended to the installation folder. Folders that do not exist are never created automatically.

**Startup configuration file format** — plain text, one token per line; an option name starts with a dash; an option's value is on the next line; lines beginning with a blank and empty lines are ignored; `#` starts a trailing comment; `;` lines in sample files are comments. Option names are grouped in a section for host-level options and a section for runtime options.

**Environment-variable expansion** — path-like startup option values may contain `%NAME%` references to OS environment variables; `%%` yields a literal percent sign. An unresolvable reference is written to the application log and the application terminates.

**Job-server folder model** — repository folder (base for relative paths), incoming folder, output (success) folder, failed folder, model location, plus optional extra resource folder; job definitions live in a job-definition folder.

**Structure identifier sequence** — an ordered list of identifiers (optionally with multilingual descriptions) that fixes the display order of one structure-identifier kind in generated schematics.

## Requirements

### ECA-001 Minimum platform requirements `[later]`
**Shall:** Seized Schematic shall document and, at startup, optionally check the minimum software and hardware prerequisites of the configurator.
**Details:**
- An ordinary current office PC is sufficient to start; no special graphics hardware is required.
- Prerequisites are published in a dedicated requirements document (OS version, runtime libraries, web-server compatibility for the web variant, supported external E-CAD application versions for generation and for the job worker).
- Supported external schematic/3D-layout application versions are listed per release.
**Acceptance:** A fresh install on a machine without discrete GPU starts and opens the demo model.

### ECA-002 Deployment variant catalogue `[core]`
**Shall:** Seized Schematic shall support the deployment variants listed in the data model and shall derive the specialised variants (model server, web server, job server, worker, service) from the two installer-offered base variants (stand-alone, shared).
**Details:**
- The installer offers only stand-alone and shared installation; model server, job server, worker and service are enabled by additional features and changes to the startup configuration file.
- Stand-alone users can exchange or synchronise models by exchanging model files.
- Shared installation: several model developers edit the same model concurrently without synchronisation; not recommended when project teams are spread over distant sites.
- Web variant: for large user groups at distributed sites; some disciplines may be functionally limited, one-dimensional graph editing is unavailable, and some dialogs are simplified because the front end runs in a browser. Needs a model server reachable over the network; TLS-encrypted communication is possible.
- The background service variant is the runtime host for a model produced in the development environment; it creates target data and returns it over a REST interface.
- The licence terms for internal and external users apply to every variant.
- A symbol legend of the deployment diagrams (installer file, client package, client installer, client configuration file, installation folder, main application, launcher link, startup configuration file, model back end file, plug-in folder, user-data folder, internal administration folder) is part of the administrator documentation.
**Acceptance:** The installer wizard lists exactly stand-alone and shared; enabling the job-server feature on a stand-alone install yields a working job server.

### ECA-003 Stand-alone installation `[core]`
**Shall:** Seized Schematic shall provide a stand-alone installation that is runnable immediately after installation and licensing.
**Details:**
- Wizard steps: choose wizard language, read information page, accept licence agreement, choose variant "stand-alone", choose target folder, choose whether to create a start-menu entry and/or desktop icon, confirm summary and install.
- All components live in one folder tree; the plug-in folder and the drop-in folder must sit directly under the installation root.
- Relocating, duplicating or renaming the installed tree (or any part of it) at file-system level is unsupported and can leave the application unusable.
- Several versions can be installed in parallel in separate folders without administrative effort.
- The model file may be opened read-only so that a defined model state is preserved.
- Drawback: team synchronisation of model data becomes laborious.
- Start: via the start-menu entry or desktop icon. Uninstall: via the start-menu uninstall entry of that build.
- A legacy variant with relational-database model storage is discontinued, is not offered for new projects, requires an explicit "show deprecated features" switch on the installer and a dedicated licence, and its administration tool is only installed in that mode; Seized Schematic shall not implement it (documentation only exists for releases up to 2024).
**UI:** installer wizard pages as listed; start-menu entries Start, Uninstall.
**Acceptance:** Install, launch from the start menu, uninstall, and verify the folder is removed.

### ECA-004 Shared (client-server) installation `[later]`
**Shall:** Seized Schematic shall support a shared installation where application files and resources reside on network shares and each workstation runs a locally started client.
**Details:**
- Components may be on one server or split: one file server holds the application with plug-ins (read-only for users, or read-write for administrators); another holds runtime resources (read-write; model file may be read-only or read-write).
- Two phases: (1) server installation, run locally on the server (mapped drives and UNC paths cannot be given in the server installer; copy the setup to the server first), specifying the resource folder; (2) a client setup (shipped in a client-setup subfolder of the application) run on each workstation, which creates a per-client startup configuration file and links to the application on the share.
- Server wizard pages: language, info, licence, variant "shared", target folder, resource folder, summary.
- Create and share the resource folders before installing. UNC paths can later be edited in the startup configuration file; `localhost` always means the machine executing the process.
- On start the client reads plug-ins, drop-ins, features and configuration from the share, creates local caches and stores its settings in its own configuration folder. Client-specific parts of the configuration and workspace folders must always be local, to avoid breaking OS code-trust policies.
- Every client has its own startup configuration file; the workspace and configuration folder options must be set correctly **before** the first start, otherwise the shared configuration is polluted (see repair requirement).
- Each client needs its own licence. Start-up is slower because plug-ins load across the network. Lowest administration effort because data is central.
- Client start: open the launcher link. Client uninstall: via uninstall entry; locally created runtime data must be deleted by hand; server files are removed manually.
- Tuning: memory (see memory requirement).
**Acceptance:** Two clients open the same shared model read-write; each uses its own local workspace.

### ECA-005 Web configurator architecture and installation order `[ext]`
**Shall:** Seized Schematic shall provide a browser-based configurator consisting of a browser UI, a web server and a model server.
**Details:**
- Browser: the UI is rendered and run in the browser window.
- Web server: hosts the web application, serves form-based user interfaces, handles user requests, forwards function calls to the model server and renders results.
- Model server: manages models and data and provides core configurator functions such as command execution.
- The web server and model server may be on the same machine or on different machines; if different, generated files must reside on a file system both can reach.
- On the model-server side the startup configuration file must name a model file, access mode (read-only or read-write), host, port and wait time; the port must equal the one in the web application's descriptor. If both servers share a host, the model-server port must differ from the port clients use to reach the web server.
- Installation order: model servers, then web server, then the web application.
**Acceptance:** With both servers on one host, the browser loads the initial form of the demo model.

### ECA-006 Model server installation `[ext]`
**Shall:** Seized Schematic shall offer two ways to install a model server: a dedicated installer variant and conversion of a stand-alone install by editing its startup configuration file.
**Details:**
- Preconditions: a folder with the base models and a folder for generated (per-session) models exist.
- Variant 1 wizard pages: language, info, licence, variant "model server", server port (identical to the web application's port value), base-model folder (holds the model files served), session-model folder (one model file per session), target folder, shortcuts, summary.
- Variant 2: perform a stand-alone installation, untick "start after install" and "open feature-release list", finish; then append three options to the startup configuration file: server port (example 7171), absolute base-models folder, absolute session-models folder.
- The port must match the web application's descriptor. Base-model folder is mandatory; paths use forward slashes; the model named in the web descriptor is given without file extension, including the system model. Session-model folder is mandatory.
- Resources required by the model must be provided and configured on the model server host.
**Acceptance:** Starting the converted install opens the configured port and creates a session file when a browser connects.

### ECA-007 Web server setup and upgrade `[later]`
**Shall:** Seized Schematic shall document or bundle a servlet-capable web server for the web variant and describe how it is configured and upgraded.
**Details:**
- The reference web server is a servlet container; versions must match the supported runtime. Certain host-launcher options in the startup configuration file (disabling workbench autostart, forcing an OS name) prevent the older major version from starting.
- Installation folder of the web apps differs between major version 9 (standard web-apps folder) and version 10 and later (a separate Java-EE web-apps folder).
- Installer pages: HTTP connector port (use a value other than 8080 when sharing the host with the model server), Java VM selection, install folder.
- Configure the service in the monitor tool: Java tab, pick the VM; after every runtime update re-select the VM library path.
- Upgrading: multiple versions can coexist, each as its own uniquely named service which cannot be renamed. To reuse a name, stop the service, delete it with the OS service-control tool from an elevated prompt, reboot, then install the new version.
**Acceptance:** Stop, delete and reinstall the service with a new version, and the web application starts.

### ECA-008 Web application deployment and parameters `[ext]`
**Shall:** Seized Schematic shall package the web application as a deployable archive whose descriptor parameters select the model, the initial form and the model-server endpoint.
**Details:**
- Pre-step: the web server service is stopped (via monitor tool or OS service manager).
- The archive (web-archive format, a zip) ships under the install folder in a web-application subfolder; unpack it into a folder named like the application, edit its descriptor.
- Descriptor parameters: download-link alias URL; model file name without extension (must equal the model-server configuration); project-component path holding the initial form UI; initial form UI id; model-server host; model-server port (must equal model-server configuration); idle time in seconds before session timeout.
- Placeholders to be filled are marked with a to-do comment; the whole comment including delimiters must be replaced by the value.
- Copy the folder into the web server's application folder (per version rule), empty the server's work folder, start the service.
- Call URL form: `http://<host>:<port>/<app>/main`.
**UI:** descriptor file editor (plain text).
**Acceptance:** Entering the call URL in a browser shows the configured initial form.

### ECA-009 TLS for the web server `[later]`
**Shall:** Seized Schematic shall support HTTPS for the web variant using an administrator-supplied signed certificate.
**Details:**
- Preconditions: web server installed on a server; web application and model server on the same server.
- Steps: (1) create a key store and a private key pair with the Java key tool (RSA 4096, validity 712 days, server-auth extended key usage, digital-signature and key-encipherment key usage, DNS subject alternative name, subject fields CN/OU/O/L/C); (2) create a certificate signing request including the SAN; (3) send it to the issuing authority and receive a signed certificate that contains a chain (at least two certificate blocks); (4) import it into the key store under the same alias; (5) replace the server's TLS connector entry with a port-443 connector referencing key store path and password, TLS protocol, no client authentication; (6) restart the service.
- Afterwards the application URL becomes `https://<alias>/web/main`; browsers must be restarted to use the secure connection.
**Acceptance:** The browser reaches the application over HTTPS with a valid chain.

### ECA-010 Job server deployment `[later]`
**Shall:** Seized Schematic shall provide a job server that watches a directory for job definitions and applies them to a loaded model.
**Details:**
- Based on a stand-alone installation with the job-server add-on installed; model storage via model file or archive container.
- Minimum folders: job definitions (also configured as the job-definition directory in settings), successful jobs (job definition and produced data are stored here or in sub-folders), failed jobs (same for failures). An extra resource folder is added if generation needs more resources. Names are free.
- A job server can run as an OS service and headless.
- A job server plus as many as four workers may share one host to create schematics and 3D layouts with the external E-CAD applications; this requires at least four distinct ports for the external application connection (see port registration).
- Job actions: create a new project, instantiate components, execute commands, generate target data.
**Acceptance:** Dropping a job definition into the watched folder produces output in the success folder.

### ECA-011 Worker deployment `[later]`
**Shall:** Seized Schematic shall provide a worker that executes jobs in a process independent of the job server.
**Details:**
- Based on a stand-alone installation with the worker add-on; model via model file or archive container.
- Job server and worker on one machine still run as separate processes that can be stopped and restarted independently.
- The worker cannot run headless at present; any dialog that appears stops the worker.
- Settings on the worker: autostart on application start; job-definition directory (UNC allowed); maximum parallel jobs; e-mail notification.
**Acceptance:** Restarting the worker does not restart the job server.

### ECA-012 Combined job server with worker `[later]`
**Shall:** Seized Schematic shall support a joint-process installation of job server and worker.
**Details:**
- Requires both add-ons. Both run in one process: restarting one restarts the other. Can run as an OS service and headless.
- Same minimum folders as for the job server.
- Startup options needed: job server listening port (e.g. 8686); alias URL for clients; private alias URL for workers; worker listening port (e.g. 8989); worker autostart true; UI language option.
- Alias URL port and job server port should agree so the administration web page can reach the server; they may differ if a reverse proxy sits in between (example: server listens on port 80, alias is the proxy's HTTPS address, and the proxy forwards plain HTTP to port 80).
- Worker settings: job-definition directory (UNC allowed), max parallel jobs, e-mail preferences.
**Acceptance:** With autostart true, a started application begins processing queued jobs without user action.

### ECA-013 TLS for the job server `[later]`
**Shall:** Seized Schematic shall support HTTPS for the job server using a signed certificate.
**Details:**
- Same key store / CSR / import procedure as the web server (subject names refer to the job server), precondition: job server installed on a server.
- Startup options to add: HTTPS enabled (disable-flag false), HTTPS port, plain port, public alias URL (https), private alias URL (http with port).
- Then, in the settings page "Job Server", supply key store file name and password in an HTTPS support section; restart the job server for the secure connection to take effect.
**UI:** Settings > Job Server > HTTPS support: key store file, password.
**Acceptance:** After restart the job server's UI is reachable via https.

### ECA-014 Unattended installation via command line `[core]`
**Shall:** Seized Schematic's installer shall be scriptable via command-line parameters.
**Details:**
- Syntax: installer executable (name carries version) followed by `/Parameter=value` pairs.
- `/SILENT`: no wizard, progress shown for the application and for the licence client; defaults used.
- `/VERYSILENT`: like silent but without progress for the application (licence-client progress still shown).
- `/LANG=de|en`: installer language.
- `/DIR=<path>`: target directory including drive.
- `/SAVEINF=<file>`: write the chosen settings to an inf file.
- `/LOADINF=<file>`: apply settings from an inf file; with silent/very-silent this allows automated mass rollout.
**Acceptance:** Run with a previously saved inf file and `/VERYSILENT`; install completes without UI.

### ECA-015 External ERP connector installation (SAP RFC) `[later]`
**Shall:** Seized Schematic shall support bi-directional ERP communication through a user-supplied SAP connector library.
**Details:**
- Requires the SAP-connection add-on and a recent configurator release.
- The connector library cannot be redistributed; the customer downloads it (version 3.1) from the vendor's support portal with a customer account for the correct OS/architecture.
- The native library from the download must be copied into the add-on's plug-in sub-folder for 64-bit Windows.
**Acceptance:** With the library in place the ERP add-on loads; without it a clear error identifies the missing library.

### ECA-016 Optional features (add-ons) `[later]`
**Shall:** Seized Schematic shall allow optional functions to be installed into an existing installation via a software-update dialog.
**Details:**
- Catalogue: diagnostics add-on (advanced support diagnostics; only used under support guidance); job-server add-on; job-server-worker add-on; schematic-integration-service add-on (navigate from a macro in the external schematic application to the matching discipline component in the configurator); parts-import add-on (advanced import of parts data into an SQL database; support-guided); SAP RFC add-on (see ERP connector).
- Install procedure: start the application, open the "install new software" dialog, choose the update site (all available sites, or the built-in optional-features site; for the parts-import add-on the bundled feature archive), expand the optional-features node, tick the add-on, next (list shown only for confirmation), next, accept licence terms, finish.
**UI:** Help > Install new software: site dropdown, feature tree, licence page.
**Acceptance:** After installing the job-server add-on the job-server perspective is available.

### ECA-017 Seat server connection at the first start `[later]`
**Shall:** Seized Schematic shall need no licensing after installation (SYS-017). Where an installation names a seat server (SYS-018), each workstation shall connect to it at its first start.
**Details:**
- The seat server's address is a company setting, so it is the same for stand-alone and shared installs; in shared installs each workstation takes its own seat and remembers its own bundle.
- Starting the application while holding Shift opens the seat window, also on a workstation that already has a bundle.
- The seat server is set up with separate instructions.
**Acceptance:** Without a seat server the first start asks nothing and every module is available. With one, the first start of each workstation opens the choice of a bundle.

### ECA-018 Installation folder and file layout `[core]`
**Shall:** Seized Schematic shall use a defined folder layout with documented access rights.
**Details:**

| Item | Rights | Content |
|---|---|---|
| main executable | R | start link target |
| startup configuration file | R | options for the launcher |
| configuration folder | RW | platform configuration, user-neutral; belongs to exactly one running instance, so on a client it must be local; pointed to by the configuration option |
| plug-ins folder | R | all plug-ins (analogue of an executable) |
| drop-ins folder | RW | customer plug-ins loaded at start; extension locations with their own plug-in/feature sub-folders |
| workspace | RW | private per user: settings, created documents |
| workspace metadata | RW | preferences, view/editor/perspective positions, recently opened editors |
| resources | RW | discipline content (export files, PLC source files, etc.) |
| db | RW | database files (hybrid installs only) |
| install | RW | auxiliary data for installation and skill use |
| runtime | R | bundled runtime and its executable |
**Acceptance:** A read-only user can launch an install in which only workspace and configuration are writable.

### ECA-019 Preferences dialog behaviour `[core]`
**Shall:** Seized Schematic shall provide a Preferences dialog (Window > Preferences) controlling UI look and behaviour as per-user defaults.
**Details:**
- Tree of categories: General (Application, Wizards, Tables, Representation, Editors, Content types, Console, Perspectives, Keys, Compare/patch), Disciplines (Data sources, ECAD, Media sources), Formulas (Profiling, Formula inspector, Validation), Favorites, Job Server (Worker, E-mail), Logging, Unit Explorer (Project Explorer). The "Formulas" and "Wizards" nodes hold no settings themselves.
- [Restore default values] resets only the displayed category; [Apply] makes changes effective immediately.
- Preferences can be exported/imported (see backup requirements).
**Acceptance:** Change a value, Apply, observe the effect; Restore defaults returns the category's values.

### ECA-020 Application, representation and wizard preferences `[core]`
**Shall:** Seized Schematic shall provide general application, representation and wizard preferences.
**Details:**
- Show used back end in window title (default on): the title bar shows the absolute path of the model file.
- Show application exit confirmation dialog (default on).
- Model import wizard: "All projects are preselected" (default on) preselects every project in the import list.
- Decorators for labels: icons of objects may be overlaid with decorators for properties, e.g. "belongs to a system library".
- Editor decorators: abstraction layers can be switched on/off as extra icon decorators.
**UI:** pages General > Application, General > Representation, Wizards > Model import, Representation > Decorators, Editors > Decorators.
**Acceptance:** Turn off exit confirmation; closing exits without prompt.

### ECA-021 Table column auto-sizing preferences `[core]`
**Shall:** Seized Schematic shall let users choose when table columns are auto-sized and the preferred maximum width.
**Details:**
- Modes: Off (never); On open (sized once from content present at open — formula results may not yet exist and are then ignored); On refresh (re-sized at every refresh, reacts to changed content; costly with many formulas in parameters).
- Preferred column width: columns wider than the value are first shrunk to it; the freed space is redistributed proportionally to the shrunken columns, the more a column was shrunk the more it regains. Consequence: columns with large content may get more room, short ones relatively little and may truncate.
**UI:** General > Tables.
**Acceptance:** With preferred width 100 px and one 400 px column, the column ends narrower than 400 and wider than 100.

### ECA-022 Colours and fonts preferences `[core]`
**Shall:** Seized Schematic shall let users customise colours and fonts of editors.
**Details:**
- Library/project editors theme: background colours of marked, editable and non-editable fields, font colour, and background colours for fields with validation errors and warnings in the parameter editor, for library and project components.
- Project catalog: colour/font of inactive objects so they are recognisable without the filter.
- Validation editor colours: warning and error colours of input boxes, shared by all editors.
- Template editor colours: colours for specific content kinds and the display of text elements.
**UI:** General > Representation > Colours and fonts; Editors > Validation colours; Editors > Template editor colours.
**Acceptance:** Changing the error colour recolours an invalid field in the parameter editor.

### ECA-023 Editor, content-type, console, perspective, compare and key-binding preferences `[core]`
**Shall:** Seized Schematic shall provide preference pages for editor behaviour, file associations, content types, console, perspectives, comparison and keyboard shortcuts.
**Details:**
- Editors: tab display, system editors, close behaviour, number of simultaneously open editors.
- File assignments: map file extension to default editor; extra editors can be added.
- Content types: assign file types to editors, default encoding.
- Console: display options of the debug console.
- Perspectives: options for opening perspectives.
- Compare/patch: options for file comparison and patch differences.
- Keys: table of command-to-shortcut bindings; any binding can be changed; table is filterable and sortable by column; bindings can be exported as CSV; duplicate bindings are listed per command in a Conflicts view.
**UI:** pages as named under General.
**Acceptance:** Assign a duplicate shortcut; it appears in Conflicts.

### ECA-024 Discipline root folders and temporary project preferences `[core]`
**Shall:** Seized Schematic shall provide discipline preferences for notes folder and temporary project location.
**Details:**
- Root folder for notes: initial search folder for note resources; default `<install>/resources/Notes`; absolute path displayed under the field.
- Temporary project name/location: folder where interim results are kept while project data is being created.
**Acceptance:** Notes dialog opens in the configured folder.

### ECA-025 Data source preferences and connection pool `[ext]`
**Shall:** Seized Schematic shall let administrators configure the data-source resource folder and connection-pool limits.
**Details:**
- Resources folder: initial search folder for data files; default `<install>/resources/DataSources`; absolute path shown below the field.
- Show office-suite quick-starter warnings (default on).
- Pool settings (defaults): initial size 1; minimum size 0; maximum size 3; growth increment 2; maximum idle time 300 s; maximum connection age 28800 s; number of connection attempts 5 before aborting with an error; pause between attempts 1000 ms.
- Log SQL queries for the quality-feedback report (default off): writes warnings and errors to a protocol file for submission to the vendor.
**UI:** Disciplines > Data sources.
**Acceptance:** With max size 3, a fourth concurrent query waits.

### ECA-026 ECAD and media resource-folder preferences and path resolution `[core]`
**Shall:** Seized Schematic shall let users set ECAD macro and media-source folders using the shared resource-path resolution rule.
**Details:**
- Path to ECAD resources: initial search folder for schematic macros; default `<install>/resources/ECAD`.
- Media sources resources folder: default `<install>/resources/MediaSources`.
- Valid forms: absolute local, absolute UNC, relative. Relative = global resource root option + given path; without the option, install folder + given path. Example: root `C:\Users\Public\...\resources` + `Tutorial\Schematic` = that root plus the suffix; root `\\share\resources\` + `Tutorial\Schematic` gives the UNC result.
- Only existing folders are accepted; nothing is created.
**Acceptance:** Entering a relative path resolves against the root and the absolute result is shown.

### ECA-027 External schematic application preferences `[ext]`
**Shall:** Seized Schematic shall provide preferences controlling how the external schematic E-CAD application is driven for schematic generation.
**Details:**
- Application executable: file to launch; not required when only parts-data archives are produced.
- Macro project template (template file): not required for archive-only use; absolute path shown.
- Start API in background at application start (only enabled when executable and template are valid).
- Keep plug/socket text objects: avoid deleting function text of plugs and sockets in generated pages.
- Keep macro boxes in window macros (needed when creating a page with a window macro of several symbol macros for a new part in the parts archive) and in symbol macros (analogue for several window macros).
- Reuse existing project for generation: creating/deleting external projects is slow, so a previously created project is kept; if present, the generator checks the template is unchanged and then deletes only the pages. Side effect: no error if the project is still open in the external application; useful to inspect single pages.
- Convert macros into groups during generation.
- Continue generation on error: faults are skipped (then C# scripts may still run).
- Delete placeholders after generation (requires a recent external application version; incompatible with the integration-service add-on).
- Communication server section (shown when the integration-service add-on is installed): displays the port used between the external application and the configurator.
**UI:** Disciplines > ECAD > external schematic application.
**Acceptance:** With reuse enabled a second generation of the same project deletes pages only.

### ECA-028 Formula tooling preferences `[core]`
**Shall:** Seized Schematic shall provide preferences for profiling, formula inspector and validation behaviour.
**Details:**
- Profiling: enable performance measurement; threshold in ms (default 10). Executions exceeding it are logged to the console with a timestamp, the operation, a duration in ms and the processor name.
- Formula inspector: by default branches not relevant to the result are also computed and displayed greyed. Unticking "inspect non-evaluated conditional branches" marks those branches "Not evaluated". Maximum expansion depth (default 20; 0 = unlimited, may be slow for large formulas).
- Validation: "Observe conditions when checking formula results" (default on); if off, parameter conditions are ignored during evaluation.
**UI:** Formulas > Profiling / Formula Inspector / Validation.
**Acceptance:** With depth 3, level 4 nodes cannot be expanded.

### ECA-029 Favourites, unit explorer and project explorer preferences `[core]`
**Shall:** Seized Schematic shall provide preferences for library favourites and for explorer ordering.
**Details:**
- Use favourite system libraries: all system libraries marked favourite appear under a Favorites category in the New Library dialog and can be pre-ticked in one click.
- Units in alphabetical order; objects in alphabetical order (library catalog sorting).
- Show filter-conflict dialog: raises an error when an active catalog filter prevents certain component types from being shown for synchronisation.
- Project explorer: "Close all editors when another project is selected" — must be off to compare projects.
**Acceptance:** With alphabetical sort on, library units list A–Z.

### ECA-030 Job server and worker preferences `[later]`
**Shall:** Seized Schematic shall provide preference pages for the job server and for workers.
**Details:**
- Repository folder (UNC or local) is the base for relative incoming/output/failed folders and the model location; a UNC path must be readable and writable by job server and all workers; a local path serves only the local workers (limitation shown at start and when job definitions refresh). If unset while relative paths are used, errors occur. Absolute paths are also allowed.
- Worker page: automatic worker start (starts with the application and shows the job-server perspective; jobs whose triggers match start immediately); job-definition folder (UNC allowed); maximum parallel jobs (positive integer). Example: 3 queued jobs, limit 2 -> two run at once, the third afterwards.
- Worker preferences are editable only when the worker is stopped and idle.
- Autostart and parallel-jobs can alternatively be set in the startup file, which overrides the preference and is reflected in the page.
**Acceptance:** Editing worker preferences while a job runs is blocked.

### ECA-031 Job completion e-mail notification `[later]`
**Shall:** Seized Schematic shall e-mail job results from the worker.
**Details:**
- Separate enable flags: send on success, send on failure; each with its own recipients, subject and body; sender is the worker.
- SMTP: connection security None/STARTTLS/SSL-TLS; server (default localhost); port (defaults 25, 587, 465 respectively, overridable); authentication flag with user and password.
**UI:** Job Server > Worker > E-mail preferences.
**Acceptance:** A failed job sends the failure template via the configured SMTP server.

### ECA-032 Logging preferences `[core]`
**Shall:** Seized Schematic shall provide configurable logging sinks and per-subsystem debug output.
**Details:**
- Structure-generator debug output (console): all plug and socket values and every object rejected because its parent type is not allowed or because it would become its own ancestor. Toggle under Logging > User > Structure generator, with one entry per discipline for which structure generation has run.
- Sinks (tabs): log file; rolling log file; OS console; internal console.
- Each sink has an Activated switch and a layout pattern.
- Log file: file name and maximum size.
- Rolling file: directory/pattern/extension; period from per-minute up to weekly; a new file per period containing entries (named by timestamp, e.g. `2022-11-24_14-45.log`); for a custom period a "derive from pattern" string such as `YYYY\MM\dd\hh-mm` builds a folder tree.
- Internal console: buffer size in kB.
- Layout tokens: timestamp with format (ISO-8601 style or custom), component name (last segment), message text.
**Acceptance:** Pattern with the tokens yields `2022-11-24 14:45:09 <SchematicGenerator> Cannot find parameter ...`.

### ECA-033 Model variables: concept, editor, import/export `[core]`
**Shall:** Seized Schematic shall provide a Model variables editor (Model > Model variables) to configure discipline-specific variables per model, with export and import.
**Details:**
- Variables define parameter names and the way external resources are imported.
- Export file extension `.mdv`. Two paths: (a) without the editor open: File > Export > Model > Model Variables exports all current variables; File > Import > Model > Model Variables overwrites all existing variables and stores; (b) inside the editor: toolbar/context-menu Export (selected variables only, including unsaved edits) and Import (only the variables in the file are overwritten; not saved automatically).
- Import option "Reset model variables not contained in the import file to default values".
- Tree branches: Commands, Data sources, Disciplines (global, instance name, sort order, default comment, ECAD with schematic-generation and 3D-layout sub-groups, Mechatronic, Media sources), Placeholders, Quality feedback report, Validation, plus further groups for fieldbus linking, office-document, PLC family (CoDeSys, IEC-61131 IDE-style, STEP 7-style, drive-vendor and TwinCAT-style variables) and others that appear in the overview table.
- Catalogue of variables named in the overview (each stores a value of the type indicated): job-JSON parameter name; default office version (obsolete); global parameter unit name; instance-name parameter; sort-order parameter; default comment; ECAD options (macros only edited externally, parameter unit, create parameters/types/units on demand, manage resources internally); schematic-generation name variables listed in the following requirements; 3D layout angle unit; fieldbus-linker names (outgoing bus device names, start-address formats for inputs/outputs, incoming/outgoing bus line, bit area, location(s), block sizes, I/O assignment, sort order); mechatronic positive-logic flag; media sources internal-resource flag; word-document variables (parameter unit, opening/closing replace tokens, on-demand flags, internal-resource flag); PLC variables (opening/closing tokens for REPLACE variables, remove prefixes, prefixes for external/static/temporary variables, reference-suffix regular expression); CoDeSys-family (unit names, on-demand flags, default values/comments in calls, ENI host URL and folder, project label comment/prefix, nested comment replacement, V3 configuration file name, reference-target parameter name, drive-vendor configuration file name, device-type and item-shortcut parameter names); STEP 7-style (parameter unit, on-demand flags, multi-instance DB number, FB/DB/POU comment and number parameters, compile sequence, empty InOut/Input/Output substitutes); placeholder class limit; support e-mail override; file-system name check.
**UI:** Model variables editor with name/value columns; export, import, save; import dialog with the reset checkbox.
**Acceptance:** Export two variables from the editor, change both, import, only those two revert.

### ECA-034 Command model variable: job parameter from JSON `[later]`
**Shall:** Seized Schematic shall let the model declare the name of a parameter whose value is set from a JSON structure by the job server.
**Details:**
- Variable holds a parameter name; the user adds that parameter to discipline components. The job server fills it from the key-value pairs of the supplied JSON structure.
**Acceptance:** A job with JSON `{"a":1}` sets the component's parameter.

### ECA-035 Obsolete default office version `[later]`
**Shall:** Seized Schematic shall retain an obsolete model variable that selects the default office-suite version for newly created spreadsheet data sources.
**Details:**
- Applies to Excel-type sources; database-file (Access) sources are no longer supported.
**Acceptance:** The variable is shown flagged obsolete.

### ECA-036 Parameter resolution when importing discipline resources `[core]`
**Shall:** Seized Schematic shall resolve parameters of newly added or synchronised discipline resources against a global unit first, then the discipline's unit, creating missing items only if allowed.
**Details:**
- Global parameter unit name (string): the unit searched first; ECAD parameter unit: the unit where discipline parameters live; analogous unit variables exist for each discipline.
- Create parameters on demand (bool): missing parameters are created when resources are added; create parameter types on demand; create parameter units on demand (units containing the referenced parameters).
- Manage resources internally (bool): store newly added resources inside the model (ECAD, and media sources with default false).
- Worked example: global unit "Parameter pool" containing Position; ECAD unit containing Location; creating-on-demand true; component with Position, Location, Page -> Position references the pool's parameter, Location the ECAD unit's, Page is created in the ECAD unit.
**Acceptance:** Reproduce the example and check the three references.

### ECA-037 Discipline structure naming, ordering and default comment `[core]`
**Shall:** Seized Schematic shall provide model variables for the discipline root-project name, component ordering and default comment.
**Details:**
- Instance-name parameter: add the named parameter to a discipline's root component; its value names the discipline root project (example: a string parameter on a schematic component with value "Schematic" results in the root project "Schematic" under ECAD).
- Sort-order parameter: ascending sort of directly subordinate components of one parent; those without the parameter go last (infinite value). The value is evaluated in the mechatronic structure before insertion into the discipline structure, so formulas that reference the discipline structure cannot be used.
- Default comment: text used for every empty comment; displayed only; once a comment is edited it is never overwritten; changing the default affects only empty comments. Multi-line text must be pasted via clipboard.
**Acceptance:** Edit one comment, change the default; only the other comments change.

### ECA-038 ECAD editing flags and macro variant/null handling `[ext]`
**Shall:** Seized Schematic shall support model variables controlling macro editing and generation substitutes.
**Details:**
- Edit macros only externally (bool): ECAD macros are edited only in the external program.
- Macro variant enumeration: how macro variants are labelled — numeric, alphanumeric or mixed; no default.
- Null replacement value: substituted for every null during schematic generation so the run does not abort.
**Acceptance:** A null parameter value generates the replacement text.

### ECA-039 Schematic device-tag and structure parameter-name variables `[ext]`
**Shall:** Seized Schematic shall let the model name the parameters that drive the parts of a device tag and structure identifiers in generated schematics.
**Details:**
- Each variable stores a parameter name; adding a parameter with that name to schematic discipline components makes its value the corresponding attribute: location (site of the device), installation site, function code (identifier), function suffix, function counter, function prefix, higher-level function number (mounting location part), user-defined structure, functional assignment, function designation (device tag for the function), document kind identification (valid values: ampersand and space), page number, sub-page number.
- Project user supplementary fields: a parameter whose name/value pair defines a project-specific user supplementary field.
- Update reports: boolean-valued parameter on schematic-type components controlling report update.
**Acceptance:** A component carrying the code parameter value "K" generates a tag with identifier K.

### ECA-040 Schematic script hooks `[later]`
**Shall:** Seized Schematic shall allow schematic components to run a script after generation, configured through parameter names.
**Details:**
- Script path parameter: value is the absolute script file path with doubled backslashes; on schematic-type components.
- Script arguments parameter: a list of name→value pairs, e.g. `[refreshFS»true,width»35,length»100]`; the script entry takes string and integer arguments, matched by name rather than position. Special argument refreshFS=true synchronises the configurator's internal file system after the script.
**Acceptance:** A script receives width=35 as an integer.

### ECA-041 Window macro representation type, variant and type mapping `[ext]`
**Shall:** Seized Schematic shall support parameters selecting window-macro representation type and variant plus the list of recognised representation types.
**Details:**
- Representation-type parameter (on schematic or 3D-layout components): valid values: multi-line, single-line, pair cross-reference, overview, graphic, panel layout, flow chart, multi-line fluid, topology, functional, planning, function overview fluid.
- Variant parameter: for schematic macros letters A–Z; for 3D layout macros any string, default 1.
- Mapping list: a comma-separated string of localised names listing the representation types in the order of the value list; default is the German-language list of the twelve types.
**Acceptance:** Setting the variant to "B" selects macro variant B.

### ECA-042 Macro parameter structure and property prefix `[ext]`
**Shall:** Seized Schematic shall optionally store the full parameter structure of an imported macro.
**Details:**
- Boolean model variable "write macro parameter structure"; when true, a parameter with the configured name is created when a macro is read; its value is a list of maps describing the macro: its variants, the plug/socket text markers, variables, value sets, representation type and further attributes.
- Property prefix (default `Prop_` (configurable)): prepended to a parameter's name so that the external schematic application treats the parameter value as an object property (example: the company-name property is addressed by the prefix followed by that property's numeric id).
**Acceptance:** Importing a macro creates the structure parameter with a list value.

### ECA-043 Parts database access variables `[ext]`
**Shall:** Seized Schematic shall let the model hold the SQL connection to the parts database used by 3D layout generation and the formula language.
**Details:**
- Four variables: SQL server, SQL catalog (database), SQL user name, SQL password (displayed masked). These contain values, not parameter names.
- Windows authentication: leave user and password empty, enter server (e.g. `Server\SQLEXPRESS`) and catalog. SQL authentication: supply login and password.
- Changes take effect only after application restart (read at start and passed to the external application when it starts). If left empty, the parts database configured in the external application's own options is used.
**Acceptance:** With empty variables the external application's setting is used.

### ECA-044 Parts-data archive generation variables `[ext]`
**Shall:** Seized Schematic shall provide model variables for generating parts-data archives.
**Details:**
- Macro project template name used for the extended archive: only the bundled template is allowed; default is the bundled IEC basic template.
- Parameter names for picture path, part attributes and macro path; the macro-path default is `MacroName` (defaults for the picture-path and part-attribute names are not independently specified; Seized Schematic shall pick distinct defaults).
**Acceptance:** Generating an archive uses the bundled template.

### ECA-045 ECAD image and macro folder variables `[ext]`
**Shall:** Seized Schematic shall provide model variables for the image and macro folders.
**Details:**
- Image folder: initial search folder for schematic images; no default; a relative value is joined to the global resource root; an absolute value overrides root and preference.
- Macro folder: initial macro search folder; no default; relative value = global root + "Path to ECAD macros" preference + this value; absolute overrides.
**Acceptance:** Same macro name found in the folder composed as stated.

### ECA-046 Structure-identifier ordering parameters `[ext]`
**Shall:** Seized Schematic shall let the model define explicit sort orders for each structure-identifier kind in generated schematics.
**Details:**
- Seven variables (function designation, higher-level function number, installation site, user-defined identifier, document kind, functional assignment, location designation). Each names a parameter that must exist on the schematic super-class component (for the function-designation and location-designation lists it is the schematic super class; others the wiring-diagram super class).
- The parameter's result is a list whose items are plain designations or pairs (designation, description).
- Descriptions may be localised: `<language>@<text>;` repeated, terminated by a semicolon, selected by dialog language.
- Resulting table rows: row number, complete structure identifier, structure description, original description, usage, status; designations from the list come first in the given order, then an entry for the empty identifier. For function designations description columns for main and extra fields exist and nested lists describe additional sub-entries.
- Examples: list of '1'..'4' yields rows 1-4 plus the empty-identifier row; list of location designations like 'Mains','24VDC'.
**Acceptance:** List{'3','1'} yields '3' before '1'.

### ECA-047 3D layout angle unit `[ext]`
**Shall:** Seized Schematic shall provide a drop-down model variable choosing degrees or radians for angles in 3D panel layout generation.
**Details:** Values Degrees, Radians.
**Acceptance:** Switching units changes interpretation of the same numeric angle.

### ECA-048 Mechatronic activation logic `[core]`
**Shall:** Seized Schematic shall provide a boolean model variable that makes component activation formulas use positive logic.
**Details:** Determines whether project components are enabled (true) or disabled by the result of the formula. The Mechatronic, Media sources, Placeholders and Quality-feedback branch pages contain no settings of their own.
**Acceptance:** Same formula result toggles enablement when variable flips.

### ECA-049 Placeholder selection class limit `[ext]`
**Shall:** Seized Schematic shall provide an integer model variable limiting how many classes are evaluated when a user manually instantiates an object with a selection formula on a placeholder.
**Acceptance:** With limit 2 only two classes are tested.

### ECA-050 Support request address `[later]`
**Shall:** Seized Schematic shall allow overriding the destination e-mail address of support requests.
**Details:** If unset, or if a developer licence is active, requests go to the vendor support address; otherwise to the configured address.
**Acceptance:** Setting an address redirects the request.

### ECA-051 File system name check `[core]`
**Shall:** Seized Schematic shall validate that the absolute names of discipline components will yield file names within OS limits.
**Details:**
- NTFS: 255 characters per file name, about 4 used by extension and dot; absolute component names (hierarchy depth) should respect this. Components not affecting target documents are unrestricted. The 260-character path limit can be lifted on modern Windows with the long-path registry switch.
- Severity dropdown: Ignore, Warning, Error; default Warning.
**Acceptance:** A 260-character generated name is reported at the chosen severity.

### ECA-052 Version update and migration `[core]`
**Shall:** Seized Schematic shall document and support migrating user data and settings to a new version per deployment variant.
**Details:**
- All variants: export settings from the old version and import into the new; adjust settings of affected disciplines; re-apply startup file changes; copy custom plug-ins to the drop-ins folder; copy resources (adapting an existing export if needed).
- ECAD: copy licence default-setting file when switching external application version; regenerate macros, base project templates and macro-project templates using the matching external application release; synchronise discipline components.
- Job server: install new job-server/worker versions and plug-ins; adapt startup file.
- Windows service: create licence default-setting file; stop and uninstall old service with the supplied uninstall script, run the install script for the new one (both through PowerShell with execution policy bypass).
- Web: install new web server version; unpack the web archive; adjust or import the descriptor; start; import options from the old startup file. The remote-server plug-in is installed automatically from release 2.9.
**Acceptance:** Follow the list for a stand-alone install; user settings reappear.

### ECA-053 Repairing a shared installation `[later]`
**Shall:** Seized Schematic shall provide a repair procedure for a shared installation started without correct workspace and configuration folders.
**Details:** Quit; correct the folder options in the startup file; replace the content of the configuration folder with the archive stored under install/configuration; the stray configuration folder created by the faulty start can be deleted.
**Acceptance:** After repair the shared configuration folder is restored.

### ECA-054 External application connection ports `[ext]`
**Shall:** Seized Schematic shall allow the port(s) used to connect to the external schematic application to be changed and extended.
**Details:**
- The configurator generates inside the schematic application, so generation needs no port (ADR-0223). The ports concern programs that control the application from outside (API-017, API-018).
- The ports are a list in the workstation settings; each running instance takes the first free one, so up to four workers find four ports. Nothing is registered with the operating system.
**Acceptance:** After changing the port generation works on the new port.

### ECA-055 Startup and runtime option mechanism `[core]`
**Shall:** Seized Schematic shall start via a thin launcher that reads host options and runtime options from a startup configuration file or batch invocation.
**Details:**
- Launcher starts the runtime process, forwards runtime arguments (control the VM, e.g. max memory, and application arguments) and host-framework arguments.
- Effective settings can be viewed in Help > About > Installation details > Configuration.
- Two mechanisms: batch file and startup file. Batch supports three styles: name a dedicated file; give all options (a temporary file is generated); name a base file and supplement. Only the launcher-file and workspace options are passed through directly in batch style. Syntax: options one per line joined with the line-continuation character; a leading blank on each line avoids gluing; the last line must not carry it; a leading `@` suppresses the console window.
- Startup file format: see data model; options after the runtime-arguments marker belong to the runtime.
- Examples to ship: file selection by launcher option; generated file with product id, workspace, memory, connection URL, resource path, UI language; base file + additions.
**Acceptance:** A batch invocation naming another startup file starts with its options.

### ECA-056 Host-framework startup options `[core]`
**Shall:** Seized Schematic shall support the following launcher-level options.
**Details:**
- Alternate startup file option: name of file; default is a file next to the executable with the same base name (e.g. `seized-schematic.ini` for `seized-schematic`, `seized-schematic_admin.ini` for `seized-schematic_admin`).
- Clean: forces rebuilding the plug-in cache at every start; needed if plug-ins are copied directly into the plug-in folder.
- Console log: opens a console window showing start-up output (also usable as a launch parameter).
- Workspace folder (default `workspace` next to the executable). Typically combined with the configuration folder; changing both at once causes a class-not-found error, so migrate in two steps (workspace, then configuration).
- Language: user-interface language code language_country, German or English only, for the application, job server and workers; placed after the runtime marker.
- No splash/welcome screen.
- Perspective: id of the perspective always opened regardless of last state; predefined: engineering, project, form UI.
- Plug-in customisation: properties file for plug-in defaults when an alternative application is used.
- Show location: shows workspace path (and optionally an alias) in the title bar.
- Configuration folder: platform configuration location; explicit setting needed when the install folder is not writable (shared installs); in shared installs the server's configuration folder may hold only ini files; if not, delete its sub-folders.
- Runtime marker: mandatory; the model connection URL must always follow.
**Acceptance:** `-showlocation "Alias"` displays alias in title.

### ECA-057 Memory and stack options `[core]`
**Shall:** Seized Schematic shall expose initial heap, maximum heap and thread stack size options.
**Details:**
- Initial memory (MB): initial request to the OS; around 70 MB matches post-boot usage; effect on boot time is negligible compared to cache clearing.
- Maximum memory (MB): should not exceed 50 % of physical RAM; defaults 1536 MB for stand-alone and worker, 1792 MB for job server.
- Stack size (k or m): not needed by default; stack-overflow exceptions indicate it is too low; place below the max-memory option; examples 1m for the web variant, 2m for models with very deep formula nesting.
**Acceptance:** Deep-nested formula evaluates after raising stack size.

### ECA-058 Model connection option `[core]`
**Shall:** Seized Schematic shall support a connection URL option that selects the model back end.
**Details:**
- Value: absolute/relative model-file path, or special selectors. Default: model file in the install's model folder.
- Empty model with system library only: selector "empty".
- File-selection at start: selector "any" — dialog with read-only checkbox; if unticked the model is modified and saved; the previously chosen file is reused next time. Changes made read-only must be exported as library or model file.
- Initial-plus-selection: initial file used again on next start.
- File form: scheme + path + optional options; access mode read-only (default) or read-write; validation on open (true default; outdated).
- Environment variable expansion applies.
**Acceptance:** Selector "empty" starts with only the system library.

### ECA-059 Web server related runtime options `[ext]`
**Shall:** Seized Schematic shall support runtime options for the web variant.
**Details:**
- Base models folder (absolute; mandatory); model-server port; session models folder (absolute; one model file per session); download alias URL (replaces host part of download links).
- All path options accept environment variables.
**Acceptance:** Download link host replaced with alias.

### ECA-060 Form UI startup options `[ext]`
**Shall:** Seized Schematic shall support starting directly into a form UI.
**Details:**
- Options: component path of the project component hosting the form; form id; combined editor option `path#Page:formId`. If all three present only the editor option applies.
- Form UI perspective launcher option.
- Renderer option: choices swing-style, swt-style, all (user selects via menu) or none (default swt-style).
**Acceptance:** With editor option the form opens at start.

### ECA-061 Operational runtime options `[core]`
**Shall:** Seized Schematic shall support the following miscellaneous runtime options.
**Details:**
- User name (default OS login).
- Export archive file name for headless model export.
- Script debug mode on/off.
- Model-kit version holder path: absolute component path plus parameter name holding the model version, enabling automatic project-exchange updates.
- Parts sync with the vendor parts database by part number: terminal descriptors and technical data.
- Console log (runtime variant).
- Global resource root path (disciplines then use relative paths from it).
- Start/stop formula calculation: enables a button in the parameter editor of a mechatronic project component to pause recalculation; while paused edits use previously computed results.
- External E-CAD start timeout (seconds, example 2400): error on expiry.
**Acceptance:** Option enabled shows the button.

### ECA-062 Data source connection overrides `[ext]`
**Shall:** Seized Schematic shall allow runtime options to override connection URL, user, password and default table of a database data-source component.
**Details:** Name pattern: option prefix + absolute path of the data-source component + property. Examples: default table, password, URL (JDBC style), user. Environment variables accepted.
**Acceptance:** Override of URL redirects queries.

### ECA-063 Job server runtime options `[later]`
**Shall:** Seized Schematic shall support runtime options for job server and worker.
**Details:**
- Headless (job server and worker): true runs without UI and then requires a licence file; default false.
- Public alias URL: address where the server is reachable and where UI shows; default is computer name; also fallback for worker registration if no private alias.
- Private alias URL: needed by both on the same host; on different hosts only by the worker; address workers register at and publish created files; recommended for new installs.
- Cleanup days: jobs older are removed; 1-99; default 30; invalid -> default; value shown at end of log.
- HTTPS disable flag; HTTPS port; plain HTTP port.
- Repository folder (same semantics as preference; example job definition with relative incoming/failed/output folders and filter pattern).
- Worker: autostart (case-insensitive true), job-definition folder, max concurrent jobs (1-99; 1 for disciplines that cannot multithread), worker port.
- Licence file path (job server; mandatory when headless); external E-CAD licence file passed on start, plus a flag suppressing the licence dialog.
**Acceptance:** cleanup.days=0 falls back to 30.

### ECA-064 REST-service and debug options for the background service `[later]`
**Shall:** Seized Schematic shall support runtime options for the background service variant.
**Details:** REST service port; temporary projects folder; remote debug channel (socket transport, server mode, no suspend, port).
**Acceptance:** Debugger can attach on the configured port.

### ECA-065 Sample startup file `[core]`
**Shall:** Seized Schematic shall ship a commented sample startup file.
**Details:** Contains pointer comments to the documentation, an optional show-location line, workspace, the runtime marker, model connection (model file read-write with the alternative selector commented), max memory 1536, empty global resource path, commented licence file line and language option.
**Acceptance:** File loads without edits.

### ECA-066 Data backup scope and strategies `[core]`
**Shall:** Seized Schematic shall document and enable backup of model database, resources and user settings.
**Details:**
- Strategies: compress the resource folder (automatable; redundant copies); differential (full + changes since full; restore needs full + latest differential; more space than incremental); incremental (full + changes since last; new folder each time; compact; harder restore); export preferences to a preferences file; export information model to a model file (both scriptable, name files meaningfully).
- A database from an older version must be updated before import.
**Acceptance:** Full cycle restore succeeds.

### ECA-067 Resource folder backup and restore `[core]`
**Shall:** Seized Schematic shall support backup and restore of per-discipline resource folders.
**Details:** Each discipline can have its own folder so several may need backup. Restore: clear existing folders (not empty if the demo model was installed), extract, choosing full path, relative path or no path restoration.
**Acceptance:** Restore reproduces the folder tree.

### ECA-068 Preferences export and import `[core]`
**Shall:** Seized Schematic shall export and import preferences.
**Details:** A new install loads defaults; export first via File > Export > General > Preferences > Export all to a preferences file; import via File > Import > General > Preferences, select file, Import all.
**Acceptance:** Imported settings equal exported.

### ECA-069 Information model export `[core]`
**Shall:** Seized Schematic shall export the entire information model to a database-neutral model file for import into an empty new installation.
**Details:** File > Export > Other > model export; target file; select the root unit and optionally exclude sub-units.
**Acceptance:** Exported then re-imported model compares equal.

### ECA-070 Shared installation upgrade/backup procedure `[later]`
**Shall:** Seized Schematic shall document backup, reinstall and restore for shared installations.
**Details:** Same as stand-alone, but export settings for every user and back up the startup file. Steps: export and back up data; back up startup file; remove old install; install new; restore startup file; restore resources; restore settings per user.
**Acceptance:** Each user's settings restored after reinstall.
