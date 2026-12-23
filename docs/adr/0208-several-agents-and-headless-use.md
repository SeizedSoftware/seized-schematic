# ADR-0208: Several agents and headless use

**Status:** accepted (2026-12-02) · **Spec:** MCP-013 (T13.13) · **Builds on:** ADR-0194 (the server and stdio),
ADR-0196, ADR-0197, ADR-0203, ADR-0206

## Context

More than one agent may work on a project: a drafting agent and a checking agent, or agents of different people. Each
must stay identifiable and keep its own state. Pipelines also need an agent with no window and no running instance to
attach to.

## Decision

* **One queue.** Every request, from every session, runs on the application thread in arrival order between frames
  (ADR-0194); a running batch makes the others wait with "busy" (ADR-0196). No locking beyond that is needed.
* **Each session is its own.** Its identity and profile come from its token (ADR-0197), its steps are named after it
  (ADR-0196), its subscriptions and notifications are its own (ADR-0206), and now its **checkpoints** too: a checkpoint
  is looked up by agent and name, so two agents may both keep a "before" and neither reads or reverts the other's. The
  user's review starts from the newest checkpoint of any agent and names its agent. `history.undo` and `history.redo`
  only reach the caller's own steps (ADR-0203).
* **`--mcp --headless [project]`** always starts a headless instance on the project, even when the user's instance
  runs (plain `--mcp` attaches to it). Everything an agent does is written to the project database as it happens, so a
  pipeline's work is saved when its calls are answered; checks and `page.render` need no window; calls that would ask a
  person are refused (ADR-0197).

## Alternatives considered

* **Checkpoints shared by name.** Simple, but two agents using the same name would move each other's reference point.
* **A separate save step for headless runs.** The project store persists every unit already; a save tool would only
  be a second way to the same state.

## Consequences

* A pipeline is a script of JSON-RPC lines against `seized-schematic --mcp --headless project.ssch`.
* The user sees each agent's work by name and can review any agent's steps since its newest checkpoint.
