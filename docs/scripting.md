# Scripts

Seized Schematic runs scripts written in [Rhai](https://rhai.rs) (ADR-0093). A script is a `.rhai` source file.
It is compiled when it is run or loaded, and exists only as source.

## Two kinds of script

* **Simple scripts** are run once. Exactly one function carries the `@start` tag:

  ```rhai
  /// Exports the whole project to the file given as the first parameter.
  /// @start
  fn main(file) {
      execute("project.export_pdf", #{ file: file, entire: "1" });
  }
  ```

  Run it with `ExecuteScript /ScriptFile:export.rhai /Param1:out.pdf`. `Param1`, `Param2`, … are bound in order
  to the start function's parameters, as strings. A missing parameter means the script is not run, and the
  reason goes to the system messages.

  A start function whose single parameter is named `context` gets the whole calling context as a map. A map it
  returns goes back as results.
* **Loaded scripts** are registered with `RegisterScript /ScriptFile:… [/RegisterAgain:1]`. They stay registered
  until `UnregisterScript /ScriptFile:…`, and are loaded again at every start (user setting
  `user.scripts.loaded`). Loading never calls `@start`.

## Tags

Tags are doc comments (`///`) on a function.

| Tag | The function… |
|---|---|
| `@start` | is the start function of a simple script. |
| `@action Name` | becomes action `Name`, offered on the command line, to scripts and to ribbon customization. A built-in action of the same name is replaced until the script is unloaded. Its parameter, if any, is the calling context `context`; a map it returns becomes results. |
| `@menu Text` | is a menu item of the loaded script. |
| `@event startup` / `@event shutdown` | runs when the program starts or closes. |
| `@register` | runs once, when the script is registered. |
| `@unregister` | runs once, just before the script is unregistered. |

## In the program

Tools > Scripts has **Run script…** (runs a script's `@start` function), **Load script…** (registers it) and
**Scripts…**. The Scripts dialog lists the loaded scripts with their actions, runs their `@menu` items and
unloads them.

A labeling scheme's **action** element (RPT-037) runs the action of that name, a script's too. Its parameters
are the label's values so far (by their headings). Its `result` is the element's text.

## The script API

Every function is global, and also in module `seized` (`import "seized" as s; s::message("hi");`).

| Function | Does |
|---|---|
| `execute(name)`, `execute(name, #{param: "value", …})` | Runs an action offered to scripts (see `docs/actions.md`). Returns the calling context after the call, results included, as a map. A failing action ends the script unless caught. |
| `get_bool(name[, index])`, `set_bool(name, value[, index])` | A yes/no setting, by name and index (default 0). |
| `get_int` / `set_int`, `get_double` / `set_double`, `get_string` / `set_string` | The same for whole numbers, numbers and text. |
| `selection()` | `#{ project, pages, objects }`: the current project's file, and the ids of the selected pages and of the objects selected in the focused panel. |
| `schemes(group)` | The names of a scheme group's schemes, e.g. `schemes("filter.pages")`. An unknown group is an error that names them all. |
| `active_scheme(group)` | The scheme of the group in use; empty when none is, or the group keeps none. |
| `message(text)`, `print(text)` | Writes a system message. |

Setting names are those of the settings dialog's store, in any case: `user.graphics.show_invisible` or
`USER.GRAPHICS.SHOW_INVISIBLE`. Project settings are refused: set them with the `SetProjectSetting` action.

## The whitelist

Scripts have Rhai's standard packages: arithmetic, logic, strings, arrays, maps, time, math and the like. The
only module a script may import is `seized`, the API above. An `import` of anything else fails when the script
is loaded or run, before any of it runs, with a system message.

Scripts have no access to files, the network or other programs except through actions. A script that runs
longer than 500 million operations is stopped.
