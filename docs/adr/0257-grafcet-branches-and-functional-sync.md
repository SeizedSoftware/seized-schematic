# ADR-0257: GRAFCET branches and functional placements that follow their source

**Status:** accepted (2026-12-23) · **Spec:** GED-087…089 (T14.15) · **Builds on:** ADR-0116 (operational sequence
sheets), ADR-0011 (groups) · **Replaces in ADR-0116:** one successor per element, functional functions as one-time copies

## Context

ADR-0116 let each step and transition be followed once, so a GRAFCET was a single chain. A sequence that chooses, runs
branches at the same time or returns to its start could not be drawn. A functional placement copied the data of its
function once and went out of date with the next change.

## Decision

**An element names the elements it follows.** `grafcet_follows` is an indexed property, one slot per predecessor. A
divergence is two elements that follow the same one, a convergence is one that follows several, and a loop is an element
followed by one that comes earlier. Nothing else is stored about the sequence.

**The kinds alternate as in the standard.** A transition that is followed by several steps starts them at the same
time; a step followed by several transitions chooses. Both cases need no property: which one it is follows from the kind of
the common element. The double line of the simultaneous case is drawn from the same fact.

**Lines are derived.** `grafcet::after_edit` runs with every committed change and makes the link lines what the elements
and their predecessors say: single lines, the double lines of simultaneous branches, and the way back of a loop beside
the sequence. They belong to the same undo step as the edit. A link has the key `grafcet_link`, so the program knows its
own lines and leaves the user's alone. Deleting such a line ends the relation it shows. Elements that touch need no line.

**Commands.** "Divergence" places the branches below an element in one click. "Convergence" collects branches click by
click, and the last click either places the element they lead to or picks an existing one, which closes a loop.

**Copies keep to themselves.** When a group is copied, references between the copied elements point to the copies
(`graphics::follow_copies`), so two sequences do not mix.

**A functional function names its source** (`functional_source`). After every change of the source, the same hook writes
its tag, definition, function text and states to the functional functions showing it. A functional function without a
source, from a project of an earlier build, stays as it is.

## Consequences

* A line of a GRAFCET cannot be moved by hand: it returns to its place with the next edit. Moving the elements moves it.
* Deleting an element takes it out of the predecessors of the next one, which then begins a sequence of its own.
* Hooks cost a scan of the changed objects per commit; a project without such elements pays for the check only.
