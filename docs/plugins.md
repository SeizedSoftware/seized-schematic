# Plugins

Plugins extend Seized Schematic with actions, menu items, ribbon commands, verifications, interactions, XML
processors and event handlers written in any language that
compiles to WebAssembly. The design is in [ADR-0096](adr/0096-plugins.md). Scripts ([scripting.md](scripting.md))
are the lighter alternative: Rhai source files that need no compiler. What a plugin contributes besides actions,
menu items and events is designed in [ADR-0220](adr/0220-plugin-contributions.md).

## The three layers (API-001)

| Layer | What it holds | How a plugin reaches it |
|---|---|---|
| Framework | Hosting, actions, system messages, settings, the selection, scripting | The host requests below |
| Data model | Projects, pages, functions, placements and every stored object, each with its properties | Actions: `GetProperty`, `SetProperty`, `GetPageProperty`, `SetProjectProperty`, `edit`, `InsertDevice`, … |
| Services | Backup, reports, printing, labeling, parts, import and export, numbering, checks, translation | Actions: `backup`, `reports`, `print`, `label`, `partslist`, `export`, `Renumber`, `check`, `translate`, … |

Every action, with its parameters, is listed in the generated [action catalogue](actions.md), which is the
reference of the data model and services layers.

**One API thread.** Plugins run on the program's thread. A request to the host suspends the plugin until the host
has answered it, and two calls into a plugin never overlap: an action of a plugin that runs another action of
the same plugin is refused.

## Building a plugin (API-003, ECT-003)

A plugin is one `.wasm` file named `<Company>.SeizedPlugin.<Name>.wasm` (the company may be a reversed domain,
`com.acme.SeizedPlugin.Tools`). Any editor works; the Rust toolchain is the only prerequisite:

```bash
rustup target add wasm32-unknown-unknown
```

Start from [`plugins/template`](../plugins/template). It depends on the SDK in [`plugins/sdk`](../plugins/sdk)
(`seized-plugin-sdk`), which holds the ABI: a plugin implements the SDK's `Plugin` trait (its manifest and its
actions, the lifecycle callbacks optional) and calls `seized_plugin_sdk::export!(MyPlugin)` once. The template
implements one native configurator method (below). Build it:

```bash
cd plugins/template
cargo build --release --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/acme_seizedplugin_template.wasm Acme.SeizedPlugin.Template.wasm
```

The SDK's helpers: `host(request)` sends any request below, `message(severity, text)` writes to the system
messages, `execute(action, params)` runs a program action, `param(context, n)` reads a native method's `ParamN`.

## Checking a plugin (ECT-004)

```bash
seized-schematic-cli plugin check Acme.SeizedPlugin.Template.wasm
```

prints each item of the conformance checklist and exits 1 when one fails:

| Item | Conforms when |
|---|---|
| File name | `<Company>.SeizedPlugin.<Name>.wasm` |
| Imports | only `seized.request` and `seized.take_reply`, with their signatures: a plugin runs without an execution environment, so a WASI import (from `wasm32-wasip1` or `std::fs`) is unresolved |
| Required exports | `memory`, `seized_alloc`, `seized_api_version`, `seized_manifest` with the signatures of the ABI |
| API version and manifest | the version is one this program offers; the manifest reads, names the plugin, and every method names an action it declares |
| Exports for what the manifest declares | `seized_action` when it declares actions, `seized_event` when it handles events |
| Native methods | each names a class or command absolutely and has no empty argument type; a plugin of native methods declares no menu items, ribbon commands or interactions (no UI contributions) |

