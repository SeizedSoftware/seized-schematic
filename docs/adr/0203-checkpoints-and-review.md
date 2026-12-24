# ADR-0203: Checkpoints and review of agents' work

**Status:** accepted (2026-12-02) · **Spec:** MCP-011 (T13.7) · **Builds on:** ADR-0196 (one call, one step),
ADR-0197 (confirmation), ADR-0202 (diffs) · **Amended by:** ADR-0300 (checkpoints saved with the project,
rejecting with what builds on a step)

## Context

An agent works through many steps. Before it starts something larger it should be able to mark where it began, see
everything it changed since, and go back; the user must be able to go through what it did and keep some of it.

## Decision

* **Every undo step has a sequence number** (`Transaction::seq`), given when it is pushed and kept through undo and
  redo. A **checkpoint** names the step the history stands at (`History::top_seq`) for the open project
  (`checkpoint.set`, replacing one of the same name; `checkpoint.list`). It stays valid while that step is the base of
  the undo history: once undone past, or once the history limit drops steps after it, it answers that it is no longer
  in the history (`History::steps_after`). Checkpoints live with the running application, not in the project.
* **Diff and revert.** `checkpoint.diff` lists the steps since and the object-level diff from the checkpoint to now:
  the touched objects' states are taken back by applying the steps' undo changes, newest first, to a copy of just
  those objects (`Session::states_since`). `checkpoint.revert` commits the inverse of every step since as one new step,
  which can be undone, and takes `dry_run`. When that would take back the user's own steps (not an agent's, not a
  rejection), the user is asked first (ADR-0197).
* **Review in the application.** "Review agent changes" in the status bar opens a window listing the agents' steps since
  the newest checkpoint. Accept keeps a step and removes it from the list; Reject commits its inverse as a new step
  `Reject: <label>`, so a rejection can itself be undone. Rejecting is refused when a later step changed the same
  objects, since taking the earlier step back would undo the later one in part; the message names it.
* **Undo and redo as tools** (`history.undo`, `history.redo`) act only when the step to undo or redo is the calling
  agent's own (`Agent <client>: …`). They cannot be part of a batch, whose step is built from what its calls push.

## Alternatives considered

* **Checkpoints as copies of the document.** Exact, but a copy per checkpoint of a large project; the history already
  holds every change.
* **Rejecting by undoing.** Only the last step can be undone; rejecting a step in the middle needs its inverse
  applied on top, which is what keeps the steps after it.

## Consequences

* "Checkpoint plus the accepted steps" is what the project holds after a review, as long as no rejected step was built
  on by a kept one; such a case is refused, not merged.
* The undo list dialog does not show checkpoint names; the review window and `checkpoint.list` do.
