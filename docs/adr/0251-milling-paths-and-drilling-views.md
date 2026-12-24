# ADR-0251: Milling paths, rework, and what a drilling view shows

**Status:** accepted (2026-12-24) · **Spec:** MFG-001, MFG-006…MFG-008, MFG-010, MFG-012…MFG-014, MFG-016…MFG-018,
MD-058, P3D-021 (T14.13) · **Changes:** ADR-0125 (the tool path), ADR-0126 (exports, drilling views), ADR-0140 (writers)

## Context

ADR-0125 set the cutter's path outside a contour, and ADR-0140 wrote contours without a path: the machine was to find
its own. A cut-out is a hole. A cutter that runs outside its edge makes it larger by its diameter.

## Decision

* **The cutter's middle runs inside the contour by its radius** (`seized_core::milling`), for an outline's record and
  for every cut-out alike. At a corner that points into the hole it goes round the point. A rounding tighter than the
  cutter becomes the cutter's own. A cut-out narrower than the cutter is an error, not a guess.
* **A fin stays as wide as it is given.** The cutter lifts over the fin's width and its own diameter together, since it
  cuts half of itself beyond each end of its path.
* **A user outline is milled by its record** for the machine: its cutter, start point, drill holes and fins. Without a
  record it is milled like a standard cut-out, and that is reported. The machine is the kind of export.
* **Starting points** keep the scheme's distance from corners, and half the cutter's diameter at least. Two contours in
  a row that go to different depths alternate between the tool's two Z lows, so that the sheet under them wears evenly.
* **A cutter belongs to the materials it has a designation for,** and to all when it has none.
* **Rework** (Perforex BC) is a second part in the same file, named with the suffix. It follows the exact contour of
  each rectangle, but only where fins stood. The first program can leave a thickness all round for it. A machine that
  reworks by itself gets the function M50 instead, with the format and Z high the function needs.
* **Restricted areas** of a field are written where the machine takes them (Perforex BC, `KEEP_OFF`).
* **An export runs with the values in its window**, saved or not. The stored scheme is for the next time.
* **A drawing names its code page.** Files up to the 2004 format hold its characters as such and any other escaped;
  later formats are UTF-8. Item silhouettes are off as shipped, because a panel's devices are most of such a file.
* **A drilling view draws each field in the field's own coordinates**, so a door that stands open and a sloping sheet
  have their true sizes. It draws what is mounted there by its visible edges, or as rectangles when that is too slow,
  and user outlines from their files. It is out of date when any of these change.
* **Automatic dimensioning of a drilling view** gives two chains per field, below it and left of it, through the places
  of its cut-outs.
* **The view chooses its legend's form.** The cut-out legend hangs on the cursor like a mounting panel's legend.

## Consequences

* An outline record drawn by the editor shows the cutter's real path.
* The layouts are still our own, not checked with the machines' software (T14.35).
