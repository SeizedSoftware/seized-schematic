# ADR-0300: What agents see, fix and take back

**Status:** accepted (2026-12-24) · **Spec:** MCP-006, MCP-007, MCP-008, MCP-011, MCP-012 (T14.29) · **Amends:**
ADR-0198, ADR-0203, ADR-0204, ADR-0205, ADR-0207

## Context

An agent saw pages only, with boxes guessed from the number of letters and a distance of 5 mm, and only devices were numbered.
Layout spaces and form pages could not be seen at all. Checks gave advice in words, long exports ran in one silent call, and
checkpoints were gone when the project was closed.

## Decision

* **A box is what is drawn.** The output paint code draws each element once onto a surface that only remembers what was covered
  (`Renderer::extents`), so a box is exact for any font, line width or image. Contact images are marked as drawn apart from their
  symbol (`Item::apart`) and stay out of their device's box.
* **Devices, texts, graphics and connections are numbered on demand**, counted through in reading order. A connection has no box:
  its number stands at the middle of its longest line.
* **3D views come from the software renderer** the 3D exports use, with a view of the agent's own, so the user's camera, selection
  and scene stay. Numbers stand at the middle of an item's box; boxes are told, not drawn, since they overlap in depth.
* **Form pages are drawn by the form editor's code** in an egui context without a window and painted by the processor. A second
  renderer of form pages would drift from what users see. The image has the user's theme and egui's own fonts.
* **`view.show` zooms** to the objects with half their size around them, at least 20 mm.
* **A fix is a list of tool calls**, not a tool of its own: the agent runs what it was shown, under its own profile, with the
  same dry run, undo step and audit entry as any other call. A message without one has only its `advice`.
* **A problem in a text has a line and a column** from the parser that found it (formulas, form UI documents); in a model also
  the object and property that hold the text.
* **Progress is told by the work itself.** Long operations report their steps to one handle in the application state; the
  handle writes to the client that asked and answers whether it has cancelled, on both transports. A cancelled call is
  rolled back; files are written once all are ready, and a half-generated project goes to the trash.
* **A checkpoint is a copy of the project's database** beside it, with the step of the undo history it follows. While the
  history reaches back to it the steps are used, since they say who did what; otherwise the copy is compared with the project
  object by object. ADR-0203 had refused copies for their size; the history does not outlive the program, and a checkpoint is
  set before larger work, not at every step. An agent deletes those it does not need.
* **Rejecting plays the steps again without the rejected.** From the state before the oldest rejected step, every other step is
  applied anew, and the difference between that and playing all of them is committed as one step. So a value a later step set
  stays, and rejecting both of two steps gives what was before the first, in whatever order they are rejected. A later agent
  step that no longer applies is rejected along; one of the user's, or an accepted one, refuses the rejection. Inverting single
  steps, as before, could not tell these apart.
* **The agent learns the decisions** as log notifications and from `checkpoint.review`.

## Alternatives considered

* **Checkpoints in the project's database.** Every reader of a project would carry them, and a checkpoint of a checkpoint would
  grow without end.
* **Fixes applied by the check.** The check would write to the project under a read-only call.

## Consequences

* A checkpoint takes the space of the project's database each time. Backups, copies
  and basic projects made by the program leave checkpoints out; they belong to the work in progress.
* After the project was closed, a revert asks the user, since nobody can say any more which changes were theirs.
* A project opened read-only keeps a checkpoint only while it is open.
