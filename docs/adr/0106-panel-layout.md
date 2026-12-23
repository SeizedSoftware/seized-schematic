# ADR-0106: 2D panel layout

**Status:** accepted (2026-11-18), changed by ADR-0256 (graphics, rotation, rails, legends) · **Spec:** GED-072…086, PDAT-025, PDAT-026 (T7.1–T7.4) · **Builds on:**
ADR-0019 (property arrangements), ADR-0023 (devices by DT), ADR-0065 (part references), ADR-0068 (bill of materials)

## Context

A panel layout page shows the mounting panels of an enclosure, with the parts mounted on them drawn to scale
(GED-072).

* **Mounting panels.** A panel is placed from the catalogue as a device, or drawn as a free rectangle with a device
  tag (GED-075).
* **Placing parts.** Parts are placed on a panel only:
  * one at a time, or several abutting with their mounting clearances;
  * as rectangles sized by the part's width and height (GED-074).
* **Locked areas** refuse placements (GED-079).
* **Bill of materials.** A placement belongs to the device of its device tag. Its part references merge with the
  main function's without being counted twice. A placement whose part differs from the main function's is an error
  (PDAT-025).
* **Legends.** Legends number the placements (GED-082).

What exists:

* The panel layout page type.
* The part properties for dimensions (`part.width`, `part.height`, `part.depth`) and mounting clearances
  (`part.mounting_clearance_*`).
* Devices grouped by DT across representation types: multi-line, single-line, overview, P&I and others (ADR-0023).
  Each function of a device is one representation of it.
* Part references as children of a function (ADR-0065).
* A bill of materials over part references (ADR-0068).

## Decision

* **Mounting panels and part placements are functions** with a rectangle for geometry (`graphics::GEOMETRY_KEY`),
  as device boxes are. The function definition library already has both: "Mounting panel" and the "Part placement,
  …" definitions, of report role placement.
  * As functions, they join their device through the DT like any other representation. They appear in the device
    navigator and reports, carry part references, and take the existing DT, protection and project option
    machinery. A free panel "MP1" is therefore a device of the navigator without anything new.
  * **A mounting panel** is its device's main function by default (GED-080 has a main function checkbox on the
    panel). A panel placed from the catalogue carries the panel part and takes its dimensions.
  * **A part placement** has the new representation type **panel layout**. A second new type, **detailed panel
    layout**, shows a part again (for example, enlarged on another panel) without counting it. A placement is never
    main, always carries exactly one part reference of quantity 1 (GED-080), and defines a device even without a
    main function (PDAT-025): such a device raises no "no main function" problem.
  * A placement's rectangle is its part's width and height, its handle the middle of its left edge (GED-074). The
    part's mounting clearances are stored on it (`placement.clearance_*`). Both are stored, so a later change of
    the part shows only after "Update part dimensions" (GED-084).
  * Neither has a symbol. The scene draws the rectangle and the displayed DT, as for a device box. A part's
    graphical macro may stand in for the rectangle once placements by macro come.
* **Locked areas** are rectangles of their own class, `locked_area`, on a panel layout page.
* **The placement rule** lives in `seized_core::panel_layout::check`, with the panels, locked areas and placements of
  the page as its input. A placement's rectangle grown by its clearances must:
  * lie on a panel layout page, wholly inside one mounting panel;
  * not overlap a locked area;
  * not overlap another placement's rectangle grown by its clearances.

  Touching is not overlapping, so clearances abut. Otherwise the placement is refused with the reason.

  **Multiple placement** places each next part beside the previous one in the equipment direction: horizontal left to
  right, or vertical top to bottom. Each one abuts the previous at their clearances, until one does not fit; the
  reason it stopped is returned with the placements made.
* **The bill of materials (PDAT-025)** merges a device's main-function references and its placements' references.
  * A placement's part that the main function also has is that same part, counted once, at the main function.
  * A placement's part the main function lacks is listed in addition, and check message 010001 (class "2D panel
    layout") reports it. This covers a main function without parts.
  * A device with placements only lists their parts.
  * Detailed placements are never counted.