When a plugin does not show up in the plugin list: run the checker; check that the model's method is native and
that its argument types and static flag are what the manifest registers (the system messages and the
configurator's message log name the difference).

## Native configurator methods (ECT-005)

A configurator method whose language is *native* is implemented by a plugin. The model declares it (name,
`name: Type` arguments, static flag); the plugin registers it in its manifest and names the action that runs it:

```json
"methods": [
  { "type": "Acme.Tools.Greet", "name": "execute", "arguments": ["String"], "static": false, "action": "TemplateHello" }
]
```

* `type` is the absolute name of the class or command offering the method, `arguments` its argument types in order.
* The registration must match the model's method: native, the same argument types in the same order, the same
  static flag. A plugin whose registration does not match the open model is refused at load with an error naming
  both lists, for example `Acme.Tools.Greet.execute: the model declares the arguments (Integer), the plug-in
  registers (String)`. When no model is open yet, opening one checks every loaded plugin and reports a mismatch
  in the configurator's message log; running that method then fails with the same text.
* Renaming the class or command means changing the registration and building the plugin again.
* The action runs with `This` (the component's, or the command's, absolute name) and `Param1` … `ParamN` (the
  arguments as text). A method no plugin registers runs the action its *native action* field names.

## Testing and debugging (ECT-008)

Built for the machine it is developed on, a plugin's code runs under the SDK's test harness
(`seized_plugin_sdk::harness::Harness`), which stands in for the program: it records every request and answers
each (by default with `{"ok": null}`, or with a reply function given to `Harness::replying`).

```rust
let h = Harness::new();
let out = h.method::<Template>("TemplateHello", "P.Station1", &["Anna"]).unwrap();
assert_eq!(out["greeting"], "Hello, Anna!");
assert_eq!(h.messages(), ["Hello, Anna!"]);
```

`cargo test` runs these tests. To stop at a breakpoint, run the test binary under a native debugger, from the
command line or from an editor's debug configuration:

```bash
cargo test --no-run          # prints the test binary, target/debug/deps/acme_seizedplugin_template-<hash>
rust-gdb --args target/debug/deps/acme_seizedplugin_template-<hash> the_native_method --test-threads=1
(gdb) break acme_seizedplugin_template::greet
(gdb) run
(gdb) info locals
```

The debugger halts in the method with its arguments and variables visible (`rust-lldb` works the same way). A
plugin loaded by the program runs in its WebAssembly interpreter, which no native debugger steps into: debug in
the harness, then build for WebAssembly.

## Loading (API-004, ECT-006)

* **The drop-in folder** `dropins` in the configuration folder (`$SEIZED_CONFIG_DIR/dropins`): every `.wasm` file
  in it loads at every start, after the listed plugins; a drop-in of a name already loaded is skipped. Copy a
  plugin there and restart. The plugin list shows it with the source *Drop-in*; Unload removes it for the
  session, and removing the file removes it for good.

* **Tools > Scripts > Plug-ins…** lists the loaded plugins with their version, API version and menu items.
  * **Load…** loads a plugin, which is then loaded again at every start.
  * **Unload** removes it.
  * A changed plugin must be unloaded and loaded again to take effect.
* **`RegisterModule`** does the same from the command line or a script:
  * `/register:<file>` loads a plugin; a relative name is resolved against the working folder;
  * `/unregister:<name>` unloads one by manifest name or file title;
  * `/unregisterInternal:<name>` unloads it even when its unregister callback fails.

## The ABI, version 3

Data crosses as UTF-8 JSON in the plugin's linear memory. Where a function returns a pointer and a length, they are
packed into an `i64` as `ptr << 32 | len`.

**The plugin exports:**

| Export | Signature | Required |
|---|---|---|
| `memory` | the linear memory | yes |
| `seized_alloc` | `(len: i32) -> i32`: memory the host writes arguments into | yes |
| `seized_api_version` | `() -> i32`: the API version the plugin is built against | yes |
| `seized_manifest` | `() -> i64`: the manifest JSON | yes |
| `seized_on_register`, `seized_on_unregister`, `seized_on_init`, `seized_on_init_gui`, `seized_on_exit` | `() -> i32`: 0 for success | no |
| `seized_action` | `(name_ptr, name_len, context_ptr, context_len) -> i64`: the result JSON | when it declares actions |
| `seized_event` | `(name_ptr, name_len) -> i32`: 0 for success | when it handles events |

**The host imports, from module `seized`:**

| Import | Signature | |
|---|---|---|
| `request` | `(ptr: i32, len: i32) -> i32` | Sends one request; returns the length of the reply |
| `take_reply` | `(ptr: i32)` | Copies the reply into memory the plugin allocated |

**The requests.** A reply is `{"ok": …}` or `{"error": "…"}`.

| Request | Reply |
|---|---|
| `{"execute": {"action": "backup", "params": {"TYPE": "PROJECT"}}}` | The action's parameters after it ran, results included |
| `{"get_setting": {"name": "user.identity.name", "index": 0}}` | The value as text |
| `{"set_setting": {"name": "user.identity.phone", "index": 0, "value": "555"}}` | `null`; the value may be a string, a number or a boolean |
| `{"selection": null}` | `{"project": …, "pages": […], "objects": […]}` with object ids |
| `{"schemes": {"group": "filter.pages"}}` | `{"schemes": […], "active": …}`: a scheme group's schemes, and the one in use or `null` |
| `{"message": {"severity": "note" \| "warning" \| "error", "text": "…"}}` | `null`; the text goes to the system messages |

Project settings are refused by `set_setting`, as for scripts. Use the `SetProjectSetting` action instead.

**The manifest.**

```json
{
  "name": "Template",
  "version": "0.1.0",
  "description": "A template plugin",
  "autoload": true,
  "actions": [{ "id": "TemplateHello", "label": "Hello", "description": "…",
                "params": [{ "name": "who", "description": "…", "optional": true, "default": "world", "values": [] }] }],
  "menu": [{ "label": "Say hello", "action": "TemplateHello" }],
  "events": ["startup", "page_opened", "acme_approved"],
  "verifications": [{ "label": "Acme rules", "action": "AcmeCheck" }],
  "tasks": [{ "label": "Acme harness rules", "action": "AcmeHarness" }],
  "interactions": [{ "id": "AcmeLine", "label": "Acme line", "description": "…",
                     "points": ["Pick the first end", "Pick the other end"], "action": "AcmePlaceLine" }],
  "ribbon": [{ "group": "Acme", "label": "Line", "action": "AcmeLine", "large": true,
               "items": [{ "label": "Say hello", "action": "TemplateHello" }] }],
  "xml_processors": [{ "file": "parts.export", "action": "AcmeParts" }],
  "methods": [{ "type": "Acme.Tools.Greet", "name": "execute", "arguments": ["String"], "static": false, "action": "TemplateHello" }]
}
```

* Actions are offered on the command line, to scripts and to ribbon customization. They take priority over the
  built-in actions of the same name until the plugin is unloaded.
* `autoload: false` loads the plugin for this session only.
* `events`, `verifications`, `tasks`, `interactions`, `ribbon` and `xml_processors` are described under
  *What a plugin contributes*.
* `methods` registers native configurator methods (see *Native configurator methods*).
* One file may hold several plugins: `seized_manifest` then returns a JSON list of manifests instead of one. They are
  loaded and unloaded together, and each is listed under its own name.
* `modules` names the harness windows that offer the plugin in their *Plugins* menu.
* A plugin file on a network share is refused, a mapped network drive included: plugins load from local storage only.
* `seized_action` returns `{"params": {…}}`, which go back to the caller, or `{"error": "…"}`.

## What a plugin contributes (API-002)

Every contribution names an action. Those of verifications, task checks, interactions and XML processors must be the plugin's
own; a manifest that names another is refused.

**Verifications** (`verifications`) run with every offline check run (Tools > Project data > Check project).

* The action gets `pages` and `objects`: the ids the run is limited to, separated by `;`. Neither is given for the
  whole project.
* It returns `messages`, a JSON array of `{"object": "<id>", "text": "…"}`. Without `object` the message is about the
  project. The SDK's `findings` writes it.
* The messages are message 018101 of the check run, "`label`: `text`". The check scheme sets its category and can
  switch it off, in which case the action does not run.
* A verification that fails goes to the system messages. The rest of the check run is not affected.

**Task checks** (`tasks`) run when the tasks of a harness workspace or workdesk are processed (HWS-037).

* The action gets `document`, the id of that document, and returns `messages` as a verification does.
* Each message is a task of the document, "`label`: `text`", about its `object` or without one about the document. It
  is there until the next processing. The program does not resolve it.

**Interactions** (`interactions`) are commands of the graphical editor.

* Each is an action under its own `id`, so it can be put on the ribbon, given a shortcut, or started by
  `StartInteraction`.
* It asks for as many points as `points` has prompts. Points follow the grid, object snap and orthogonal mode.
* With the last point its `action` runs, with `page` (the page's id) and `X1`, `Y1`, `X2`, … in millimetres. The
  command then starts over until the user ends it.

**Ribbon commands** (`ribbon`) are shown in the **Extensions** tab, in the group `group` (the plugin's name when
left out). The plugin's menu items and those of loaded scripts are shown there too. The tab is generated from what
is loaded and is not part of *Customize ribbon*. The actions themselves can be placed anywhere in the ribbon.

* `large: true` makes the button as high as the group.
* `items` gives the button a list, each entry with `label` and `action`. With an `action` of its own it is a split
  button: the button runs its action, the arrow opens the list. Without one the whole button opens the list.

**Menu items** (`menu`) are also in the plug-in manager and in the **Extensions** submenu of a page's popup menu in
the pages navigator.

**XML processors** (`xml_processors`) change XML files as the program reads or writes them. `file` is
`parts.import` or `parts.export`. The action gets the document as `xml` and returns it as `xml`. When it fails, the
import or export stops.

**Events** (`events`) call `seized_event` with the event's name:

| Event | Raised |
|---|---|
| `startup`, `shutdown` | The program started, or is about to end |
| `project_opened` | A project was opened or created; it is the current one |
| `project_closing` | A project is about to close; its data can still be read |
| `page_opened` | A page was opened in a new editor tab |
| any other name | A plugin or script ran `RaiseEvent` with it, for example `/Name:acme_approved` |

A plugin is not called for an event raised while it runs, and an event raised by its own handlers is dropped.

**Limits.** A plugin's memory may grow to 256 MB. Beyond that `memory.grow` fails as WebAssembly defines it.

## The lifecycle (API-002)

| When | Callbacks |
|---|---|
| Loaded from the manager or by `RegisterModule` | `seized_on_register`, then `seized_on_init` (and `seized_on_init_gui` when the desktop is running) |
| Program start | `seized_on_init` for every plugin loaded at start; `seized_on_init_gui` once the main window exists, never in the engine library or the command line |
| Unloaded | `seized_on_unregister` |
| Program end | `seized_on_exit` |

A callback that returns non-zero, traps or runs too long aborts that step, and the reason goes to the system
messages. Each call may take two billion interpreter steps.

## Compatibility (SYS-005)

This version offers plugin API **2**. A plugin built against a newer API is refused, before any of its code
beyond `seized_api_version` runs, with a message naming both versions. Plugins built against an older version
keep loading. A release that changes the ABI raises the version and lists the changes here.

| API | Release | Changes |
|---|---|---|
| 1 | Phase 6 | First version |
| 2 | Phase 14 | The manifest keys `verifications`, `interactions`, `ribbon` and `xml_processors`; events besides `startup` and `shutdown`. The functions are those of version 1 |
| 3 | Phase 14 | `large` and `items` of a ribbon command, the manifest key `tasks` |

## Add-ons (API-005, UI-054)

An add-on is a folder whose `addon.toml` lists the plugins and scripts it brings:

```toml
name = "Acme tools"
vendor = "Acme"
version = "1.0"
plugins = ["Acme.SeizedPlugin.Tools.wasm"]
scripts = ["tools.rhai"]
```

* **Registering.** `RegisterAddon /path:<folder>` or `/installFile:<addon.toml>` loads everything the add-on lists.
  If any part fails, the add-on registers nothing. In the manager, **New add-on…** does the same.
* **Unregistering.** `UnregisterAddon` with the same parameters, or clearing **Registered** in the manager, unloads
  it. It stays on the manager's list until **Delete** takes it off, and its files are never deleted.
* **Automatic registration.** At every start the subfolders of two folders that hold an `addon.toml` are registered
  when they are not on the list yet, or newer than the version on the list:
  * `addons` beside the program: the add-ons shipped with it. These cannot be taken off the list.
  * the folder the company setting *Add-ons for automatic registration* (`company.addons.auto_dir`) names.
* An add-on the user unregistered stays unregistered until a newer version arrives.
