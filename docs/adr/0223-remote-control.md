# ADR-0223: Remote control and the HTTP action service

**Status:** accepted (2026-12-23) · **Spec:** API-017, API-018, UI-052, ECA-054, API-010 and AUTO-009
*(`/NoRemoting`, `/ServerPort`, `/WebService`)* (T14.4) · **Builds on:** ADR-0092 (actions), ADR-0187 (HTTP
plumbing), ADR-0194 to ADR-0197 (the MCP server, its transactions, permissions and log)

## Context

Other programs want to run actions in an open instance: an ERP connector, an office macro, a build script. The
specification asks for it twice: a remoting server with a client library (API-017) and an HTTP service for clients in
any language (API-018). Its details come from another platform: binary RPC with runtime libraries to copy, registry
entries to find instances, a URL reservation made as administrator, no authentication.

The MCP server already lets a program outside act on the open project: requests queue for the application's thread,
each client has a token and a permission profile, each call is one undo step and is logged.

This opens a network service that changes projects, so what is refused matters more than what is convenient.

## Decision

* **One HTTP server answers both requirements.** `GET /ping` and `GET /action?command=…` are API-018's endpoints;
  `GET /info`, `POST /call` and `POST /select` take and answer JSON for the client library, the crate
  `seized-remote`. No RPC framework: five requests do not need one, and any language can send them. It is a server of
  its own beside the MCP server, since each has its own switch, port and lifetime, but not a second stack: listener,
  request parser, tokens, profiles, transactions and log are the MCP server's.
* **A call goes the way an agent's tool call goes** (`mcp_message`). So it is one undo step named after the client,
  needs the profile its action demands, and is written to `agent-audit.jsonl`. What agents are not offered
  (settings, rights, the tokens, actions that only open a window) is not offered here either.
* **What is refused.**
  * Off by default (`station.remote.enabled`). `/NoRemoting` keeps it off for the session whatever else says on;
    `/ServerPort` only names the port and does not switch it on.
  * `127.0.0.1` by default. The settings page warns about any other interface, because there is no TLS.
  * Everything but the ping needs a bearer token of at least 32 characters, compared in constant time. It is taken
    from the header only, since addresses end up in logs and histories.
  * A request with an `Origin` header is refused, the ping included: that is a web page in a browser asking.
  * **Stop remote access** in the status bar ends it until the program is started again.
* **The user's own programs need no token from the list.** The server writes one file per instance with its port, its
  process and a random token of this start, readable by the user only, into the user's local data folder; `servers()`
  of the client library reads them. That token counts only from this computer and has the profile of
  `station.remote.local_profile` (`edit`). The files replace the registry entries. They are not in the configuration
  folder, which several users can share.
* **A shared listener with limits** (`listener.rs`). The MCP server, the browser renderer and the web configurator
  read requests on the application's thread, so one silent connection could stop the window. Now a thread accepts, one
  thread per connection reads, and only whole requests reach the application: at most 10 seconds to send one, 32
  connections, 64 KB of head and 16 MB of body. All four servers use it.
* **Polling moved from drawing to `App::logic`.** The window system does not ask a minimized, hidden or covered window
  to draw, so neither agents nor other programs got answers from one. `logic` runs whenever a request wakes the
  program.
* **No session.** Each request stands alone; dropping the client is the disconnect. Asynchronous calls are the client's
  business: a thread and a callback. Calls run one after the other.
* **Several instances** each take the first free port of `station.remote.ports`, or of 49152 to 65535 when it is
  empty. That is ECA-054's list of ports for several workers. Generation itself runs in the program and needs no port.
* **`/Frame:0`** has nobody in front of it: a call that opens a dialog fails and the dialog is closed, and `app.exit`
  asks nothing.

## Alternatives considered

* **Tools over MCP only.** It would do for agents, but API-018's clients are scripts that can fetch an address and
  not much more.
* **gRPC**, as the specification describes. An async runtime, generated code and a second kind of authentication for
  five requests.
* **TLS in the program.** It needs certificates somebody has to issue, install and renew. An SSH tunnel gives the same
  with what is there ([remote.md](../remote.md)).
* **No authentication on loopback**, as the specification has it. Every user and every web page of the computer could
  then change the project.

## Consequences

* `/action` changes projects by `GET`, as API-018 says. The token in a header keeps a link or an image from doing so.
* A long action blocks the window and later calls, as it does when the user starts it.
* An action that ends in a question to the user leaves it in the window; the call does not wait for the answer.
* The names of settings and files of the MCP server ("agent") also cover programs under remote control.
