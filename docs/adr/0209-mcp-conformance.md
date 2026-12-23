# ADR-0209: MCP conformance and recorded sessions

**Status:** accepted (2026-12-02) · **Spec:** MCP-014 (T13.14) · **Builds on:** ADR-0194 (in-process transports),
ADR-0195 (the registry contract), ADR-0208 (headless runs)

## Context

The server must keep speaking the protocol as tools and resources grow, over both transports, and agents' work must
stay reproducible: a recorded agent session should build the same project tomorrow. CI cannot open loopback sockets.

## Decision

* **One suite, two transports** (`mcp_conformance.rs`). A `Transport` sends a message and collects what comes back,
  answers and notifications: HTTP through the request handler in process, its event stream read from the session's
  queued notifications; stdio through the line loop with buffers. The same checks run over both: initialisation (our
  revision answers an older one; capabilities for tools, resource subscriptions and prompts), notifications without
  answers, ping, the JSON-RPC errors (parse, invalid request, unknown method), batches; the tool list (unique names,
  object input schemas), results conforming to their output schemas, an action tool's context, an unknown tool and bad
  arguments; every listed resource read under its uri, the templates; subscriptions with their updates and
  unsubscribing; prompts; progress; cancellation; and confirmation.
* **Transport differences are part of the suite.** Over HTTP a running request is cancelled by
  `notifications/cancelled`; a stdio instance reads its next line only once the work ended, so there the cancellation
  of an answered request is ignored. Over HTTP a call needing the user is held for the window; headless stdio refuses
  it. The server never sends `elicitation/create` (ADR-0197: the person at the window is asked, not the agent's user).
* **Output schemas against results.** For the curated tools the suite calls, the structured result is checked against
  the declared output schema: required properties present, each of its declared type.
* **Recorded sessions replayed headless.** A session is a JSON-lines file of requests (`tests/sessions/*.jsonl`);
  `bind` takes values from an answer by JSON pointer, `$name` puts them into later requests, so a session does not
  depend on ids. It is replayed through stdio on a fresh project, every answer must succeed, and the project is
  compared with a golden summary (`tests/golden/*.json`): per page by name, its devices (tag, symbol library and
  number, position) and texts (content, position), sorted; ids are left out, being random. `SEIZED_BLESS=1` writes
  the golden file.

## Alternatives considered

* **An external conformance runner over sockets.** It would test the real listener, which CI cannot open; the listener
  is checked by hand (the ignored loopback test), and its framing is the web configurator's, tested there.
* **Golden projects compared as whole databases.** Ids, timestamps and storage order differ on every run; the summary
  keeps what an engineer would compare.

## Consequences

* A protocol regression fails CI on whichever transport it touches.
* New recorded sessions are added as files with their golden summaries.
