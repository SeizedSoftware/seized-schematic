# ADR-0132: Automatic interpretation of enclosure logic

**Status:** accepted (2026-11-20) · **Spec:** P3D-034 (T8.14) · **Builds on:** ADR-0120 (part models), ADR-0128 (device
logic objects), ADR-0129 (cloning)

## Context

P3D-034 transfers device logic from a fully defined enclosure to a newly imported, similar one: the same design
family, other sizes.

* **Procedure:**
  * The user selects the imported items and picks one or several template enclosures.
  * With several templates, a results dialog ranks them by a similarity quota, at most 10 entries.
  * The chosen template's definitions and logic are applied to the matching items.
  * The items are grouped under a new "Enclosure" node.
* **Similarity:** the spec names the criteria (the number of items, their sizes and positions, and the descriptions
  of the imported items) but no formula.
* **Unmatched items:** items that do not match stay unassigned for manual definition.

Logic objects are children of an item in its own coordinates (ADR-0128). They can be cloned under another item with
the cloning of ADR-0129.

## Decision

* **Templates** are the enclosure nodes (definition "Enclosure") of the open project's layout spaces. Their items
  are the items directly below them.
* **Every item is reduced to features:**
  * its size, from its local bounds (the loaded model's, else the stored dimensions, as for collision checking);
  * the position of its centre relative to the minimum corner of all centres of its group;
  * its name.
* **Pair similarity** of a template item and a new item:
  * size: 1 − the relative size difference;
  * position: 1 − the position difference over the larger group extent;
  * name: equality of the names, case and blanks ignored;
  * the weights are 0.45 for size, 0.45 for position and 0.10 for the name;
  * the size and position terms are each clamped to [0, 1].
* **Matching is greedy:** the most similar unused pair first.
  * The quota is the sum of the matched pairs' similarities over the larger item count, in percent. A missing or
    extra item therefore lowers it.
  * Results are sorted by quota, at most 10.
* **Applying a template:**
  * A new item "Enclosure" (definition enclosure, no model) is created at the new items' minimum corner, and the
    items are moved below it where they stand.
  * Each matched item takes over the template item's:
    * function definition;
    * name;
    * transparency;
    * logic objects, cloned unchanged in the item's coordinates.
  * Unmatched new items are kept as they are and listed.

## Consequences

* The quota is a heuristic of this program, not the spec's. Its weights live in one function.
* Logic is copied, not scaled. A surface defined on a 600 mm panel keeps its outline on an 800 mm one, and the user
  corrects it with Change size. KNOWN-GAPS records this.
* Part-specific templates (enclosures from parts with 3D macros) and other open projects are not searched yet.
