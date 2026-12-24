# ADR-0278: Placing pre-planning in the detailed planning

**Status:** accepted (2026-12-23) · **Spec:** PRE-020, PRE-021, PRE-024 to PRE-028, PRE-038 (T14.22) · Extends ADR-0113

## Context

ADR-0113 linked functions to segments by one property and could place a planning object's templates only. Templates and
PLC addresses placed alone, macros exchanged by an update and pages protected against edits need more than that link.

## Decision

* **A link names the segment, and the template or PLC address** the function stands for. The second is a property of its
  own, so everything that asks for a segment's functions stays as it was, and a renewed symbolic address finds its row.
* **One planning object is one device.** All functions made or found for it share its device tag. The product aspect is
  tried first, then a subcounter after the highest given out. Without a product aspect the online numbering decides.
* **A macro placed for a planning object is marked** at each of its objects. *Place macros again* finds it by that mark,
  not by its file name, so a planning object may change its macro.
* **Matching** is by macro ID first (for PLC points with the same direction), then in order by function definition. An
  object without templates and PLC addresses links the macro's first main function and its device; other devices in the
  macro keep their own tags and take only structure identifiers.
* **Generated pages are protected by a source of their own.** The update lifts that protection, works and puts it back
  in one undo step. A user's own protection of a page is never lifted.
* **The update is one undo step** in this order: macros, device tags with symbolic addresses, piping data, parts, values
  of placeholder objects. Replacing parts asks first.
* **Reference data of parts on both sides** follows the project's settings for synchronising devices.

## Consequences

* Two devices planned as one object cannot be numbered apart: plan them as two.
* Macros placed before this decision carry no mark: the update leaves them, and placing them once more marks them.
