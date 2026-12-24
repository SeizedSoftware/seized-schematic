# ADR-0196: Agent transactions

**Status:** accepted (2026-12-02), amended by ADR-0298 · **Spec:** MCP-002 (T13.3); dry runs, checkpoints and review (MCP-011, T13.6, T13.7)
amend it · **Builds on:** ADR-0194 (the server), ADR-0197 (permissions), ADR-0099 (squashed steps)

## Context

The agent edits the project the user sees, through the same unit of work. The user must be able to take back what an
agent did with one undo, see what it changed, and never find their own edit folded into an agent's step. Calls run on
the application thread between frames (ADR-0194).

## Decision

* **One call, one step.** Before a tool runs, the history's mark is taken; after it succeeds, every step committed since
  is squashed into one named `Agent <client>: <tool>` (`History::squash_since`); after it fails, they are rolled back
  (`Session::roll_back_since`): the project is as it was, with nothing left to redo. Calls answered within one frame
  cannot interleave with the user's edits, which are made in frames.
* **A batch is one step and runs over frames.** The tool `batch` takes a list of calls. Every call's tool is checked
  against the profile before the first runs, and a call needing confirmation refuses the whole batch (it cannot wait
  in the middle). Then one call runs per frame: the window stays live and the user sees each change land. Meanwhile a
  modal names the agent and the progress (`k of n`) with a Cancel button and blocks the user's input, so no user edit
  can fall inside the agent's step; other agents' tool calls are answered "busy". At the end the steps are squashed
  into one named `Agent <client>: batch`; a failing call, Cancel in the window, the client's `notifications/cancelled`
  for the batch's request, or Stop agents rolls all of it back and answers a tool error (`{"error": "cancelled"}` or
  the failure). The answer goes to the connection the batch arrived on.
* **What an agent changed is shown.** The objects of an agent's step (`History::last_changed`) are drawn in the
  link colour on the open pages for three seconds after it lands.
* **Progress notifications to the client** go out for every call of a batch whose request carries a progress token
  (ADR-0207), down the session's stream or after the stdio answer; the window shows the progress either way.

## Alternatives considered

* **Running a batch within one frame.** Simple, but the window freezes on long batches and nothing can cancel it.
* **Locking the project for the user while any agent is connected.** The user must be able to keep working; only a
  running batch holds the input, and only while it runs.

## Consequences

* An agent's work is always undoable as whole calls or batches, named after the agent and the tool.
* A batch keeps the user waiting while it runs; Cancel is always there.
