# ADR-0059: The PLC navigator

**Status:** accepted (2026-11-13) · **Spec:** PLC-012, PLC-014…016, PLC-026, PLC-028, PLC-034, GED-059 ·
**Builds on:** ADR-0040 (the PLC model), ADR-0054 (the terminal strip navigator)

## Context

The PLC navigator (PLC-014, PLC-015) shows every PLC box and point of the project in five tree views or a list. Its
commands are the device navigator's: New, New functions, Delete, Place, Assign, Go to, Properties, Edit in table. A
rack in the rack view opens the Edit rack dialog (PLC-034).

ADR-0040 already derives what the views need: a point's card, CPU, channel and plug designation, and the rack
order.

## Decision

* **Views are derived trees** (`plc_views::tree`): a list of `Node`s with a level, a label and children. A leaf is a
  PLC function. Every PLC function appears in every view; what a view cannot place goes to a group of its own.
  * *DT-oriented:* cards by device key, naturally sorted. Functions without a DT come last, one each.
  * *Address-oriented:* per CPU (the point's first CPU, ADR-0040), its addresses naturally sorted with their
    points. Then "(without address)". Then "(without CPU)" for points of cards with no CPU, and "PLC boxes".
  * *Channel-oriented:* per card, a node per active I/O point by its channel designation, holding the point and the
    points of its channel. Other points follow by DT.
  * *Rack-oriented:* configuration project, station, rack and cards in `plc::structure`'s order. A card's label
    starts with its position (`slot.subslot` with a subslot). Devices without a box come last.
  * *Drive-oriented:* configuration project, the card's first drive, station; cards without a drive under
    "(without drive)".
  * Within a device: boxes first (the main one first), then points by plug and designation.
  * A leaf reads kind, plug:designation, `[address]`, then "(deactivated)" and "(unplaced)" where they apply.
* **The panel** (`Tab::Plc`, *Project data > PLC*):
  * Tree or list, the view picker, Find (by label, keeping the path to a match) and New…
  * The list shows function, automatic function text, address and symbolic address (PLC-015's defaults).
  * A row's pop-up menu has the device navigator's commands. New opens the generate-functions dialog with the PLC
    box definition preselected; the definition can be changed there.
* **Placing an unplaced box** (PLC-012): Place starts the box command with that box. The two corners draw its
  outline, and the box keeps its data and DT (`boxes::place_existing`). Points go through the Place device
  options and symbols, like other functions.
* **Edit rack** (PLC-034):
  * It lists the rack's cards by position: row number, editable position, DT, PLC type designation, editable card
    name.
  * Up and Down reorder rows.
  * *Number Position* numbers the selected rows (or all) in dialog order from a start value by an increment.
  * OK writes positions and names in one step.
  * Rack data typed in table editing (PLC-012) needs nothing more: the rack view reads the same properties.
* **Re-using unplaced PLC functions** (PLC-026, *Project data > PLC > Use existing PLC points…*, or a placed
  function's pop-up menu):
  * *To* lists the selected placed PLC functions (the editor's selection, else the navigator's) in graphical order.
  * *From* holds, slot by slot, unplaced PLC functions ticked in a selection list beside it. *Add* fills the free
    slots in the order ticked; Up and Down move a slot's entry; Remove empties it.
  * Each pair shows its fit (`plc::Fit`):
    * usable: same category and group;
    * a warning: same category only;
    * an error: another category. OK is refused while one remains.
  * OK assigns each source to its target, one step. Assign (FUN-016) does the same: the unplaced function takes
    over the placement and the placed one is deleted. Plug and channel designations follow FUN-032 (ADR-0040).
* **Assigning by frame** (PLC-016): *Assign to selected components* pairs the navigator's selected functions, in
  navigator order, with the components selected on the page (by window or one by one), in graphical order. The
  pairs then go through the same re-use. Function templates come with parts in Phase 5.
* **Moving PLC inputs and outputs** (PLC-028), from the navigator's pop-up menu:
  * Rows are the points of the chosen functions' devices, fixed: the physical points.
  * Each row carries the function data of a point: symbolic address, function text, symbolic address group and
    the sensor/actuator search flag. Designations, plug, channel and address stay with the physical point.
  * Click the row whose data moves, then a free row (one without function data) of the same definition. With
    *Edit channel-oriented* (on by default) the whole channel moves onto a channel of the same layout.
  * OK writes the moves in one step (`plc::move_data`). Placements stay: a placed point keeps its place and shows
    the moved data.
* **Channel symbols on overview pages** (GED-059): a channel symbol is a PLC point of another definition (a variable
  PLC connection point) standing for several points. When it has no counterpart by identity, its automatic function
  text comes from the multi-line PLC point of its card with its plug and first designation (`plc::multi_line_twin`).
  It searches from its insertion point and its first point's direction, like every PLC point.

## Alternatives considered

* *Views as filters of one tree:* the views group differently (by CPU, by channel, by rack). One shape would need
  levels that are empty in most views.
* *Drawing an unplaced box with a symbol:* boxes have no symbol, and a drawn box gives the outline of the card it
  stands for.

## Consequences

* Remainders:
  * T4.27: the navigator's filters, configure representation, quick input, icons per level, revision markers.
  * Phase 5: New device (parts), function templates and part macros, the safety icon. Re-using and assigning
    templates, and moving data onto free templates.
  * T4.27, single re-use (PLC-026): the component dialog's Existing menu lists every device's functions,
    unplaced PLC points included. It adopts their DT, texts and designations, but not yet their PLC data
    (address, symbolic address), and has no next-button.
