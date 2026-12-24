# ADR-0189: Extension points and selection formulas

**Status:** accepted (2026-11-24) · **Spec:** ECM-024, ECT-026, ECU-076, ECA-049 (T11.13) · **Amends:** ADR-0173
(component model)

## Context

Variants should not all live in one base library. Each variant lives in a library of its own and attaches to the base
through an *interface* at an *extension point*. An extension point is a placeholder marked as such. Its type is
usually an interface, its multiplicity bounds the count, and its selection formula decides how many components of
each candidate class to insert.

Extension points are filled only by an explicit *update*, never automatically. An update removes invalid components,
adds new valid ones and keeps the rest (ECU-076). It can be scoped to a whole structure, to the components below one
component, or to one extension point.

Interfaces may extend each other (ECT-026). A model variable limits how many candidate classes are evaluated when a
component is inserted into a placeholder by hand (ECA-049).

## Decision

* **Extension points are placeholders with two more attributes:**
  * an extension flag;
  * a selection formula, also allowed on plain placeholders.

  Interfaces list the interfaces they extend in the same field a class uses to list the interfaces it implements.
  `is_a` follows those lists transitively, so a class implementing `IInductive`, which extends `ISensor`, fits an
  `ISensor` extension point.
* **Candidates** for an extension point on a project component are:
  * the classes visible from the component's project (ADR-0172 imports, ECC-009),
  * that can be instantiated,
  * and that are of the point's type.

  They are taken in absolute-name order so that results are reproducible. The model limit (`selection_class_limit`
  on the model root, 0 for none) caps how many are tested for a manual insertion. The update tests them all, because
  it must not silently miss a valid variant.
* **The selection formula is evaluated on the candidate, as it would be placed.**
  * Each candidate is instantiated into a scratch copy of the document under the component, and the formula runs
    with `this` set to it. Its parameters and the enclosing component (`mc`) are therefore visible, and nothing is
    left in the model.
  * `true` means one component, `false` none, and an Integer that many.
  * No formula counts as one.
  * A result that cannot be read (null, an error, another type) also counts as one. The reason goes into the update's
    messages, matching the spec's "instantiated and shown for analysis".
* **Updating is diffing.** For each extension point in scope, the wanted count per candidate class is compared with
  the components the point holds.
  * Components of a class that is no longer a candidate, or beyond its wanted count, are removed; the last ones go
    first.
  * Missing ones are added with free numbered names.
  * The rest are untouched, so their own values survive an update.
  * A manual update whose total exceeds the multiplicity's maximum is refused with an error. Checking the minimum is
    left to model validation (T11.15), as the spec says.
  * "All levels" repeats into the components just added, up to a depth of 32. The spec does not check recursion, but
    an unbounded loop would hang the program.
  * Remove takes out every component an extension point holds within the scope.

## Alternatives considered

* **Evaluating the selection formula on the extension point's owner, with the candidate class passed as a variable.**
  This is cheaper, but the spec evaluates in the candidate's context. A formula reading the candidate's own parameters
  (`$Channels > 4`) could not be written.
* **Filling extension points when a component is instantiated.** The spec keeps updates explicit, because a variant
  library may not be imported yet when the component is placed, as in the tutorial's test procedure.

## Amendment (2026-12-24, T14.26): numbers in the validation, slow selections, interfaces in the editor

* The model validation names every enabled project component whose placeholder holds fewer or more components than its
  number. This is a warning, not an error: an unfinished project says nothing against the libraries, and an error
  would stop the search for unused objects.
* A model variable says from how many candidate classes on an update warns that a selection formula can be slow. It is
  100 by default and 0 for never. The formula cache does not change this: each candidate is tried in a scratch copy.
* The component editor has an Interfaces page with the class's own interfaces first, then the inherited ones, each with
  where it is declared. The General page marks a class as an interface and edits the rules of a level component. Until
  now only an import or a command could set these.
