# ADR-0182: Configuration layers and the startup configuration file

**Status:** accepted (2026-12-02) · **Spec:** ECA-055, ECA-056, ECA-057, ECA-061, ECA-065 (T11.58); the
preference pages of T11.60 and the deployments of T11.61 build on it · **Builds on:** ADR-0005 (settings layers),
ADR-0172 (the model store), ADR-0199 (the job server)

## Context

The reference starts through a launcher that reads a startup file (one token per line, dash options, a runtime
section after a marker) before anything else, and lets a batch file choose another startup file or add options.
Its options set where the program keeps its data, the language, the perspective, the model connection, memory, and
a dozen operational switches. They win over the user's preferences, which show them read-only.

Seized Schematic has settings in four stored layers (company, workstation, user, project), each setting in exactly
one; a value is the stored one or the default. Nothing ranks above a stored value. It starts as one native binary:
there is no virtual machine whose memory a launcher sizes.

## Decision

* **The startup file is read first.** `seized-schematic.ini` beside the executable (its file stem plus `.ini`, so a
  copy named `seized-schematic_admin` reads `seized-schematic_admin.ini`), or the file `-startup FILE` names on the
  command line. A named file that does not exist ends the start; a default one that does not exist means no options.
  Nothing else (settings, configuration folder, plug-ins) is read before it.
* **Its format is the spec's**, parsed by `seized_core::startup`: one token per line; an option starts with `-`;
  its value is the next line when that does not start with `-` (so an option without a value, such as
  `-showlocation` alone, is a flag); empty lines, lines beginning with a blank and lines beginning with `;` are
  ignored; `#` starts a trailing comment. Options before `-vmargs` are host options, after it runtime options
  (`-Xms`, `-Xmx`, `-Xss`, `-Dname=value`).
* **A batch invocation** is the command line: `-startup FILE` picks the base file and every other startup option on
  the command line (in the same dash form) is added after the file's, so it wins. The program's own command line
  (`/Name:value`, T1.27) is what remains once the startup options are taken out.
* **`%NAME%` is expanded** in every value from the environment, `%%` is a percent sign; an unresolved name is
  written to the standard error output and the start ends. The system log cannot hold it: its folder is one of the
  things the startup file decides.
* **Startup options are the top configuration layer**: built-in defaults < preferences (the stored layers) < model
  variables < startup options. `Settings` gains overrides: a value set by the startup file is what every reader of
  that setting gets, a write to it is refused naming the startup file, and the settings page shows it read-only.
  Options map onto the settings they override: `-data` the projects folder, `-nl` the dialog language,
  `-perspective` the configurator perspective, `-Dconfigurator.connection` the model connection,
  `-Dconfigurator.global_resource_path` the global resource root, the worker's options the job server worker's.
* **Options without a setting** are the startup's own: `-configuration` the configuration folder (chosen before the
  settings are read), `-showlocation [alias]` the workspace and alias in the window title, `-consoleLog` the system
  messages also on the standard error output, `-Duser.name` the user name the program goes by, and
  `-Dconfigurator.pause_calculation` the button pausing recalculation in a component's parameters.
* **Memory**: `-Xms` and `-Xmx` are accepted and logged as having no effect: a native program asks the system for
  memory as it goes. **`-Xss` sets how deep formulas may nest**: about 400 levels per MB (measured: 400, 800 and
  3 200 levels fit 1, 2 and 8 MB of stack in a release build), 400 by default. Formulas nesting deeper are refused
  with a message naming `-Xss`, never crash: the parser and the evaluator grow their stack on the heap when they
  come near its end (`stacker`, the crate the Rust compiler uses for the same purpose), so the limit, not the
  thread a formula runs on, decides. Before this, a deeply nested formula aborted the process.
* **Accepted and logged as without effect here**: `-clean` (no plug-in cache), `-nosplash` (no splash screen),
  `-pluginCustomization`, the script debug mode, the model-kit version holder, the licence file, the parts sync
  with a vendor parts database, the external E-CAD start timeout and the headless export archive name, which have
  no counterpart yet; the KNOWN-GAPS row lists them.
* **One resource path rule** (`startup::resolve_resource`): an absolute path is used as is; a relative one lies in
  the global resource root, else the installation folder; folders are never created by resolving. T11.60 moves the
  resource folders of the preferences onto it.
* **A commented sample file** ships as `crates/seized-schematic/seized-schematic.ini.sample`; a test reads it as the
  program does.

## Alternatives considered

* **A fifth stored settings layer for startup options.** Layers are where a setting is stored; a setting lives in
  one. Startup options override settings of every layer and are never written back, which an override map says
  directly.
* **Giving formula threads a larger real stack.** The desktop evaluates formulas on the window's main thread,
  whose stack is fixed when the process starts; only a guard plus a growable stack makes the option behave the same
  everywhere.

## Consequences

* `seized_core::startup` holds the parser, the expansion, the option set and the resource rule;
  `seized_core::config_formula` holds the nesting limit; the desktop applies the startup before it builds its state.
* Settings readers need no change: overrides are inside `Settings::get`.
* A formula deeper than the limit is an error where it used to be a crash, in every program that evaluates formulas.

## Amendment (T11.59): model variables

**Spec:** ECA-033, ECA-035, ECA-048.

