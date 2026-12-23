# ADR-0092: Actions as the automation surface

**Status:** accepted (2026-11-17) · **Spec:** API-006…009, API-058, API-059, AUTO-017; the ribbon's custom
commands (UI-025, UI-028, UI-029) · **Builds on:** ADR-0003 (commands, transactions, actions) · **Needed by:**
T6.25…T6.32 (the settings and property API, scripting, the command line, the action catalogue's actions,
automated processing), T6.34 (plugins)

## Context

ADR-0003 made every user-invokable operation an *action* with a stable string id in an `ActionRegistry`. The
ribbon, the menus, shortcuts and the command line call actions by id. What it left open is what Phase 6 needs to
let scripts, the command line, automated processing and add-ins use the same surface:

* **Overloading (API-006).** The identity of an action is its name plus an overload priority. An add-in or a script
  registers an action under a name that already exists. The higher priority runs, and removing it brings the lower
  one back. Today a second registration of an id panics.
* **The calling context (API-007).** Parameters are named strings, spelled exactly as given. Results go back
  through the same context. A context may also carry an object reference: the project, function, macro box or
  cabinet an action works on. Today handlers receive `&BTreeMap<String, String>`, read-only, so nothing can come
  back.
* **Documentation and discoverability (API-058).** Each action needs a one-line purpose and a parameter table:
  name, description, whether it is optional, its default and its allowed values. The catalogue is generated from
  the registry, so it cannot drift from the code.
* **Channels (AUTO-017).** Not every action is offered everywhere. The matrix names three channels: the command
  line, scripts, and the ribbon customization's predefined commands. Running an action through a channel that
  does not offer it is refused as unsupported.
* **Errors (API-059).** There are three kinds: an operation failure, an invalid or missing argument, and an
  application facility that cannot be created. A failure is reported to the caller and also lands in the system
  messages.

## Decision

* **`ActionContext` replaces `ActionArgs`.** The handler signature becomes
  `Fn(&mut S, &mut ActionContext) -> ActionResult`. A context holds:
  * the named string parameters, case-sensitive;
  * an optional object reference (`ObjectId`);
  * `get`, and `read::<T>(name, &mut T) -> bool`, which leaves the target unchanged and returns false when the
    parameter is missing or does not parse (API-007's read-into-variable);
  * `set`, which adds or replaces a parameter. Results are parameters the action adds, so the caller reads them
    from the context it passed in.

  `RESULT` is the well-known result parameter (API-007, used later by the web service). Contexts are not
  reusable: each call gets a fresh one, and the documentation says so. Running an action changes its context.
  The migration renames the type in every handler and call site in one mechanical commit.
* **Registrations stack by priority.**
  * `register` adds a built-in action at priority 0. A second built-in registration of the same id is still a
    programming error (panic).
  * `register_overload(def, priority, handler)` adds a further registration for an id. A registration with the
    same id and priority replaces the earlier one, as API-006 says.
  * `execute`, `get` and `is_enabled` use the highest-priority registration of an id.
  * `unregister(id, priority)` removes one registration and so restores the next lower.
  * The enable predicate belongs to a registration, so an overload brings its own (API-008). An action without a
    predicate is enabled.
* **An action documents itself.** `ActionDef` gains:
  * `params: &'static [Param]`: name, description, optional, default, allowed values (API-058);
  * `channels: Channels`: command line, script, ribbon customization (AUTO-017).

  The application's area-style actions (`page.new`, `edit.copy`, …) are GUI commands. They keep today's behaviour
  and are offered on every channel. The named automation actions of the matrix (`backup`, `export`, `GetProperty`,
  …), added in T6.25…T6.31, declare exactly the channels the matrix gives them. `execute_via(channel, …)` refuses
  an action its channel does not offer with `ActionError::Unsupported`. Plain `execute` is the GUI path and is
  never refused for its channel.
* **Errors.** `ActionError` gains `InvalidArgument(String)` (missing or bad parameters) and
  `Application(String)` (a facility that cannot be created) next to `Failed`, `Unknown`, `Disabled` and the new
  `Unsupported`. The application's runner writes every error to the system messages as well as the status line
  (API-059). Command-line and script callers get the error back to report or turn into an exit code.
* **The catalogue is generated.** `ActionRegistry::catalogue()` writes Markdown: per action its id, label,
  description, channels and parameter table. `docs/actions.md` is that output for the built-in registry. A test
  fails when the file is out of date (regenerate with `SEIZED_BLESS=1 cargo test -p seized-schematic catalogue`).
  It therefore lists every built-in action (API-058 acceptance).
* **Finding the action behind a button (API-006).** The application records the last action run with its
  parameters. The diagnostics dialog (Ctrl+Shift+F12) shows them. Subscribing to action-start events is part of
  the script and plugin APIs (T6.27, T6.34), which install their listeners through the same runner.
* **Ribbon custom commands (UI-025, UI-028, UI-029).** A custom ribbon command is an action id with a command line
  (its parameters as `/name:value` text, parsed by the same parser as the program's command line) and an optional
  button image file. The Customize and Edit dialogs edit all three. A button runs its action through
  `execute_via(Channel::Ribbon, …)`, so only actions offered for ribbon customization can be bound.

## Consequences

* Scripts (T6.27), the command line (T6.28), automated processing (T6.32) and plugins (T6.34) use one registry and
  one context type. Each later task only adds actions and channels.
* Handlers that only read parameters are unchanged apart from the type name. Handlers that return data now can.
* The catalogue test makes adding an action without documenting it visible in review.
* Overloads are kept in a small sorted list per id, so lookup is a map access plus taking the last element.
