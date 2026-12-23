# ADR-0021: The DT context: pages, structure boxes and device boxes

**Status:** accepted (2026-11-05) · **Spec:** EDT-020…031, DEV-034, DEV-056, PRJ-026…033

## Context

A component's displayed DT is what it shows; its full DT is that completed by its surroundings. So far the only
surrounding was its page: the displayed DT is the full DT less the blocks equal to the page's (DEV-032), and a typed
displayed DT takes the page's blocks for the ones it leaves out (DEV-042). Boxes add two more surroundings
(EDT-020…031):

* a **structure box** supplies structure identifiers to the components whose insertion point lies inside it, as
  the page does (EDT-028);
* a **device box** is a device whose rectangle or polygon groups components: one without a DT of its own takes the
  box's (adoption from the box, DEV-034, EDT-021), one with its own DT is nested under the box's, `-A1` with `-X1`
  inside giving `-A1-X1` (EDT-020, EDT-022).

Moving a component in or out of a box, or a box over components, changes their full DT while their displayed DT
stays (EDT-022: shrinking the box so a lamp lies outside restores `-H2`). ADR-0020 already stores the full DT and
derives what is shown, with consequences computed after each page edit in the same undo step.

## Decision

* **A component's DT context** is what surrounds its insertion point: its page's structure identifiers, overridden
  block by block by the structure boxes containing it (outer to inner, the nearest last), and the chain of device
  boxes containing it, outermost first, giving a device prefix (`A1`, `A1-U2`). `device_tag::Context` holds the
  blocks and the prefix. Containment is by insertion point; of overlapping boxes the nearest containing one (the
  smallest) wins.
* **Displayed and full DT are translated through the context.** `displayed(blocks, context)` leaves out the blocks
  equal to the context's and the device prefix; `from_displayed(text, context)` completes a typed DT with the
  context's blocks and puts the prefix before an entered device identifier (nesting). Every caller passes a context
  instead of a page; the page alone is a context without boxes.
* **Page edits keep displayed DTs.** Before an edit the displayed DT of each component of the page is noted in its
  context; after it, components whose context changed get the full DT of their displayed DT in the new context, in
  the same step as the adoption consequences (ADR-0020) and before them. A component with no displayed DT inside a
  device box takes the box's DT, unless a neighbour inside the same box gives one in its search direction.
* **Boxes are page elements.** A device box is a function of a box definition (ReportRole::DeviceBox) whose
  geometry is a closed shape (rectangle or polygon) instead of an insertion point; its insertion point is its upper
  left corner (a polygon's leftmost vertex). A structure box is an element of class `structure_box` with the
  structure blocks it sets and a closed shape. Both draw as their outline in the box layer with their DT inside.

## Consequences

* Device and structure boxes need no membership stored: moving anything recomputes it.
* Turning nesting off (EDT-022, project structure settings) and nested structure boxes (EDT-030) are settings of the
  context computation; they come with the project structure settings (T3.13).
* Pages with changed structure identifiers (T3.13) reuse the same step: their components keep their displayed DTs.