* **One catalogue.** `seized_core::config_model_vars::VARIABLES` lists every model variable: its key on the model
  root, its group path in the editor's tree (`Disciplines/Mechatronic`), label, kind (text, boolean, bounded integer,
  choice), default and whether it is obsolete. A value equal to the default is not stored. Variables that features
  had set on their own (the selection class limit, the 3D angle unit, the job parameter from JSON, the support
  address) moved into it; their own setters and the inline controls in the libraries view are gone.
* **The `.mdv` file** is JSON: `{"format": "seized-model-variables", "version": 1, "variables": {key: text}}`. Reading
  refuses unknown keys and values their kind does not take. The editor exports the selected variables as edited
  (unsaved edits included) and imports into the edit without saving: the variables in the file are overwritten, the
  others kept or, with the reset option, set to their defaults. The whole-model commands export every variable and
  import with the others reset, then save.
* **Positive logic** (`config_model.positive_logic`, ECA-048) turns activation formulas from disablers into enablers:
  with it, `true` enables the component and `false` disables it; no formula or a null result is enabled either way.
  `config_component::disabler_result` reads it, so every reader of enablement follows it.
* **Obsolete variables** stay in the catalogue, editable and exported, labelled obsolete in the editor (ECA-035).

### Alternatives considered

* **Keeping each variable with its feature.** Every feature would need its own control, and export and import would
  need to know them all; one table answers the editor, the file and the checks.
* **XML for `.mdv`.** Nothing reads the reference's file; the model exchange file (ADR-0184) and the job server
  already speak JSON here.

## Amendment (T11.60): the configurator's preferences

**Spec:** ECA-019 to ECA-024, ECA-026, ECA-028, ECA-029, ECA-032, ECU-088.

* **Pages, not a second dialog.** The configurator's preferences are pages under `User/Configurator` in the existing
  Settings dialog (Application, Tables, Colours, Disciplines, Formulas, Explorer, Favourites, Logging). Each page
  has a Restore defaults button that resets that page only; a group's context menu still resets everything below it.
  There is no Apply: as everywhere in the Settings dialog, a value takes effect when it is entered, which is what
  Apply would do.
* **Rules in core.** `seized_core::config_prefs` holds the setting keys, the column fitting rule (shrink to the
  preferred width, give the room left back in proportion to what each column lost, never beyond its content), the
  log layout pattern (`%d`, `%d{yyyy-MM-dd HH:mm:ss}`, `%c` the component's last segment, `%m`, `%n`, `%%`) and the
  `#rrggbb` colour text. `config_model::CatalogueOrder` orders catalogues (units first; each group alphabetical or
  as made, ids being time-ordered), `config_formula::Trace::expandable` the inspector's depth (0 unlimited).
* **Resource folders follow the path rule.** The resource root and the notes folder resolve through
  `startup::resolve_resource` (relative: in the global resource path, else the installation folder), and the
  settings page shows each one's absolute result.
* **Every configurator log message names its component** (`log_config(component, …)`), and a log file sink writes
  them laid out by the pattern; a file larger than its limit is moved to `.1`.
* **Shortcut conflicts.** A key may be kept by two commands of one context ("Keep both"); the Conflicts list shows
  it, and such a key runs neither command until one gives it up, so a conflict never runs the wrong command.

## Amendment (T14.27): the rest of the configurator's preferences

**Spec:** ECA-020, ECA-022 to ECA-024, ECA-026, ECA-028, ECA-029, ECA-032, ECU-088.

* **What a condition leaves out is evaluated apart.** The inspector evaluates the other branch of a conditional as
  well and shows it grey. Its errors never reach the result or the error path, its time is not counted, it opens no
  further branches of its own, and it stops after 2,000 nodes: otherwise nested conditions would multiply. With the
  preference off, the branch reads "Not evaluated".
* **Profiling is off the formula's path.** The evaluator keeps names and times per thread; the program writes them to
  the message log between frames and around commands. A formula's time includes what it calls.
* **Three log sinks, one writer.** The log file, the rolling file and the console each have their own layout pattern;
  an empty path or an unticked box switches a sink off. The rolling file's period follows from its name pattern: a new
  name is a new file, so there is no separate period setting to contradict it.
* **The structure is explained from the result.** The debug output lists plugs and sockets and compares what each plug
  asked for with where the component went, so the generator itself carries no debug code. Two components that name each
  other used to vanish from a text structure; now the first gets its parent and the second is reported.
* **A project switch closes only clean editors.** An editor with unsaved changes stays open in both cases, closing
  on a switch and the limit on open editors, because neither is a reason to ask or to lose work.
* **An import reads the file first.** The names come from the file, ticked or not as the preference says; importing
  without looking takes everything, as before.
* **A shortcut may be two keys, one after the other** (`Alt+E Alt+M`). The first key waits: the status bar says so, and
  a second key without a command, Escape or a click ends the wait. It waits only while a command behind it can run. A
  key of its own and the first key of a sequence in the same context are a conflict like two equal keys: the single
  key runs, and the sequences behind it are listed. The configurator's sequences are delivered as defaults: Alt+E,
  then M, P or U, creates a component, parameter or unit; Alt+Shift+Q, then a letter, shows a view.
* **Modifier keys are no keys.** The window reports Alt or Ctrl as a press of its own before the key it is held for;
  shortcuts and their recorder skip those.
