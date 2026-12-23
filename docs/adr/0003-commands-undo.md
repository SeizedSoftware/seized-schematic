# ADR-0003: Commands, transactions and undo/redo

**Status:** accepted (2026-11-04) · **Spec:** GED-007, GED-057, AUTO-017, API-011

## Decision
* **All model mutations go through commands.** UI code never mutates the document directly. A command is expressed
  as a list of primitive, invertible `Change`s (insert object, remove object, set property, set parent). Applying a
  change returns its inverse, so undo is exact, and the persistence layer receives the same change list.
* A **transaction** groups commands into one undo step (e.g. "Insert macro" = many low-level changes). Continuous
  gestures (dragging) merge into one step.
* `History` keeps undo/redo stacks of transactions per open project, with labels for the undo/redo list dialogs
  (GED-057). Redo is cleared by any new transaction.
* **Persistence:** committing a transaction writes all its changes to SQLite in one database transaction (ADR-0001).
  Undo is itself a transaction (applies inverses) and is persisted the same way.
* **Actions vs commands:** an *action* is a user-invokable, named operation (menu, ribbon, shortcut, script, command
  line; AUTO-017). An action may open dialogs and finally submit one transaction of commands. Actions are registered in
  an `ActionRegistry` by stable string id (e.g. `project.new`, `page.rename`).

## Consequences
* Undo/redo, scripting, the command line and automated processing share one execution path.
* Read-only projects reject command submission at a single choke point.
