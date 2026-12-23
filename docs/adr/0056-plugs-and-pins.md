# ADR-0056: Plugs and pins

**Status:** accepted (2026-11-10) · **Spec:** TRM-037…045, TRM-012, TRM-034 · **Builds on:** ADR-0039 (terminals and
strips), ADR-0052 (jumpers), ADR-0054 (strip editing), ADR-0055 (numbering terminals)

## Context

A plug is a combination of male and female pins (TRM-037), managed in one of two ways:

* **Combined:** one function per pin, female at point 1 and male at point 2.
* **Separate:** male pins on one plug definition, female pins on its counterpart.

A male and a female pin of one DT and designation are a pair. A direct connection between pins pairs them instead,
which also lets pins of different DTs mate.

Plugs need the same tools as strips:
* inserting pins with DT adoption (TRM-039);
* creating definitions and pins in a navigator, at most one definition per end (TRM-040, TRM-043);
* Pin and Plug definition tabs (TRM-041, TRM-042);
* an Edit plug table with sorting and moving (TRM-044, TRM-045);
* numbering (TRM-034);
* pins' manual saddle jumpers: start, center, end (TRM-012).

## Decision

* **A plug is derived like a strip** (`plug::plugs`): the logical pins and plug definitions of one device key.
  * Pins are ordered by sort code (unset last), then designation by value. Pins have no device positions.
  * `Plug::as_strip` lends a plug to the strip commands: sorting, moving, numbering. `write_order` writes device
    positions for terminals only, and `strip_edit::devices` only uses a terminal strip's devices when the terminals
    match.
* **The end comes from the definition** (`PinEnd`): its name says male and female, female, or male. A pin's
  *assignment to male / female pin end* (automatic, male, female) overrides it.
* **Pairing** (`counterpart`):
  * A pin connected to another pin by a direct connection pairs with that pin.
  * Otherwise it pairs with the pin of the opposite end with the same device key and designation.
  * Combined pins have no counterpart.
  * A plug definition's counterpart is the definition of the opposite end of the same plug.
  * The catalog property *cross-reference to plug counterpiece* is derived: the counterpart's location in the
    cross-reference format.
* **Designations are mandatory.** The component dialog refuses OK for a pin without one, and so does the Edit plug
  dialog. The colon rule of terminals applies to pins too. The check reports pins without a designation, a
  designation used twice on one end, and two definitions of one end.
* **Insertion** (TRM-039) reuses the terminals' mechanism:
  * `strip_along` finds a pin along a pin in the adoption direction, so the new pin takes that plug's DT; otherwise
    it gets a new one.
  * The cursor hint, Shift inversion and last-plug memory are shared with terminals.
  * *Insert > Pin* places starter symbol 25; *Insert > Plug definition* places the new starter symbol 46.
* **Pin jumpers** (TRM-012): in plug order, a run from a *start* pin over *center* pins to an *end* pin joins each
  pin to the next by a saddle jumper. The jumper sits on the pin's own end: point 2 for a male pin, else point 1. The
  connection update generates them like switching jumpers; an open run makes none.
* **The plugs navigator** (`Tab::Plugs`):
  * Views: a tree per plug (definitions, then pins with their end) or a list.
  * Plug menu:
    * Edit plug, Number pins, Sort plug;
    * *Generate plug definition* for each end, disabled where that end exists;
    * *Generate pin* (male and female, male, female), New functions;
    * Properties.
  * Pin menu: the strip navigator's commands. Placed pins dragged onto a page are copied first, like terminals.
* **Edit plug** lists the pins with:
  * an editable designation;
  * the end;
  * the targets at the female and male points;
  * definition, placement, potential type;
  * the counterpart.

  Rows move with Up/Down or by dragging the row number onto another row, with a red line marking the drop. Sorting
  offers delete sorting, numeric, alphanumeric and by position. Numbering opens inside the dialog.
* **Number pins** is terminal numbering on plugs. A selection of pins opens it on plugs, and the pins' online
  designation format applies.

## Alternatives considered

* *Storing the pair:* designations already identify pairs (TRM-037). A stored link would have to follow every
  rename.
* *A separate plug model in parallel to strips:* ordering and numbering are the same algorithms over a sorted list
  of functions, so plugs reuse them through `as_strip`.

## Consequences

* Remainders:
  * T4.20: the cable columns and sorting by external cables.
  * T4.26: Properties (global) and the global-mode tabs.
  * T4.27, the navigator: filters, quick input, list columns, Assign, search results, list with preselection,
    select in tree.
  * T4.27, Edit plug: column schemes, two rows per combined pin with the connection graphic, the targets' function
    texts and placements, block properties, row height, and moving a pin between ends from the editor.
  * Phase 5: parts on plug definitions and pins, the plug diagram and connection point diagram forms, plug diagrams
    with male and female pins on separate pages, and inserting plugs as devices.
  * Phase 6: revision markers.
