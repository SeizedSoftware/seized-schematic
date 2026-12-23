# ADR-0207: Prompts, guidance and long operations for agents

**Status:** accepted (2026-12-02) · **Spec:** MCP-012 (T13.12) · **Builds on:** ADR-0196 (batches over frames),
ADR-0206 (notifications reach the client)

## Context

Agents work better when they start from the project's own way of doing things: its macros, libraries and naming. Some
operations take long on a real project (a full check); the client should see them progress and be able to stop them,
and the user's window must stay alive meanwhile.

## Decision

* **Prompts** (`prompts/list`, `prompts/get`, the `prompts` capability): `motor_starter`, `plc_documentation`,
  `check_and_fix` and `configurator_form`, each a user message written against the open project: the motor starter
  lists the macro files in the project's macro folder and the macros already placed in the project, names the
  libraries and conventions resources and the tools to use (checkpoint, render, check). Required arguments are checked.
* **Guidance resources**: `seized://guidance/conventions` (a device tag written in the project's syntax, the function
  and location designations its pages use, the check scheme, the pages), `seized://guidance/libraries` (the symbol
  libraries with what each is for, the macro folder and its macro files, the macros in the project) and
  `seized://guidance/properties` (every class with its properties).
* **Long operations run in steps over frames.** A request carrying `_meta.progressToken` reports its progress with
  `notifications/progress` (progress, total, message) after every step. A batch reports each call. `checks.run` with
  a token runs class by class, one check class a frame, as a batch of `checks.run` calls on one class each, behind the
  batch modal with its Cancel; its answer merges the classes into one check run's. Cancelling (the client's
  `notifications/cancelled`, Cancel in the window, Stop agents) answers `cancelled` with the steps done; a check stores
  nothing, so nothing is left behind. Without a token, `checks.run` answers at once as before.

## Alternatives considered

* **The protocol's experimental task objects.** Progress tokens and cancellation are the stable part of the protocol
  and every client knows them; a long operation is a request that reports progress.
* **Running a long check on another thread.** The document and its state are single-threaded (ADR-0194); steps over
  frames keep the window live without sharing the document.

## Consequences

* A long check holds the user's input behind the agent modal while it runs, as a batch does; Cancel is always there.
* Prompts are written by the application; they change with the project, not with the client.
