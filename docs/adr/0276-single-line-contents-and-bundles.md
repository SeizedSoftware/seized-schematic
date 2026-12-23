# ADR-0276: What a single line contains, and bundles

**Status:** accepted (2026-12-23) · **Spec:** FLU-002, FLU-005…009, FLU-012, FLU-013, CON-015 (T14.21) · **Builds on:**
ADR-0107 (single-line, bundles)

## Context

Interconnect devices generated connections in one go: nothing could be edited, exchanged or limited to one side of a
strip, and at a single-line connection it was a separate command. A single-line symbol was placed wherever it was chosen.
Bundle points were edited as plain properties, one at a time.

## Decision

* **One view, two places.** The dialog between any two devices and the tab of a definition point on a single-line
  connection are the same code (`interconnect_ui::body`). In the tab the pairs belong to the point.
  * Its commands take effect at once and are undone one by one. **Properties…** replaces the dialog: two dialogs on one
    connection could overwrite each other.
* **Pairs stay at the definition point even when they do not apply**, as after moving it to another line. The connection
  update generates only those whose ends the line connects, and none where a drawn connection already has the end.
  Copying the point with both devices maps the pairs to the copies.
* **Check 5012** reports a pair that differs from a multi-line connection drawn to the same point.
* **A cable's part limits what is generated into it.** Without a part, a stated number of connections does; without
  either there is no limit. Conductors used on single-line pages are counted: the generated connections, else what
  "number of functions" says (`3+N+PE` is 5), else one.
* **The page type decides between a symbol and its single-line twin** in the insert center and the symbol selection.
  Choosing the twin's own tile overrides it. The form is not asked: on a page of one type the other is the exception.
* **A single-line terminal without a designation stands for the strip.** It is left out of the strip's terminals.
* **Bundle points have a dialog of their own**, also for several at once: only changed fields are written.
* **A bundle line at the far end of an interruption becomes thick with the connection update** (FLU-008). The update
  notes it on the point (`bundle_continued`), so that drawing a page does not search the others.

## Alternatives considered

* *Removing pairs that no longer apply:* moving a point across a line and back would lose them without a word.

## Consequences

* A project's single-line connections and their multi-line counterparts can be compared by the check run.
