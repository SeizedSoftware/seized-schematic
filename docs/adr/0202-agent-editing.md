# ADR-0202: Agent editing, dry runs and coded errors

**Status:** accepted (2026-12-02) · **Spec:** MCP-005 (T13.6) · **Builds on:** ADR-0195 (the tool surface), ADR-0196
(transactions), ADR-0197 (permissions)

## Context

Agents edit through the registry's actions (ADR-0195) and a few curated tools. They need to know before anything
changes whether a call is well formed, to try a change and see what it would do, and to find which operation of a
batch went wrong, all in a form a program can branch on.

## Decision

* **Arguments are checked against the tool's input schema before anything runs** (`mcp_edit::validate`): required
  arguments, unknown ones where the schema is closed, types, enumerations (without case, as the actions read them),
  bounds, list sizes and items. Text arguments take numbers and booleans as their text (ADR-0195). Curated tools'
  schemas are closed; an action's is closed when it declares parameters, and open when it declares none, which is
  how scripts' actions are written (`/// @action`, reading their context).
* **A batch checks every operation first**: its tool exists, the profile allows it, its arguments fit, no
  confirmation is needed. A failure is refused before the first call runs. A call that fails while the batch runs
  rolls back all of it (ADR-0196). Either way the answer names the operation by its position from 1 and its tool:
  `{"error": …, "operation": 4, "tool": "page.set_name", "message": "Operation 4 (page.set_name): …"}`.
* **`dry_run` on every tool that edits only the project** (effect `edit`: the curated editing tools, the actions
  whose effect is `edit`) and on the batch. The call runs, the objects the steps since the history's mark touched are
  read, the steps are rolled back (`Session::roll_back_since`: nothing left to redo), and the answer is
  `{dry_run: true, result, diff: {created, deleted, changed}}`: created and deleted objects with their properties,
  changed ones property by property with the value before and after, typed as reading types them (ADR-0201). A dry
  run asks no confirmation (nothing stays) but needs the profile. Tools that reach outside the project (`files`,
  `external`) do not offer it: a rolled-back project cannot take back a written file or a sent mail. A batch dry run
  runs all its calls at once, not over frames: nothing is shown and nothing stays.
* **Coded tool errors.** Every tool error carries `error`, one of `invalid_arguments`, `unknown_tool` (in a batch;
  alone it is the protocol's `-32602`), `permission`, `refused`, `dry_run_unsupported`, `failed`, `cancelled`, with
  `message`; batch errors add `operation` and `tool`. The audit log records `invalid` and `dry_run` outcomes.
* **Curated editing tools** where an action would be awkward for an agent: `page.create`, `page.set_name`,
  `pages.delete` (pages holding more than `user.mcp.confirm_delete_over` objects ask the user, ADR-0197) and
  `symbol.place` (a library symbol on a page at millimetres, with its device identifier). Properties are set by
  `object.set_property`, parsed as the property grid parses them, units included (`0.5 cm` into a grid held in
  millimetres). Everything else the plan lists (macros, connecting, parts, cables, terminals, generation,
  renumbering) is reached through the registry's actions, which are tools already.

## Alternatives considered

* **Dry runs on a copy of the document.** Every tool would have to run against a second session; the rollback the
  live session already has (ADR-0196) gives the same answer on the real state.
* **One curated tool per operation in the plan.** Each would duplicate an action that already exists with its
  parameters; curated tools are added where typing (ids, millimetres, numbers) helps an agent most.

## Consequences

* Agents can explore a change safely and read exactly what it would do before asking the user.
* The diff lists objects by id with typed values; it carries no display text, which the reading resources give.
* A dry run leaves the user-level conveniences an action touches as they are (the recently placed symbols, the
  selection); only the project is rolled back.
