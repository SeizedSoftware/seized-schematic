# ADR-0236: Working in the 3D view with the mouse

**Status:** accepted (2026-12-23) · **Spec:** P3D-012…016, P3D-022…025, P3D-036, P3D-039, P3D-040, GED-003, GED-013,
GED-018 (T14.8) · **Builds on:** ADR-0128 (device logic), ADR-0169 (shortcuts over the 3D view), ADR-0235 (picking)

## Context

With picking there, some thirty commands work by clicks: they ask for one or two things, show what would happen and do
it. They have to agree on what a click on a rail means, what happens after a refusal, and how to give a value exactly.

## Decision

* **A command is a list of steps.** `tools3d_ui::Command` names what each step picks and its prompt; one loop runs them
  all, draws the preview and calls the function that already did the work for typed values. After a refusal, a collision
  say, the last pick is given back and the command goes on. Commands usually used several times start again until Esc.
* **The surface under the mouse is used at once, and kept once the mouse rests on it.** The preview shows at every
  moment where a click would place. After a second of rest while something is placed the surface is framed and the
  mouse stays on it (P3D-012), until the command ends, **Go to (graphic)** goes to another node or **Release surface**
  above the view lets it go. Right after a click the rest counts only once the mouse has moved: it now lies on what
  was just placed. Where several surfaces meet nothing is kept, since a click asks for one of them. An item in front that has no mounting surface, such
  as a door, is looked through. **Activate directly** shows one surface with what stands on it and places only there.
* **A rail holds what stands on it by the middle.** On a mounting rail or a busbar the point across the rail is its
  centre line, whatever handle is chosen.
* **Everything on a surface counts in the surface's coordinates** (`seized_core::arrange3d`): the handle, several items
  in a row, moving, aligning, spacing, lining up. An item stands on the surface in whose plane its origin lies, so
  nothing new is stored in the document.
* **The body and the door of an enclosure stand for the enclosure** when they are moved or deleted by the mouse. An
  enclosure and a free panel stay on the ground of the layout space; anything else goes onto the surface it is dropped
  on and belongs to its item from then on.
* **Typed values are an extra.** A digit typed over the view starts a value for the step: a point of the surface, after
  the first pick a distance from it, `angle<length`, or one number towards the mouse. No command needs one.
* **The commands are actions** (`view3d.*`) in the scope of the 3D view, so they can be assigned keys, and are offered in
  menus above the view and in its context menu. The typed coordinate fields of the navigators are gone.

## Consequences

* `Duplicate`, `Unite` and `Save as 3D macro` ask for a point where they took numbers or the first item's origin.
* A script cannot place by these actions, because they ask for clicks. Scripts have actions of their own.
* Routing paths and connection points use the same steps (ADR-0239).
