# ADR-0132: Automatic interpretation of enclosure logic

**Status:** accepted (2026-11-20, amended 2026-12-24) · **Spec:** P3D-034 (T8.14) · **Builds on:** ADR-0120 (part models), ADR-0128 (device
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

* **Templates** are chosen in a dialog, one or several:
  * layout spaces, enclosures and panels of every open project;
  * parts with a 3D macro. The macro's stored objects are read into a document of their own.
  * A layout space or a macro with a single enclosure stands for that enclosure, and the items directly below it are
    compared. Otherwise its top items are.
* **Every item is reduced to features:**
  * its size, from its local bounds (the loaded model's, else the stored dimensions, as for collision checking);
  * the position of its centre relative to the minimum corner of all centres of its group;
  * its name.
* **Pair similarity** of a template item and a new item:
  * size: 1 − the relative size difference;
  * position: 1 − the position difference over the larger group extent;
  * name: equality of the names, case and blanks ignored;
  * the weights are 0.45 for size, 0.45 for position and 0.10 for the name;
  * the size and position terms are each clamped to [0, 1];
  * below a size similarity of 0.4 the two are never the same item. Large differences leave items unassigned, as the
    spec says.
* **Matching is greedy:** the most similar unused pair first.
  * The quota is the sum of the matched pairs' similarities over the larger item count, in percent. A missing or
    extra item therefore lowers it.
  * Results are sorted by quota, at most 10.
* **Applying a template:**
  * One chosen template is applied at once; several are ranked first and the user picks a result.
  * If the template is an enclosure, a new item "Enclosure" (definition enclosure, no model) is created at the new
    items' minimum corner, and the items are moved below it where they stand. A panel or another macro makes no node.
  * Each matched item takes over the properties in `interpret3d::TRANSFERRED` (definition, name, description, item
    ID, transparency, colour, layer, and the flags for attached, required holes and mounting list) and the logic
    objects.
  * **Logic follows the item's size.** The template item's box is mapped onto the new item's box, axis by axis:
    places, widths, outlines and field sizes are scaled. A mounting grid keeps its pitch and gets as many lines as
    there is room for, because a grid's pitch is a property of the enclosure series, not of its size.
  * Unmatched new items are kept as they are and stay selected.

## Consequences

* The quota is a heuristic of this program, not the spec's. Its weights live in one function.
* Scaling is linear. A margin of 25 mm around a mounting surface becomes 27.5 mm on a panel a tenth larger; Change
  size corrects it.
* A macro file is read again for each comparison. The dialog compares only what was chosen, so this stays short.
* "Inherit superior layers", one of the characteristics the spec transfers, has no counterpart here: a 3D item lies on
  its own layer or on the default one, and no requirement defines what inheriting would do. It is not transferred.
