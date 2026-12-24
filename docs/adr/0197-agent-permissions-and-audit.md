# ADR-0197: Agent permissions, confirmation and audit

**Status:** accepted (2026-12-02), amended by ADR-0298 · **Spec:** MCP-010 (T13.2) · **Builds on:** ADR-0194 (the MCP server)

## Context

An agent works on the user's open project. It must not do more than its client was allowed, must not do anything hard
to undo without the user saying yes, and everything it does must be traceable. The server (ADR-0194) answers requests
on the application thread between frames; a POST is answered with plain JSON, there is no server-to-client stream yet.

## Decision

* **A profile per token.** A token line is `name token [profile]`, the profile one of `read`, `edit` (the default),
  `files` and `external`, each including the ones before it: read the project; change the open project; also write
  files inside the project folder; also act outside it (other files, mail, external programs, network). The stdio
  bridge's own token takes the profile of the setting `user.mcp.stdio_profile`. An agent cannot change profiles,
  tokens or server settings: no tool reaches the settings (T13.4 keeps the settings actions out of the generated
  tools).
* **Every tool declares its effect**, the profile it needs, and every call is checked against the session's profile
  before it runs. A refusal is a tool error (`isError`, with `{"error": "permission", "needs": …, "profile": …}` as
  structured content) the agent sees; nothing changes. The curated tools declare theirs in `mcp.rs`; the tools
  generated from the action registry (T13.4) get a declared effect on every action then.
* **Confirmation in the application.** Deleting more objects than `user.mcp.confirm_delete_over` (default 20), and
  every call T13.6 onward marks as hard to undo (overwriting files, closing or switching projects), asks the user: the
  call is held, its HTTP connection kept open, and a modal in the window names the client, the tool and what it would
  do. Allow runs it and answers the connection; Refuse answers it with a tool error (`{"error": "refused"}`) and
  changes nothing. MCP's elicitation asks the agent's user, who is not the one at the drawing; the plan's "elicitation
  shown as a modal" is read as the modal alone. A headless stdio instance has nobody to ask and refuses such calls.
* **The audit log beside the project.** Every call is a line of `<project folder>/agent-audit.jsonl`: time, client,
  tool, arguments, outcome (`ok`, `error`, `refused`, `permission`), its message, the duration. It survives the
  session, travels with the project folder, and exports as CSV (`mcp.export_audit`). Calls with no project open go to
  the configuration folder's file.
* **Stop all agents** (`mcp.stop_all`, also in the status bar): every session ends (clients must initialise again),
  every held call is refused. Calls run one at a time on the application thread, so none is running when it acts.

## Alternatives considered

* **Elicitation to the agent's client.** It needs a server-to-client stream (SSE) the server does not have yet, and asks
  the wrong person: the engineer at the window owns the project.
* **The audit log in the project database.** A database table is undone and versioned with the project's data; the
  record of what agents did must outlive an undo of what they did.

## Consequences

* A held call blocks nothing: other requests are answered while the modal waits.
* The audit file grows with use; export and delete are the user's.
