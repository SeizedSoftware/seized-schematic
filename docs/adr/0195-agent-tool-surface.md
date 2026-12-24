# ADR-0195: The agents' tool surface

**Status:** accepted (2026-12-02), amended by ADR-0298 · **Spec:** MCP-003, MCP-014 (T13.4); MCP-004 and MCP-005 add curated tools on it ·
**Builds on:** ADR-0041 and ADR-0092 (the action registry), ADR-0176 (configurator commands), ADR-0194, ADR-0196,
ADR-0197

## Context

Scripts, the command line and job definitions already call the program through its action registry: every action has
an id, a description and its parameters (name, description, optional with a default, allowed values). Agents should
not get a second API; they should get this one, plus a few curated tools where raw actions are too low-level.

## Decision

* **Every action scripts may call is a tool**, named by its id, unless it is only for people at the window
  (`ActionDef::ui_only`: it opens a dialog or asks for a file) or withheld: the settings actions (`SetSetting`,
  `ImportSettings`, …, `settings.*`), the rights and the MCP server's own actions (`mcp.*`) are never tools, so an agent
  cannot change its profile, the tokens or the server (ADR-0197). Curated tools (`project.tree`, `object.set_property`,
  `objects.delete`, `page.add_text`, `batch`) come first; an action of the same name is not offered twice.
* **Schemas from the parameters.** Every parameter is a string property with its description, its allowed values as an
  enumeration and its default; the non-optional ones are required; nothing else is accepted (an action that
  declares no parameters, as scripts' actions do, takes any: ADR-0202). Arguments of another JSON
  type are passed as their text. The result is the calling context after the call: its `result` parameter and every
  parameter the action set.
* **Every action has an effect** (`ActionDef::effect_of`): declared where it matters (a mail, a browser: `external`),
  else inferred: a parameter naming a file, folder, path or directory may point anywhere, so `external`; otherwise
  `edit`. The profile check of ADR-0197 and the transactions of ADR-0196 apply to action tools as to curated ones; they
  run through the scripts' channel, so the rights (ADR-0117) apply too.
* **The tool list is computed per request.** An action a script or plug-in registers is a tool at the next listing,
  without reconnecting; the `notifications/tools/list_changed` push waits for the server-to-client stream (ADR-0194),
  so `listChanged` is not announced.
* **A tool catalogue resource** `seized://tools` lists every tool with its schema, the profile it needs and the
  requirement ids its description names.
* **A contract test** walks the registry: every offered action is a tool whose schema has exactly its parameters,
  required where they are, every parameter and the action described, and a valid tool name.

## Alternatives considered

* **Typed parameters (numbers, booleans, object ids).** The registry's parameters are text by design (the command
  line and scripts pass text); typing them belongs to the registry, for every caller, not to the agents' copy.
* **Declaring an effect by hand on all ~690 actions now.** The inference is conservative (anything with a path is
  external); declarations are added where an action does more than its parameters show.

## Consequences

* New actions become tools without further work, and the contract test keeps their descriptions honest.
* An agent with the `edit` profile cannot call actions that take a path until it is given `external`.
