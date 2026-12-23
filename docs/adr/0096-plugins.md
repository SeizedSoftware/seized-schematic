# ADR-0096: Plugins

**Status:** accepted (2026-11-18) · **Spec:** API-001…005, SYS-005, UI-054, AUTO-055 *(rest)* (T6.34) ·
**Builds on:** ADR-0092 (actions), ADR-0093 (scripting), ADR-0100 (settings), ADR-0101 (engine library) ·
**Needed by:** T6.39 (further automated actions)

## Context

Add-ins extend Seized Schematic beyond what scripts may do. The spec asks for the following:

* A layered API (API-001):
  * a framework layer: hosting, actions, system messages, settings, scripting;
  * a data model layer: projects, pages, functions;
  * a services layer: backup, reports, labeling, import and export.
* A module lifecycle (API-002). Register says whether the module loads at every start. Unregister, init, GUI init
  (only when a main frame exists) and exit follow. A failure aborts loading with a system message, and no callback
  may open a dialog.
* A naming convention, a template project and "a compiler suffices" (API-003).
* A manager dialog and the `RegisterModule` action (API-004, AUTO-055).
* Add-on packages registered from a descriptor (API-005, UI-054).
* A versioned compatibility contract: a plugin needing a newer API is refused with both versions in the
  message (SYS-005).
* A single logical API thread (API-001).

Constraints from the code:

* The codebase has no `unsafe` code.
* Everything the program does is an action in `AppState.actions` (ADR-0092), and the data model and services are
  reachable through them (`GetProperty`, `SetProperty`, `backup`, `reports`, …, ADR-0100).
* Scripts already reach the host through a small request set: execute an action, get or set a setting, read the
  selection, write a message. Actions they declare are registered at run time above the built-in ones
  (ADR-0093).

The plan left the boundary open: WebAssembly with a versioned interface, or native libraries behind a C ABI.

* **Native dynamic libraries** need `unsafe` to load and call. They crash the host with their own bugs, need one
  build per platform, and Rust has no stable ABI, so every plugin would hand-roll a C interface.
* **WebAssembly components with a JIT (wasmtime)** bring a large compiler into the build and a component-model
  toolchain for plugin authors.
* **WebAssembly core modules in an interpreter (`wasmi`, pure Rust)** are sandboxed: a plugin reaches nothing
  but the imports the host gives it. One `.wasm` file runs on every platform. Rust, C, Zig and AssemblyScript
  compile to it with their standard compilers. `wasmi`'s resumable calls let a plugin's call to the host suspend
  and resume on the calling thread. The cost is interpreter speed, which suits glue code that drives actions.

## Decision

* **A plugin is a WebAssembly core module run by `wasmi`.** It is one `.wasm` file named
  `<Company>.SeizedPlugin.<Name>.wasm` in a folder of its own. A fuel limit per call stops runaway loops with an
  error and a system message.
* **ABI version 1.** Data crosses as UTF-8 JSON in the plugin's linear memory. A pointer and a length come back
  packed in an `i64` (`ptr << 32 | len`).
  * The plugin exports:
    * `memory`;
    * `seized_alloc(len) -> ptr`;
    * `seized_api_version() -> i32`, the API version it was built against;
    * `seized_manifest() -> i64`, the manifest JSON.
  * Optionally it also exports:
    * `seized_on_register`, `seized_on_unregister`, `seized_on_init`, `seized_on_init_gui` and `seized_on_exit`,
      each `() -> i32` with 0 for success;
    * `seized_action(name, context) -> i64`, which takes two pointer/length pairs and returns the result JSON:
      `{"params": {…}}`, or `{"error": "…"}`;
    * `seized_event(name) -> i32`.
  * The host imports two functions from module `seized`:
    * `request(ptr, len) -> i32` takes one JSON request and returns the length of the reply;
    * `take_reply(ptr)` copies that reply into memory the plugin allocated.

  The requests are the script host's: `execute`, `get_setting`, `set_setting`, `selection` and `message`. Scripts
  and plugins share one implementation of them (the framework layer). The data model and the services are reached
  as actions. Their reference is the generated action catalogue (`docs/actions.md`).
* **One API thread.** `request` traps to the host. The calling thread serves the request with the state, stores
  the reply and resumes the plugin. Plugins never run concurrently with the program.
* **The manifest** names the plugin, its version and description, and whether it loads at every start
  (`autoload`, default true; API-002's register answer). It also lists:
  * its actions, with id, label, description and parameters. They are registered above the built-in ones at the
    script priority, and a plugin may override an action;
  * its menu items (label and action), shown in the add-in manager, as the menu items of scripts are shown in
    their dialog;
  * the events it handles: `startup` and `shutdown`, as for scripts.
  A file with several plugins returns a list of manifests (HLIB-073). Native dynamic libraries stay excluded: they
  would run outside the sandbox.
* **Compatibility (SYS-005).** The host offers `PLUGIN_API_VERSION` = 1. A plugin whose `seized_api_version`
  exceeds it is refused before any of its code beyond that export runs, with the message "needs API version N;
  this Seized Schematic offers M". An older version is accepted while the ABI stays compatible. A breaking change
  raises the version and documents the change in `docs/plugins.md`.
* **The lifecycle (API-002).**
  * *Load* (manager or `RegisterModule /register:<file>`) checks the version, reads the manifest, calls
    `on_register` and then `on_init`, registers the actions, and adds the file to the user setting
    `user.plugins.loaded` when it autoloads.
  * *Start* loads the listed plugins and calls `on_init`; plugins that fail are skipped with a system message.
    The desktop application calls `on_init_gui` once its frame exists. The engine library and the command line
    never call it.
  * *Unload* (`/unregister:<name>`) calls `on_unregister` and removes the actions. `/unregisterInternal`
    removes the plugin even when `on_unregister` fails.
  * *Exit* calls `on_exit`.
  * A callback returning non-zero aborts that step with a system message. Plugins have no dialog API, so none can
    open one.
* **Add-ons (API-005, UI-054)** are folders with an `addon.toml` descriptor listing the plugins and scripts they
  bring. `RegisterAddon /path | /installFile` loads them, and `UnregisterAddon` unloads them. A company setting
  names a folder scanned at start for new add-ons.
* **Packaging (API-003).** `plugins/template` is a Rust crate (`cdylib`, target `wasm32-unknown-unknown`) with a
  tiny ABI helper. `docs/plugins.md` shows the build with `cargo` or bare `rustc`.

## Consequences

* Plugins cannot touch files, the network or processes except through actions, as with scripts. A plugin that
  needs more asks for an action to be added.
* The interpreter is slower than native code. Plugins doing heavy computation are not served well. A JIT engine
  can replace the interpreter behind the same ABI.
* Verifications, interactions and XML processors (API-002's other contributions) have no plugin hook yet. They
  become actions or follow when their host features exist.
