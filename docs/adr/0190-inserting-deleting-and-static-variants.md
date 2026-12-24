# ADR-0190: Inserting, deleting, clearing values and the static variant update

**Status:** accepted (2026-11-24) · **Spec:** ECM-017, ECM-023, ECU-063, ECU-065, ECU-077, ECU-084 (T11.14) ·
**Amends:** ADR-0188 (project formulas), ADR-0189 (extension points)

## Context

Components enter a project:
* by a drop;
* through a component selector that lists the subclasses of an abstract component with their parameter values;
* through the context menu.

The commands *create instance*, *new project*, *clear values* and *update static disabler* do the same work for forms,
formulas and jobs.

Deleting a library component deletes every project component of that type (ECM-017). Clearing values returns a
structure to its library defaults and formulas (ECU-063).

Projects may use an *explicit variant update* (ECM-023's static mode). Disablers are then not followed live; they are
applied only when the update runs (ECU-084).

ADR-0188 stored a project formula in the same field as a value an installed component brought into its instance. Once
both exist, clear values cannot tell a project's own value from the library's.

## Decision

* **A project formula has its own field.** The precedence when a parameter is read is:
  1. the fixed value;
  2. the project formula;
  3. the installed component's value;
  4. the class formula.

  Clear values and Move to library remove the project's fixed value and project formula, and keep what the installed
  component brought: that is library data in the instance's place.
* **Deleting.**
  * Deleting a project component deletes everything below it.
  * Deleting a class deletes it, its parameters, installed components and placeholders, and every project component
    of the class in every project.
  * It is refused while another class derives from it or installs it, naming them. Those classes would otherwise
    silently lose a superclass or a part. They are dealt with first, one confirmation per object as the spec asks.
* **Create instance resolves a taken name** by appending `_1`, `_2`, and so on. With *instantiate extensions*, the
  new component's extension points are updated at once (all levels, automatic). This is how a drop evaluates the
  extension points in the dropped component (ECM-017).
  * Several objects are deleted in one step, each with its own check box in the question, so that one can be kept.
* **Clear values on a discipline component** also clears what the discipline's structure puts below it, wherever
  those components stand in the project.
* **The static variant update is a project flag.**
  * In such a project, each component stores whether it is switched off. Reading the structure uses the stored state,
    not the disabler.
  * The update stores the disablers' current results. The project is *outdated* while any stored state differs from
    its disabler.
  * A model variable says it for every project that does not say it itself.
  * A component added after the last update counts as on until the next update, as an explicit update implies.
* The commands are configurator commands (ADR-0176): `config.create_instance`, `config.new_project`,
  `config.clear_values` and `config.update_variants`.

## Alternatives considered

* **Marking which values came from an installed component**, instead of separating the fields. The marker would have
  to be maintained by every write, and a project formula written over an installed value would still destroy the
  library's formula.
* **Deleting the derived and installing classes along with the class.** One delete could then remove large parts of a
  library without the user ever seeing them named.
