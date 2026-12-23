# ADR-0042: Connection symbols and target tracking

**Status:** accepted (2026-11-06) · **Spec:** CON-002…011, GED-048, DEV-022 (multi-connect) · **Builds on:**
ADR-0037 (connection model), ADR-0018 (functions and symbols)

## Context

Angles, T-nodes, double junctions, jumpers and break points shape the course of autoconnect lines; a diagonal
connection joins two points that do not face each other (CON-002…011). The spec says graphical connection symbols
"carry no device/symbol/function/parts data and have no function definitions", that target tracking "is stored as a
property of the symbol", and that tracking through them decides which functions a connection joins and in which order
(first and second targets, CON-003). ADR-0037 already decided that tracking walks a per-page graph of points and lines
and that connection symbols are never targets; it left open how a placed connection symbol is stored.

The function definitions follow the spec's tables (FDEF, checked by a core test) and have no connection-symbol
entries; the symbol model has variants A–H as turns and mirrors (MD-019), and placing a symbol (`component::place`)
creates a function.

## Decision

### A class of its own, not a function

* A placed connection symbol is an object of class `connection_symbol` on its page: insertion point as geometry
  (a diagonal's geometry is its line), the symbol by library, number and variant like a component, and for junctions
  `target_variant`, `specify_targets` and `draw_as_point`. It is page content (`graphics::ELEMENT_CLASSES`), so
  selecting, moving, copying, deleting, turning and flipping work as for any element; its default layer is
  `Symbol graphic.Connections`.
* Not a function: everything that iterates functions as devices (device navigator, DT adoption, numbering, find,
  table editing, block formats, reports later) leaves connection symbols out without being told to, which is what the
  spec asks of them. ADR-0037's sentence "connection symbols are the only placed functions that are never targets"
  becomes: function points are the targets; connection-symbol points never are.
* Logical connection symbols (splicers, line connectors, busbar connection points, T4.7) represent functions and will
  be functions with definitions; interruption points (T4.6) are decided with them.

### The special library

* `connection_symbol::library()` is the delivered, read-only library `Special`: angle (1), T-node (2), double junction
  (3), jumper (4), break point (5), diagonal connection (6). New projects get it with the starter library; a project
  without it gets it with its first connection symbol. Its source is the program, not a file: synchronising and
  updating the project's copy compare against the program's version, so improvements reach projects like function
  definitions do.
* `Symbol::connection` holds the kind and the tracking: per target variant, per connection point, the points a
  search arriving there continues from, first target first. It must link both ways, so a search finds the same pairs
  from either end (validated).
* Every point of an angle or junction lies at the insertion point with its own direction (the "T-connector" exception
  of DEV-022): the autoconnect lines run to the centre and make the corner or branch. Angles and T-nodes turn through
  variants A–D (E–H mirrored, so turning and flipping placed symbols keeps their course); double junctions and jumpers
  look alike in every direction and have only A, their orientation is their target variant.
* The target variants, viewed in variant A:
  * T-node (points up, down, right; the stem right): 1 and 2 enter along the through line from above or below and
    find the straight continuation first, the stem second (CON-003); 3 and 4 enter from the stem and find the upper or
    the lower branch first. CON-004's example is variant 3.
  * Double junction: Vertical 1/2 join up and down straight, the diagonals lead to the right (up) and left (down) or
    the other way; Horizontal 1/2 likewise with left and right. CON-005's example is Vertical 2.
  * Jumper: Below, Right, Above, Left name the common point; from it the first target lies opposite, the second and
    third at right angles, turning alike. CON-006's example is Above.
  * Angle and diagonal: one variant, the two points linked.

### Lines and tracking

* **The line rule, refined.** A forward-facing point connects to a backward-facing point of another object at the
  same place (length zero), else at the nearest place along its row or column; at that place a junction's point is
  preferred to another object's. Any place in between that holds a point blocks the line. The other points of the
  point's own object at its own place neither connect nor block. For components alone this is T4.1's rule.
* **Break points** have no points; a line with a break point on it (within 1 µm, ends included) is not drawn and
  connects nothing (CON-008). "Interrupt connection" puts one on the nearest line within the pick tolerance.
* **Tracking** (`connection::PageGraph`): from each function point along its line; arriving at a connection symbol's
  point, on through the points its tracking lists, in order, each branch to its end before the next (CON-003), until
  function points. The pairs found, each once, are the page's connections; their order is the tracking order
  (`targets_from` gives a generated connection list's order). Source and target are then decided by ADR-0037.
* **Point wiring.** A junction with "Specify targets" off has no order to follow. A net (the points joined by lines
  and connection symbols) that holds such a junction is wired as a chain: its function points, sorted by the
  connection order of ADR-0037 (placement or device tags), each connected to the next. *Alternative considered:*
  linking every point of an unspecified junction to every other, which gives three connections for three ends where
  two wires exist.
* **Fingerprint.** Connection symbols, their target choice and the break points join a page's fingerprint, after the
  part T4.2 hashes; a page without connection symbols keeps the fingerprint T4.2 stored, so no page goes stale with the
  update.

### Display

* The project setting "Display connection junctions as" (GED-048, CON-010): with target specification, point wiring
  (always dots) or as drawn (the junction's own "Draw as point"). A junction without target specification shows a dot
  too: it has no order to show.
* Target marks: from each point that leads to several targets, a diagonal from its leg to the leg of every target
  after the first at a right angle, the n-th target's from n units out, so the order stays readable (a T-node's single
  diagonal; a double junction's two; a jumper's two of different length).
* The scene draws the marks, a dot or a diagonal's line; the insertion point is a *handle*: an item that is hit,
  selected and snapped to but never drawn (`scene::Item::handle`), since the canvas paints point shapes as dots. Break
  points have a handle only while invisible elements are shown (GED-049).

### Inserting

* Commands Angle (F3), T-node (F7), Double junction, Jumper (Shift+F8), Interrupt connection and Diagonal connection;
  the insert center and the symbol selection hand the special library's symbols to them. Each click places one until
  cancelled; Ctrl and mouse movement turn angles and T-nodes and page the target variants of double junctions and
  jumpers; a diagonal takes two clicks and Ctrl turns its points' directions.
* User settings (CON-009): "Draw junctions as" (with target specification / point wiring / either, prompting from the
  last choice) and "Connection symbols with prompt", forced on by the mixed mode (`Settings::forced`, shown locked).
  With the prompt, the dialog (direction, target variant, Specify targets, Draw as point) follows each click.
* Drawing over a connection symbol's insertion point exchanges it in place (CON-007): same object and format, the new
  symbol, variant and target choice, one undo step. A double-click on a junction opens the same dialog as its variant
  list; not for angles.
* Multi-connect (DEV-022): pressed and dragged while placing a symbol, the symbol goes to every position on the row
  where it gets a line to what lies above or below, one step, no properties dialog, each with its proposed DT
  (`connection::multi_connect`, `component::place_many`).

## Consequences

* Connection symbols are excluded from device-oriented features by construction; any feature that should see them
  (the connections navigator's course, reports of logical symbols) names the class.
* The special library is a project library like any other in the libraries dialog; removing it is allowed while no
  connection symbol uses it, and the next insertion loads it again.
* The cache of partials ADR-0037 announced for T4.3 waits for interruption points (T4.6): with all partials complete on
  their page there is nothing to assemble, and tracking costs no more than the line scan it follows.
* Remainders: interruption points as connection symbols, their exchange restriction and search direction (T4.6);
  logical symbols, splicers and busbars (T4.7); connection definition points (T4.4); potential definition and
  connection points (T4.7); cable definition lines and shields (T4.20); propagating changed connection designations
  (T4.7); net definition points switching off target specification (Phase 7); the rotated connection point designation
  setting (T4.10) and the path function text settings (T4.8).
