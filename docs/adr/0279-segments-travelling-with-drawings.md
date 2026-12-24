# ADR-0279: Segments travelling with what is drawn for them

**Status:** accepted (2026-12-23) · **Spec:** PRE-019, PRE-022, PRE-023, PRE-029, PRE-043, PRE-054 to PRE-056
(T14.22) · Extends ADR-0113, ADR-0278

## Context

On pre-planning and P&I pages a drawn object stands for a segment of the pre-planning. Copies, page copies and macros
took only the drawing: the copy of a pump named the pump it was copied from, and a macro inserted into another project
named nothing at all.

## Decision

* **A copy of a drawing takes its segments along**: the segments that drawn objects on pre-planning and P&I pages name,
  what they hold, the segments above them and the user's definitions and segment templates. Functions on other pages
  only name their segment, as a planning object may have any number of them.
* **Where they go** is said by one map from each segment of the source to a place in the project: *the same as* a
  segment there, or *new below* one. Every way in (paste, page copy, macro, exchanged variant, a macro dropped for a
  segment) only makes this map; one function inserts by it.
* **The proposal** puts new segments into the innermost box around the insertion point, else below the page's structure
  segment, else below the segments designated as in the source, which are made where they are missing.
* **On P&I pages the user is asked** in the *Select structure* window when a macro brings segments and neither a box nor
  the page answers. Nothing is inserted before every placed segment has a place.
* **An exchanged macro variant keeps its segments**, matched by macro ID, then by definition and nearness. Segments left
  without a placement are offered for deletion.
* **A macro's variants are detached**: the structure stored with each has identifiers of its own, so variants drawn from
  the same segments do not share them in the file.
* **The first placement is the main one.** It follows the box it is moved into; when it is deleted the next placement
  takes over. Both are system changes, as the property is not the user's to set.

## Consequences

* Loop numbers are unique in the project unless a tree level is set, so copied loops are renumbered.
* A segment without a drawing in the selection is not copied: *Copy* in the pre-planning navigator is for that.
* Macros saved before this decision hold no segments. They insert as before, without a link.
