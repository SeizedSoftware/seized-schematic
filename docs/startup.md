# The startup file

Seized Schematic reads a startup file before anything else ([ADR-0182](adr/0182-startup-configuration.md)): the
file beside the program named after it (`seized-schematic.ini` beside `seized-schematic`), or the one
`-startup FILE` names on the command line. [`seized-schematic.ini.sample`](../crates/seized-schematic/seized-schematic.ini.sample)
is a commented example to start from.

Its options win over the preferences: a preference the startup file sets shows read-only, with *Set by the startup
file* as its tooltip.

## Format

* One token per line. An option starts with `-`; its value is the next line (unless that starts with `-`).
* Empty lines, lines starting with a blank and lines starting with `;` are ignored; `#` starts a comment.
* `%NAME%` is the environment variable `NAME`, `%%` a percent sign. A name that is not set stops the start with a
  message naming it.
* Options before `-vmargs` belong to the program, the ones after it to the runtime.

## A batch file or a shortcut

The command line can name another startup file and add options, which win over the file's:

```text
seized-schematic -startup D:\configs\job-worker.ini -showlocation "Worker 2" project.ssch /Frame:3
```

The program's own command line (`/Name:value`, the project, the action) follows as before.

## Options

| Option | Effect |
|---|---|
| `-startup FILE` | (command line) the startup file to read |
| `-data FOLDER` | the workspace: where projects are kept, and what `$(DOCUMENTS)` stands for, so every folder that defaults below the user's documents lies in it ([deployment.md](deployment.md)) |
| `-configuration FOLDER` | the configuration folder (for installations whose own folder is read-only) |
| `-nl de` / `-nl en` | the dialog language |
| `-perspective ID` | the configurator perspective opened at start |
| `-showlocation [ALIAS]` | the workspace, and the alias, in the window title |
| `-consoleLog` | the system messages also on the console |
| `-nosplash`, `-clean`, `-pluginCustomization FILE` | accepted, without effect |
| `-Xss SIZE` | how deep formulas may nest: about 400 levels per MB (`-Xss2m`: 800); 400 without it |
| `-Xms…`, `-Xmx…` | accepted, without effect: memory is requested as needed |
| `-Dconfigurator.connection=…` | the model connection (`file.sscm;mode=read-write`) |
| `-Dconfigurator.global_resource_path=…` | the global resource root |
| `-Dconfigurator.pause_calculation=true` | a button pausing recalculation in a component's properties |
| `-Dconfigurator.server_port=7171` | serve the web configurator on this port instead of opening a window ([web-configurator.md](web-configurator.md)) |
| `-Dconfigurator.bind_address=0.0.0.0` | the address of this computer the web configurator listens on; `127.0.0.1` without it |
| `-Dconfigurator.base_models=…`, `-Dconfigurator.session_models=…` | the web configurator's base models and per-session copies |
| `-Dconfigurator.web_model=…`, `-Dconfigurator.web_component=…`, `-Dconfigurator.web_form=…` | the model (without `.sscm`), the project component and its initial form |
| `-Dconfigurator.download_alias=https://…`, `-Dconfigurator.web_app=web`, `-Dconfigurator.idle_seconds=1800`, `-Dconfigurator.max_sessions=50` | the download links' scheme and host, the name in the call URL, the idle time of a session, the number of sessions |
| `-Duser.name=NAME` | the user name the program goes by |
| `-Djobserver.server=…`, `-Djobserver.worker.autostart=true`, `-Djobserver.worker.slots=N`, `-Djobserver.worker.definitions=…`, `-Djobserver.worker.repository=…` | the desktop worker's settings ([job-server.md](job-server.md)) |

A formula nesting deeper than the limit is refused with a message naming `-Xss`.

## Resource paths

An absolute resource path is used as it is. A relative one lies in the global resource root, or, without one, in
the installation folder. Folders are never created by resolving a path.
