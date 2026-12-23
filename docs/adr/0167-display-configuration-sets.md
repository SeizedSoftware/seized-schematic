# ADR-0167: Display configuration sets

**Status:** accepted (2026-11-24) · **Spec:** HDOC-011, HDOC-012, HDOC-013, HDOC-018 (T10.70) · **Builds on:**
ADR-0158 (nailboards), ADR-0166 (layers of 2D documents)

## Context

A nailboard's look comes from a named display configuration set: the colours, sizes, prefixes and place toggles of
each kind of object it draws. The project keeps several sets and a default; sets are cloned, renamed, exported and
imported. A set changes no drawing until it is applied. After that, the drawing is drawn by it, and every Update
redraws it the same way. An object marked Avoid display configuration keeps its own look through all of this.

Every Update regenerates the derived content from scratch (ADR-0158). The elements do not survive, so neither does
a property stored on one of them.

## Decision

* **A set is a name and the values that differ from one schema.** The schema is a fixed list of typed settings:
  colour, switch, number or text, each with a default. Some settings show only while a switch is on, such as the
  balloon quantifier under aggregation. Sets are JSON on the project root, with the default's name beside them; a
  set's export file is the same JSON. A project without sets has the built-in Standard set.
* **A drawing names its set.** Applying a set writes the name onto the drawing and runs Update. Update reads the
  drawing's set, or the project default, and:
  * tags every derived element with its role: segment, dimension, control point, pin, pin label, symbol or gap;
  * styles each element from the set by its role;
  * sizes control points and pins;
  * leaves out connectable object symbols when their place toggle is off.
* **Avoided elements are carried by slot.** Before Update removes the derived content, it records each avoided
  element's colour and line type under its slot: the element's source, its role, and its place among that source's
  elements of that role in drawing order. The new element in the same slot takes them back. Update makes elements
  in the same order every time, so a slot holds as long as the harness keeps its shape. A source alone is not
  enough to key on: all of a board's pins share the board as their source.

## Alternatives considered

* **Store the style on the source objects in the 3D document.** A drawing's look would then leak into the
  workspace, and two nailboards of one harness could not differ.
* **Keep derived elements and update them in place.** This would remove the need for slots, but ADR-0158's Update
  regenerates by design. Changing that is a larger decision than display configuration.

## Consequences

* A new styled kind of object is one more schema entry and one more role name.
* When the harness changes shape, an avoided element can lose its slot. It then takes the set's style, which is
  what a regenerated drawing would show anyway.
