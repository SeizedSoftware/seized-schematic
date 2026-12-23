# ADR-0020: Device tag adoption

**Status:** accepted (2026-11-05) · **Spec:** DEV-033…036

## Context

A component without a displayed DT adopts the DT of the component found next in its search direction: for the
IEC reporting direction, the next one to its left at the same height; with the alternative direction, the next one
above at the same X (DEV-033, DEV-035). Rows of contacts thereby belong to the device of the coil at the row's
start. The adoption follows graphical work: moving, copying, deleting and inserting components changes what they
adopt, and renaming the source renames its adopters. Moving with Shift keeps the full DTs and lets the displayed DTs
change instead.

Functions store their full DT as structure and device blocks (ADR-0018, T3.4); device membership, the navigator,
reports and the syntax check read those blocks. Page edits are committed through one funnel
(`commit_on_page_with`), the component dialog through `apply_component`.

## Decision

* **The full DT stays stored; the displayed DT is derived.** A component whose full DT equals the full DT of its
  adoption source shows no DT: it adopts. Every reader of devices keeps reading stored blocks, so adoption costs
  nothing outside the places that place, move or edit components.
* **Adoption is a consequence computed after an edit, in the same undo step.** Before a page edit, the components
  of the page that adopt are noted (their full DT equals their source's). After the edit is applied, each of them
  that still exists and was not given a DT by the edit takes its new source's full DT; a component that finds none
  gets an empty device identifier, with a warning (DEV-033). `Session::commit_edit_then` applies the edit,
  asks a closure for consequences on the edited document and records both as one transaction, so undo restores
  both. Sources are resolved in search order (left to right, top to bottom), so a chain takes the first DT along.
* **Shift skips the step.** A move with Shift held commits without recomputing: full DTs stay, displayed DTs follow
  from the new neighbours.
* **Search direction.** `dt_adoption_search_direction` per function: according to the plot frame's reporting
  direction (0), alternative (1), only from boxes (2). The built-in frames report vertically (IEC: left, alternative
  up); NFPA (horizontal: up, alternative left) and GOST (right/down) come with editable plot frames. "Only from
  boxes" adopts nothing until device boxes exist (T3.11). Same height means the insertion points' Y (X) are equal
  within 0.01 mm.

## Consequences

* A typed empty displayed DT makes a component adopt: the dialog writes its source's full DT.
* Device boxes (DEV-034) add a containment rule to the source search in T3.11; the adoption chain for connection
  point designations (DEV-036) uses the same sources.