### Placement checks, updates and settings (T7.3)

* **Placement check (GED-081).** A placement contradicts its panel when a structure block the panel names, such as
  `+O1` of `=A1+O1-MP1`, differs at the placement's device (`=A1+O2-K1`). Blocks the panel leaves empty compare as
  anything.
  * Placing shows the message at once.
  * Check message 010002 (class "2D panel layout") reports it in check runs, online where the scheme says so.
  * A new device placed without a schematic takes the panel's structure blocks where its DT names none. A device
    that exists keeps its DT: the check is there to catch it.
* **Update main elements (GED-084)** replaces the parts of each selected device's main function with its counted
  placements' parts. Each part becomes one row whose quantity is the number of its placements. A warning asks first.
* **Update part dimensions (GED-084)** compares each placement with its part's master data: the parts database, else
  the project's copy. Each part with differences is asked in turn. Accepting resizes its placements about their
  handle and replaces their clearances.
* **Rotation and handle (GED-086).**
  * Placements stay axis-aligned rectangles, so rotation is in quarter turns. A turn swaps width and height and moves
    each clearance with its side.
  * A turned placement stores its turns (`placement.rotation`), so an update turns the new dimensions too.
  * The handle is one of the rectangle's nine reference points. Multiple placement converts it to the middle of the
    first part's left edge and abuts the rest from there. Along a rail, the rail gives the handle.
* **Manual input (GED-086)** asks the Extension and distance dialog before each placement. Its defaults come from
  the master data.
  * The extension becomes the rectangle.
  * The horizontal distance becomes the right clearance and the vertical distance the lower one: the gap to the next
    part of a multiple placement.
  * Such placements are flagged `placement.manual`, and dimension updates leave them alone.
* **The defaults** are user settings on the page "Graphical editing/2D panel layout": direction of equipment,
  rotation angle, handle, and apply (dimensions from master data, or manual input).

### Enclosure legends and wiring diagrams (T7.4)

* **The enclosure legend** is report type `enclosure_legend` (RPT-016) with the form type's data elements.
  * It has one record per counted placement of each mounting panel. Records are ordered by legend item; unnumbered
    placements follow in handle order from the top left.
  * The record's device is the panel's DT. Manual selection therefore picks panels, and each panel starts a page.
  * A panel naming an `enclosure_legend_form` uses that form.
* **Page legends** are this report output to pages.
* **Window legends** are the embedded report of one panel (RPT-017), selected by its DT. "Generate window legends"
  places one right of the upper right corner of each panel on the page that neither suppresses its legend nor has
  one already (GED-082).
* **Legend items** are the catalogue's `legend_item` on placements, shown by the scene instead of the DT.
  * Numbering (GED-083) takes a start, an increment and a direction: the given sequence (the dialog's order),
    horizontal (handles left to right), or vertical (top to bottom).
  * "Same number for identical devices" gives placements with equal parts the first one's number.
  * The Edit legend item dialog reorders, numbers and edits a panel's items, and applies them on OK.
* **Wiring diagrams (GED-085, RPT-026).** For device, terminal and pin connection diagrams, the report dialog offers a
  mounting panel. Its devices replace the manual selection in panel order: of the report's own devices, those with a
  placement on the panel. A terminal connection diagram therefore lists only strips, and a pin connection diagram
  only plugs. "Hide devices already reported" leaves out devices that have a device box of their DT.
* **Cross-references (EDT-010).** With "schematic to mounting panel" on for its page type, a placed main function refers to its device's
  counted placements, and a placement to the main function. Both carry the panel layout marker.

## Consequences

* Every existing navigator, report and check sees panels and placements as functions with a representation type.
* Representation codes 11 (panel layout) and 12 (detailed panel layout) are added after Functional (10). Stored
  codes stay valid.
* The "Mounting panel" definition may now be a main function; stored functions keep the main flag they have.
* Placement by a part's graphical macro, rails and ducts as their own objects, and legends follow in T7.2–T7.4 on
  this model.
