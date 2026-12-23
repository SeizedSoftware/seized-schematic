# ADR-0011: Groups, blocks and stacking order

**Status:** accepted (2026-11-05) · **Spec:** GED-012, GED-025, GED-026, GED-028, GED-056 · **Amends:** ADR-0007

## Context
Elements on a page can be grouped, and groups nested (GED-025). With the Grouping switch on, picking any member
picks the whole group and every command works on it; Shift reaches a single member; with Grouping off every element
is on its own and copies lose their membership. Ungroup dissolves one level. Blocks (GED-028) merge graphics and
language-neutral texts into one unit that is never edited member by member until it is broken up; a block has a name
(written to DXF) and shows how many objects it holds (GED-056). Foreground and Background change which element lies on
top (GED-026); by default the newest does.

ADR-0007 keeps page content as element objects under the page, drawn in creation order (object ids are time-ordered).

## Decision
* **Groups and blocks are objects under the page**, of class `group` or `block`; they are not elements and are not
  drawn. An element, a group or a block belongs to the group above it through the property `group` (the group's id);
  a group inside another names it the same way, which nests them. Members stay children of the page, so everything that
  lists, draws or hits elements is unchanged.
* **A block is a group that is always whole.** Selecting picks the outermost unit: with Grouping on, the outermost group
  or block; with Grouping off (or Shift), the outermost block, else the element. Blocking dissolves the groups in the
  selection first. Break up dissolves a block like Ungroup dissolves a group.
* **Copies carry their groups when the groups go along.** Copying, pasting and duplicating copy the group and block
  objects of what is copied (with Grouping on; blocks always) and point the copies' membership at the copies; members
  whose group stays behind are copied without membership. The element clipboard holds the group objects too, so cut
  and paste keep groups.
* **Empty groups go.** Removing elements removes the groups and blocks left with no members.
* **Stacking order is a property.** `stack_order` (integer, default 0) sorts the page's elements before creation
  order; Foreground gives an element one more than the page's highest, Background one less than the lowest. Drawing,
  hits (topmost first) and selection order follow it.

## Alternatives
* *Members as children of their group:* nesting falls out of the tree, but every query over a page's elements would
  have to walk groups, and moving an element into or out of a group would change its parent (ADR-0004 keeps parents
  stable for references).
* *Blocks as one record holding their geometry (GED-028's "fewer records"):* saves rows, but each member's format and
  layer would need a second representation; the database is fast enough per element (T1.18 measurements).
* *Stacking by reordering ids:* ids are immutable (ADR-0004).

## Consequences
* A block reference counts one reference until blocks can be inserted elsewhere (GED-056); the block's name goes to
  DXF export (T2.26).
* Property priority inside groups (functions before graphics, GED-012) comes with functions (Phase 3).
