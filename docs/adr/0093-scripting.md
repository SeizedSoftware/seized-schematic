# ADR-0093: Scripting

**Status:** accepted (2026-11-17) · **Spec:** AUTO-010…016, API-014, API-015, AUTO-055 *(partial)*, RPT-037
*(rest)* (T6.27) · **Builds on:** ADR-0092 (actions), ADR-0100 (settings and selection), ADR-0101 (engine
library) · **Needed by:** T6.28 (the command line runs scripts), T6.32 (automated processing generates scripts)

## Context

The spec asks for user scripts that:

* run once through a start function with string parameters (AUTO-011);
* call any script-enabled action through a calling context (AUTO-012);
* read and write the user, station and company settings (AUTO-013).

Loaded scripts declare actions, menu items, event handlers and register/unregister hooks through function
attributes (AUTO-014, AUTO-015). They stay registered across restarts until unloaded (AUTO-016). Scripts may use
only a published whitelist of modules, and a script naming another must fail to load with a system message
(AUTO-010, API-014).

Three constraints come from the code:

* Action handlers receive `&mut AppState`. The registry they live in belongs to the egui `App` and is out of their
  reach, so a running script cannot call actions.
* An embedded interpreter's host functions are `'static` closures. They cannot borrow `&mut AppState` for the
  length of a script, and the codebase has no `unsafe`.
* `ActionDef.id` and its strings are `&'static str`, so actions declared at run time need leaked strings (as
  ADR-0100 does for settings).

## Decision

* **Language: Rhai** (`rhai`, with `sync`, `metadata`, `no_custom_syntax`). It is pure Rust and sandboxed by
  default: no file, network or process access unless the host registers it. It has doc-comment metadata on
  functions, and a module resolver the host controls. Scripts are `.rhai` source files.
* **The registry moves into the state.** `AppState.actions` is an `Rc<ActionRegistry<AppState>>`, and
  `AppState::run_action(channel, id, context)` executes through a clone of the `Rc`. Any code holding
  `&mut AppState` can therefore run actions: the App, action handlers and the script host.
  * Registering at run time needs `Rc::get_mut`, which only succeeds when no execution is in flight.
  * Registrations requested while an action runs (Load inside the Load action) are queued, and applied when the
    outermost `run_action` returns.
* **The script host runs scripts on a worker thread.** The main thread keeps `&mut AppState` and serves the
  script's requests over a channel until the script ends:
  * execute an action with a context;
  * get or set a setting;
  * read the selection;
  * write a system message.

  The script thread blocks on each reply, so the run is synchronous, and the UI waits as it does for any long
  action. No reference to the state crosses threads, and a script that calls an action that runs a script nests
  naturally. Rhai's operation limit stops runaway loops, with an error and a system message.
* **Attributes are doc-comment tags** on functions:

  | Tag | Role |
  |---|---|
  | `/// @start` | the start function (AUTO-011) |
  | `/// @action Name` | declares action `Name` |
  | `/// @menu Text` | a menu item |
  | `/// @event startup` / `shutdown` | event handlers |
  | `/// @register`, `/// @unregister` | the hooks |

  * Exactly one `@start` is needed to Run.
  * Load needs at least one declaring tag, and never calls `@start`.
* **Modules: a whitelist.** Scripts are compiled self-contained with a resolver that knows only the whitelisted
  modules, so an `import` of anything else fails at load, before any code runs. The error goes to the system
  messages.
  * The whitelist is Rhai's standard packages plus the host's `seized` API.
  * It is published in `docs/scripting.md`.
* **The script API** (registered as global functions):
  * `execute(name, #{param: "value"})` runs an action through the script channel and returns the context after
    it, results included.
  * `get_bool` / `set_bool`, `get_string` / `set_string`, `get_int` / `set_int` and `get_double` / `set_double`
    take a setting name and an optional index. Project settings are refused (AUTO-013, which leaves them to
    `SetProjectSetting`).
  * `selection()` returns `#{project, pages, objects}` with object ids (API-023).
  * `message(text)` writes a system message, and `print` does too.
* **Running.** `ExecuteScript /ScriptFile:<file> /Param1:… /ParamN:…` binds the parameters in order to the start
  function's parameters, as strings.
  * A missing parameter refuses the run with a system message (AUTO-011).
  * A start function with the single parameter `context` gets the whole calling context as a map instead
    (API-015).
* **Loading.** `RegisterScript /ScriptFile /RegisterAgain` compiles the script, registers each `@action` and
  calls `@register`.
  * A declared action is offered on the command line, to scripts and to ribbon customization, at a priority above
    built-in actions (ADR-0092 overloading). Unloading brings a built-in action of the same name back.
  * A script of the same name already loaded is refused unless `RegisterAgain` is 1. In quiet mode (`/Quiet`,
    T6.28) that is implied.
  * The loaded script files are kept in the indexed user setting `user.scripts.loaded` (ADR-0100) and loaded again
    at start. A script that no longer compiles is skipped with a system message.
  * `UnregisterScript /ScriptFile` calls `@unregister`, removes the script's actions and menu items, and drops it
    from the setting.
* **The UI.** Extras > Scripts has Run…, Load… and Unload… The Unload dialog lists the registered scripts.
  Menu items of loaded scripts appear in that same menu.
* **Labeling schemes (RPT-037).** The action element of a labeling scheme names an action, script-declared ones
  included, run with the scheme's context before the export.

## Consequences

* Every caller that runs actions goes through `AppState::run_action`. Code that holds an `ActionRegistry` itself
  disappears.
* Scripts cannot touch files, the network or processes except through actions, which keeps the whitelist honest.
  Scripts that need more are add-ins (T6.34).
* A script blocks the UI while it runs. Background scripts are not offered.
