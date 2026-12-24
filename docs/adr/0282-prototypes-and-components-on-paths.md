# ADR-0282: Rapid prototypes as a source of parts, and components on paths

**Status:** accepted (2026-12-24) · **Spec:** HPRJ-063, HPRJ-073, HPRJ-095, HPRJ-096, HWS-008, HWS-010, HWS-011,
HWS-033, HWS-052, HWS-053 (T14.23) · **Builds on:** ADR-0280 (the mouse), ADR-0281 (routes as they run)

## Context

A rapid prototype was made at typed coordinates by a command of its own. It knew none of the design aids, showed nothing
before the click and was drawn as a box. A splice could only be put on a control point, from the document panel.

## Decision

* **A prototype is placed as a library part is.** Its settings make a part in a small document in memory
  (`harness_prototypes::source`), which is one more `Source` beside the library, the bookmarks and the project. Placing
  and drawing take the part from there into the project. So aids, preview, hold and joining are the same code, and
  nothing enters the project before the click. The next click places a part of its own with the next number.
* **A special component goes onto the path it is clicked on** (`At::Path`), in one step to undo. It parts a bundle and
  holds both halves; on other paths it sits on a control point. Remove special component is the way back.
* **It is drawn at its size, but thicker than its path**, so it does not vanish in a bundle.
* **Replacing a leading part follows names.** What runs through a clip point or leading path goes on through the one of
  the same name in the new part. Without one the part is not replaced, and a window says what is missing.
* **The accessories of an assembly that its parts replace** stand under Others in the report as on the drawing: both
  read `harness_report_types`.

## Alternatives considered

* **Putting the prototype into the project when its settings are accepted** would leave unused parts behind each time the
  user changes their mind.

## Consequences

* A prototype's settings are not kept with the project unless they are saved as its defaults.
