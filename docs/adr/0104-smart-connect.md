# ADR-0104: Smart connect

**Status:** accepted (2026-11-18), settings replaced by ADR-0253 · **Spec:** CON-037, CON-038 (T6.38) · **Builds on:** ADR-0037 (autoconnect),
CON-017 (interruption points), the element clipboard of T2

## Context

With smart connect on, moving, cutting and pasting parts of a schematic keeps the connections they had (CON-037):

* **Moving:** a moved symbol connects again where it lands.
* **Cutting:** autoconnect lines leading out of the cut part end in new interruption points on the source page,
  numbered by the project's smart connect settings.
* **Pasting:** pasting the part on another page with "do not modify" gives it interruption points of the same names
  at those connection points.

So the part continues where it was cut out. Pasting into another project makes no interruption points.

The settings (CON-038) say how the interruption points are named:

* the minimum number of digits, with a filler character;
* or an alphanumeric counter over a character set;
* how far from the connection point the interruption point stands;
* the symbol scheme per trade and connection direction.

What exists:

* Autoconnect lines are derived from the placed connection points of a page (`connection::page_points`,
  `autoconnect_lines`), never stored. A moved symbol is redrawn connected where it lands, with or without smart
  connect.
* `interruption::place` puts an interruption point with a name on a page. Its symbol has one connection point,
  and its variants A to D face the four directions.
* Cut and paste keep the copied elements in the application's clipboard.

## Decision

* **Moving needs nothing.** Autoconnect lines are derived, so the requirement already holds.
* **The mode is a user setting**, `user.smart_connect`, under Graphical editing in the settings.
* **Cutting.** With the mode on, the cut computes the page's autoconnect lines before the cut. A line with one end in
  the cut part and the other outside is a *cut line*. For each cut line:
  * An interruption point goes on the source page, at the setting's distance (default 4 mm) from the outside end
    along the line, or at the cut end when the line is shorter.
  * It faces the outside end, so autoconnect joins them.
  * It takes the next free name of the settings' counter.

  The clipboard keeps, for each cut line, the inside end (the copied object and its point) with the name and the
  project's path. Points the cut part shares with each other are not cut lines.
* **Pasting.** A paste in the same project whose clipboard holds cut lines gives each pasted inside end an
  interruption point of the recorded name. It stands at the same distance from the point, in the point's direction,
  facing it. Pasting again, or into another project, makes none: the record is used once and never crosses projects.
* **Naming (CON-038).** A name is the interruption point DT sign and the device block. With a minimum of digits it
  is a number padded with the filler. With the alphanumeric counter, it counts over the character set like
  spreadsheet columns (A, …, Z, AA, …). The next free name skips every name the project's interruption points have.
* **Settings** are project settings:
  * `project.smart_connect.min_digits`;
  * `project.smart_connect.filler`;
  * `project.smart_connect.alphanumeric`;
  * `project.smart_connect.characters`;
  * `project.smart_connect.distance`.

  One interruption point symbol serves every trade: the project has one interruption point symbol. Per-trade symbol
  schemes, property arrangements and the break point at the unused point of two-point symbols are recorded in
  KNOWN-GAPS.

## Consequences

* Cut and paste is unchanged with the mode off.
* A cut's interruption points and the cut are one undo step, and so are a paste and its points.
