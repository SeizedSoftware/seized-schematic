# ADR-0176: Configurator commands and actions

**Status:** accepted (2026-11-24) · **Spec:** ECC-023, ECM-028, ECU-047, ECU-062 (T11.6) · **Builds on:** ADR-0092
(actions as the automation surface), ADR-0174 (formulas)

## Context

The configurator works through *commands*: atomic operations with an `execute` method, such as generate the
schematic, set a value, or save. Commands are bound to the user interface by *actions*. A selection action is a
context-menu entry with:

* the class it applies to;
* where it is visible (library or project);
* the number of objects it needs selected;
* a popup path.

A sequence action is a table of command calls run in order. An abort-on-error command stops the rest of a chain
once an earlier call failed (ECU-062).

The same command must give the same result whether it is called from a form element, a formula
(`type('<command>').execute(args)`), a script or a job definition (ECU-047).

ADR-0092 made every operation of the program an action in one registry, with parameters, documentation and
channels.

## Decision

* **A configurator command is an action of the registry whose id starts with `config.`.**
  * The ribbon, scripts, the command line and the action catalogue find commands as they find every other action.
    Commands document their parameters there, and they run through the channel of their caller.
  * Configurator sequences run through the Script channel. The spec describes a sequence as a script generated
    from its table, so the Script channel's offer is the configurator's too. Adding a fourth channel would have
    changed every action definition for no difference in behaviour.
  * The first commands are `config.set_value` (component, parameter, value), `config.save` (the model),
    `config.generate` (the schematic, ADR-0175, renamed from `configurator.generate`) and `config.abort_on_error`.
* **Arguments are positional values, mapped onto the command's parameters in order.** A call carries a list of
  values, the way a formula, a form element or a job definition writes it.
  * The first value fills the first declared parameter, and so on. A call with fewer values leaves the optional
    parameters at their defaults.
  * This is how ECU-047's overloads by argument list are served: one command whose trailing parameters are
    optional, rather than several registrations.
  * Values are formula data (ADR-0173). A component is passed as its absolute name, and the command resolves it.
    So the same list gives the same call from every surface.
* **Sequence actions are model objects.** A `config_action` sits in a library. It holds:
  * its display name and popup path;
  * the class it applies to, matched with subclasses;
  * whether it shows in libraries and in projects;
  * the selection count it accepts: `1`, `1..2`, `+` for one or more, and so on.

  Under it, `config_command_call` rows hold a command id and argument formulas, in order.
  * Running the action evaluates each row's arguments on the selected component (`this`), then executes the
    command.
  * A row that fails is recorded and the chain goes on, unless a later row is `config.abort_on_error`. That row
    stops the run if anything before it failed (ECU-062).
  * The commands' changes go into the model's unit of work (ADR-0172). An aborted chain leaves them there for
    the user to see and discard; it does not throw them away silently.
* **Formulas call commands through `type('<command>').execute(args)`.** The formula evaluator gets an optional
  command runner. The application gives one when a formula runs in the workbench. Library-side evaluation has
  none, and a command call there is an error, so evaluating a formula for display never changes the model.
* **`seized-schematic-cli config run <model> <command> [args…]`** runs a command headless on a model file, through
  the same registry and argument mapping, and saves the model if the command changed it.

## Alternatives considered

* **A separate command registry for the configurator.** It would duplicate documentation, channels and the
  command-line plumbing of ADR-0092. It would also make configurator commands invisible to scripts and the ribbon.
* **Overloads as separate registrations chosen by argument types.** ADR-0092's overloads are priorities for
  add-ins replacing an action. Reusing them for signatures would mix two meanings of one mechanism.

## Amendment (T11.49): the command catalogue and the file and library commands

* **The catalogue** (`seized_core::config_action::CATALOGUE`) lists every command ECU-048 names under the
  reference's id (`ecad.*`, `engineering.*` one per requirement, `customizing.*`) with Seized Schematic's id and the
  requirement. Several reference ids map onto one command where one serves both (`ecad.open_project` and
  `ecad.open_all_diagrams` are `config.open_schematic`). Commands not built yet are listed as planned
  (ECU-070, ECU-080, ECU-081, the job server's and the text disciplines' families). A test holds every listed id to
  a registered configurator command.
* **The command browser** (the workbench's Command browser button) shows the catalogue with each command's
  signature, its parameters in order with optional ones in brackets and their defaults, filtered by what is typed.
* **New commands**: `config.copy_files` (sources, destination, overwrite: into a folder or onto a file; an
  existing target is an error unless overwrite is true, and then replaced without asking), `config.zip` (context,
  source, target: a trailing slash zips a folder's contents only; `.zip` appended; a relative target lies in the
  model's folder and needs a context), `config.remove_libraries` and `config.remove_libraries_and_extensions`
  (root, libraries: not-imported ones are ignored, missing ones are an error; the second first removes the
  components extension points inserted from those libraries or the libraries they import), `config.open_resource`
  (project, path relative to the model's folder, opened with the system's program) and
  `config.run_external_script` (a script file's `@start`, the application being the electrical CAD the reference
  calls out to). `config.open` takes `#Page:<id>` after a name, or alone for the selection; `config.save` takes an
  optional object, which is checked and then the whole model saved (the model is one unit of work). Paths are
  absolute or relative to the model's folder.

## Amendment (2026-12-24, T14.26)

* **Actions are edited in the workbench**: name, image, popup path, class, visibility, selection count and the table of
  commands, each command with its arguments. New action on a library or unit makes one.
* **An action may stand in the project catalog's toolbar** besides the context menu. It is offered there while the
  selection fits it.
* **Actions run on every object marked** in a tree, within the selection count they name.
* **Ctrl with a click opens the action instead of running it.** Alt with a click on a command of the table that the
  model holds opens that command's editor, as a link in the properties view does (ECC-032).
