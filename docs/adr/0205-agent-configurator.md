# ADR-0205: The configurator for agents

**Status:** accepted (2026-12-02) · **Spec:** MCP-008 (T13.10) · **Builds on:** ADR-0195 (actions as tools), ADR-0196
(one call, one step), ADR-0197 (confirmation), ADR-0174 (enablers and disablers)

## Context

The configurator's commands are actions and so already tools (ADR-0195), but they name components by text and answer
text. An agent building a machine needs the model's ids, the values it set back as data, the reason a value is what it
is, and the pages a generation made. Configurator edits commit to the model's own unit of work, not the project's.

## Decision

* **Curated tools** in `mcp_config.rs`: `config.instantiate` (a class into a project or a component, as a drop in the
  workbench, its extension points filled; answers the component with its parameters and the structure it brought),
  `config.set_value` (a literal of the parameter's type or a formula), `config.enable` (on, off, or a disabler
  formula), `config.evaluate` (a formula on a component with the formula inspector's trace) and
  `config.generate_schematic` (a configurator project's schematic as a new project; answers its file, the generation's
  messages and its pages). Components are named by id, by dotted name, or by project name for its root.
* **One call, one step in every history it touches.** The marks an agent's call is measured from cover the open
  project's history and the open model's: a call is squashed into `Agent <client>: <tool>` in each, a failure rolled
  back in each, for single calls and batches alike. The project's mark keeps the project's path, so a call that opens
  another project (generation) leaves the new one's history alone.
* **Generation asks first and needs `external`.** It writes a project into any folder and switches the open project,
  which ADR-0197 lists among the calls the user confirms.

## Alternatives considered

* **Only the actions.** They work, but an agent would parse texts to learn what it made; the curated tools answer
  data.

## Consequences

* The model's undo history names what agents did, as the project's does.
* Generating 3D, PLC and text disciplines and form UI documents stay with their actions (text answers) for now.
