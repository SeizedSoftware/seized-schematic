# ADR-0200: Deployment, feature modules and the configuration archive

**Status:** accepted (2026-12-02) · **Spec:** ECA-001, ECA-002, ECA-004, ECA-016, ECA-018, ECA-052, ECA-053, ECA-070,
ECC-047 (T11.61) · **Builds on:** ADR-0005 (settings layers), ADR-0182 (the startup file), ADR-0199 (the job server)

## Context

The reference ships two installers (stand-alone and shared) and derives its server variants by adding features and
editing the startup file. It names a folder layout with access rights, an update site for add-ons, and procedures to
migrate, repair and reinstall that copy folders and export settings user by user.

Seized Schematic is one native program plus `seized-schematic-cli` and `seized-server`. It has no installer of its
own (packages are built per platform), no plug-in cache, and settings in four layers, three of them files below one
configuration folder (`company/`, `station/`, `user/<name>.toml`) beside the rights database and the drop-ins.

## Decision

* **Two base variants, the rest by options.** Stand-alone: program, configuration and workspace on one computer.
  Shared: the program and the model on a share, a configuration folder and a workspace per client, both chosen by the
  client's startup file (`-configuration`, `-data`) before its first start. The job server, its workers and the
  service variant are the same binaries started with other options (ADR-0199); `docs/deployment.md` draws them.
* **Feature modules** (`seized_core::features`): text generation, the form UI editor, the job server, schematic
  generation, 3D layout generation and scripting, each with a company setting `company.features.<module>`. The core
  configurator is no module. A module switched off takes its commands off the ribbon, the menus and the keys
  (`AppState::offers`, checked by `action_enabled` and the ribbon's tab filter) and its pages out of the editors;
  the job server's desktop worker does not start. The job server is off in a new installation, the others on:
  switching it on is "installing the job-server add-on". **The switch shapes the window, it is no entitlement:**
  scripts, the command line and job definitions still run a module's commands, since a headless worker reads the
  same company settings and must not lose the commands its jobs call.
* **Folder layout.** Read-only: the installation (program, its startup file, shipped resources). Written: the
  configuration folder and the workspace, nothing else besides the system's temporary folder. `-data` names the
  workspace and stands for `$(DOCUMENTS)`, so every folder that defaults below the user's documents (projects,
  templates, symbols, macros, forms, plot frames, master data) lies in it. One function chooses the folders from
  the startup options (`state::config_dirs`): the desktop, the start-up self-check and the engine (which reads the
  startup file beside the program that embeds it) use it. Before, the self-check and the engine ignored `-configuration`.
* **One configuration archive** (`seized_io::folder_archive`, `seized-schematic-cli admin backup|restore`): the
  whole configuration folder as one ZIP with a manifest. It serves the version update (back up, install, restore:
  every user's settings return), the shared reinstall (the same for the share's folder), and the repair of a shared
  configuration folder a wrongly started client changed (`restore --replace`: the folder holds exactly the archive
  again). Entries leaving the folder refuse the whole archive before anything is touched.
* **A shared model needs nothing new.** The model file is SQLite; each client's unit of work saves only its own
  changes in one transaction, so two clients editing one model keep each other's saved work. Two clients changing
  the same object: the later save wins, without a warning (KNOWN-GAPS).
* **Prerequisites** are documented, not checked at start beyond the existing self-check (writable folders, rights
  database). The window draws through eframe's default renderer; whether it starts on a computer without a discrete
  GPU depends on the system's driver and was not verified here. `admin demo-model` writes the demo model a new
  installation opens to show it works.

## Alternatives considered

* **Features as plug-ins loaded or not.** The modules are compiled in; unregistering their actions would also take
  them from scripts and job definitions, which the worker variant needs.
* **Exporting settings user by user (settings XML).** It exists (API-026) and stays for exchanging pages, but a
  version update or reinstall needs every layer, the rights database and the drop-ins at once.
* **Leases on shared models as on projects (ADR-0095).** The model's unit of work already keeps concurrent saves of
  different objects apart; locks would add a server-side concern before a real conflict case asks for one.

## Consequences

* A company switches modules on its settings page `Features`, for every user at once.
* Admins move installations with two commands; the procedures in `docs/deployment.md` use them.
* Concurrent edits of one object in a shared model are not detected.
