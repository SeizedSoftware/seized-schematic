# ADR-0194: The MCP server

**Status:** accepted (2026-12-02), amended by ADR-0298 (tokens as hashes, the bridge's announcement, stdio) · **Spec:** MCP-001 (T13.1); MCP-002 to MCP-014 build on it · **Builds on:** ADR-0041
and ADR-0092 (the action registry), ADR-0187 (the HTTP plumbing of the web configurator)

## Context

Agents reach applications through the Model Context Protocol: JSON-RPC 2.0 messages over stdio or Streamable HTTP. The
agent must work on the instance the user has open, so the server lives in the application process and changes the
open project's unit of work. The application's state is single-threaded (egui, `Rc` everywhere), so every request runs
on the application's thread.

The plan named the official Rust SDK "or a hand-written JSON-RPC layer if the SDK cannot meet the protocol revision".
The protocol surface this phase needs (initialisation, tools, resources, prompts, notifications, elicitation) is a
handful of methods over plain JSON; the SDK brings an async runtime, its own transport types and a macro layer, and
its server handlers are `Send`, which our state is not.

## Decision

* **A hand-written JSON-RPC layer** (`seized_schematic::mcp`): `AppState::mcp_message(session, request)` answers one
  JSON-RPC message (or batch) and returns the response, `None` for a notification. Protocol revision `2025-06-18`;
  older revisions a client asks for are answered with ours, as the protocol says. Errors use the JSON-RPC codes
  (`-32700`, `-32600`, `-32601`, `-32602`) and tool failures `isError` results.
* **Streamable HTTP without a runtime.** `POST /mcp` takes a message and answers `application/json` (the protocol lets a
  server answer a POST with plain JSON instead of an event stream); `GET /mcp` with a session opens that
  session's stream of notifications (server-sent events, added by ADR-0206), `DELETE /mcp` ends the session. `initialize` opens a session whose id comes back in
  `Mcp-Session-Id` and must accompany every later request. Threads of the shared listener read the requests, and the
  application thread takes them one by one, in a minimized window too (ADR-0223): requests run in arrival order and
  never interleave with the user's edits (MCP-002 needs nothing more). The headless runner takes them in a loop.
* **Bearer tokens per client.** Every HTTP request carries `Authorization: Bearer <token>`; tokens are named in the
  setting `user.mcp.tokens` (one `name token` per line), created and revoked on the settings page. A request without a
  valid token gets 401 and nothing runs; the session is named after its token. The server binds `127.0.0.1` unless the
  interface setting names another, which the settings page warns about. Off by default (`user.mcp.enabled`); the port
  setting 0 takes a free port, shown in the status bar.
* **stdio is a bridge.** `seized-schematic --mcp [project]` reads one message per line and writes one answer per line.
  When an instance of the same user runs with the server on, it forwards each line over HTTP to it, reading its port
  and a bridge token from `<configuration>/mcp.json`, which the running server writes (and removes when it stops);
  otherwise it starts a headless instance on the project and answers in-process. The bridge token is a fresh random
  token per server start, readable only through the user's own configuration folder.
* **T13.1's surface** is what MCP-001's acceptance needs: `initialize`, `ping`, `tools/list` with the read tool
  `project.tree`, `tools/call`, `resources/list` and `resources/read` of `seized://project/tree`. T13.4 adds the tools
  generated from the registry, T13.5 the reading resources.
* **Tests run in-process.** The CI runner refuses loopback connections (seen in T11.55), so tests call the request
  handler with raw HTTP requests and the stdio loop with buffers; the real listener is checked by hand with a reference
  client.

## Alternatives considered

* **The official SDK on a background runtime with a channel to the UI thread.** The channel and the runtime would be
  the larger part of the code, the SDK's handler types would be mirrored by our own messages anyway, and the protocol
  revision would follow the SDK's release cycle rather than our needs.
* **stdio by starting a second, headless instance always.** It would edit a second copy of the project, which defeats
  "one model, one history".

## Consequences

* The application owns its protocol version and can follow revisions method by method.
* Server push goes down the `GET` stream: resource updates (ADR-0206) and progress (ADR-0207).
* Everything an agent does runs on the application thread; a long tool blocks frames until progress reporting
  (MCP-012) splits it.
