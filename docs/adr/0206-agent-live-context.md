# ADR-0206: Live context for agents

**Status:** accepted (2026-12-02), amended by ADR-0298 · **Spec:** MCP-009 (T13.11) · **Builds on:** ADR-0194 (the server), ADR-0203
(checkpoints)

## Context

An agent working beside the user must notice what the user does: a device moved, terminals selected, another page
opened. Polling every resource is wasteful and slow; MCP has resource subscriptions with
`notifications/resources/updated`, which need a way for the server to speak first.

## Decision

* **A change feed in the session.** `Session::feed` numbers every unit applied to the document, edits, undo, redo,
  roll-backs and other users' changes alike, with the objects it touched, and keeps the last 10 000
  (`Feed::changed_since`). It is the single source for what changed, whoever changed it.
* **Subscriptions per session** (`resources/subscribe`, `resources/unsubscribe`; announced as the `subscribe`
  capability) on the project summary, the tree, a page, an object, the selection and the view. Once a frame, and after
  each message on stdio, the server compares each subscriber's feed position, selection and view with now and queues
  `notifications/resources/updated` for every subscribed resource that may have changed: an object's, its page's,
  the project summary; the tree when pages come or go; every page when an object is gone, its page unknown; all of them
  when another project was opened. At most 1 000 wait per session.
* **The selection and the view as resources**: `seized://selection` (the page and the selected elements with class,
  device tag and whether each is a terminal) and `seized://view` (the current page and the pages open in tabs).
* **Delivery.** Over HTTP, `GET /mcp` with the session id opens a server-sent event stream; the server writes the
  notifications to it between frames (`event: message`), and keeps them for the next stream if a write fails. Over
  stdio, they follow the answer that caused them.
* **`changes.since`** answers the objects changed since a feed position, or since a checkpoint, with the position to
  continue from; a position older than the feed keeps is answered with an error telling the agent to read again.

## Alternatives considered

* **Diffing resource contents per subscriber.** Exact, but each frame would render every subscribed resource; the feed
  names the touched objects at once, and a spurious "may have changed" costs one read.
* **Notifying from inside the commit.** The commit runs in the core, which knows nothing of sessions or streams; the
  feed keeps the core unaware of agents.

## Consequences

* Agents see the user's work as it happens, and the user's other changes (undo, other users) the same way.
* The stdio bridge does not relay notifications from the running instance yet; its clients use `changes.since`.
