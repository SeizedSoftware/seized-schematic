# ADR-0256: Parts on the 2D panel drawn by their macros, turned freely, on any rail

**Status:** accepted (2026-12-23) · **Spec:** GED-072…086, PDAT-025, P3D-043, RPT-026 (T14.15) · **Builds on:**
ADR-0106 (2D panel layout), ADR-0086 (macros) · **Replaces in ADR-0106:** quarter turns, placements as rectangles only,
straight rails only, window legends placed by the program

## Context

ADR-0106 drew every part placement as an axis-aligned rectangle, turned in quarter turns, and counted a rail's
horizontal runs only. The spec wants the part's macro, a free rotation angle, and rails drawn as a line, polyline,
polygon, rectangle or spline. The navigator had four fixed columns, no saved filters and no macro-based tree.

## Decision

**A placement is a body**, `panel_layout::Body`: the lower left corner, an angle and a footprint of width, height and
the four clearances, all in the part's own directions. Its stored geometry is the turned rectangle, as before for an
angle of 0. The angle is that of the rectangle; the property `placement.rotation` with its quarter turns is gone. A
project of an earlier build that turned a part keeps the rectangle it drew.

**The placement rule** compares turned outlines, not their bounds, so turned parts may lie closer than their bounds do.
Two outlines overlap when no side of either separates them; touching is not overlapping. An outline lies on a panel when
its four corners do.

**The handle belongs to the part and turns with it.** "Middle left" of a part turned by 90° is the middle of its lower
edge. The rectangle's reference point on the page would have moved with every angle.

**The graphic is stored on the placement** (`placement.graphic`), as the plain graphics of one macro variant, not as a
reference to the file. A page therefore shows what was placed, also where the macro is missing, and a changed macro does
not redraw drawings silently. The variant is:

1. of the part's graphical macro the preset variant, else the one for panel layouts;
2. else the panel layout variant of its schematic macro;
3. else none, and the placement stays a rectangle.

It is scaled into the footprint and turned with the body. Because it is scaled when drawn, "Update part dimensions"
only changes the footprint.

**Where size and look come from** is one setting of five values. "Macro and dimensions" is the default, since it is a
rectangle for parts without a macro. "Macro" takes the footprint from the macro's bounds. "Manual with macro" asks for the
extension and scales the macro into it. "By preference from macro" takes the macro's own handle.

**Rails.** A rail is any open or closed run of points; curves are flattened. A part stands with its middle on the run
and turned along it, at the free place nearest to the pointer. The search tries both directions in steps and is refined
where the first free place begins. A placement remembers its rail (`placement.rail`), so the navigator lists it below the
rail.

**Panels from the catalogue.** A part classified as mechanics, housing, mounting panel is placed as a mounting panel, not
as a part on one. It is always drawn by its macro, whatever the setting says. Without a macro the program asks whether to
use the part's dimensions, and refuses a part that has neither. A new panel gets the next free device tag with the letters
MP.

**The texts beside a placement or panel** are a property arrangement, as beside a symbol. Its subject is not a symbol
variant but one of two fixed names, `<part placement>` and `<mounting panel>`, as ADR-0103 did for placeholders. The default
shows the legend item or else the device tag at the top left, with the cross-reference docked below. Positions are in the
part's own directions, so the texts turn with it.

**Properties.** A placement and a mounting panel use the dialog of the components with a title and a main tab of their
own. A placement has one part, on the main tab; exchanging it takes over the size, graphic and definition of the new one.
The property table offers all editable properties to add, several at once, and deletes a row with its value.

**The bill of materials** lists, for each entry, where its parts are placed and how they are represented (PDAT-026). A
double click opens the placement's properties, or for an unplaced entry a form for its part.

**The placement check** also compares the panel's mounting site with the main function's "mounting site (describing)",
when both are given. Its severity comes from the check scheme everywhere, placing included.

**The navigator's tree** (`panel_tree`) is built from paths: every part and placement names the levels above it, and equal
levels become one node. Both default trees are therefore one function with one optional level. Its rows are part
references, which identify them better than function, number and variant did. Filters test the reference's data and the
function's, not the part's master data (GED-072).

**Window legends** hang on the cursor one after the other, as the outline of their form, through the tool that places any
embedded report. The program no longer chooses the place. The top left of the form's graphics hangs on the cursor, not
the corner of the page the form was drawn on: that corner lies far from the legend.

**Legend items.** One dialog edits the items of a panel and of a layout space (P3D-043). It replaces "Renumber legend
items", which could only number from 10 in steps of 10. In a layout space there is no common left or top, so it offers
"Automatic" instead of the two directions: by category and group of the function definition in the library's order, then
from the top down, from the left, from the front.

**Assemblies in a legend** are broken into single parts by the setting of the parts list, as in that report. The total
amount is the quantity of the part reference, added up in a row that combines equal part numbers.

**Wiring diagrams.** Taking the devices of a panel needs manual placement. Without it the dialog asks to switch it on.

## Consequences

* Curved rails hold parts by their middle: a wide part on a tight curve stands off it at both ends, as on a real rail.
* A changed macro reaches a placement only when the part is placed again or exchanged.
* The dialogs of placements and panels offer no symbol data, since they have no symbol.
* A panel drawn by hand has a device tag at once, where it was untagged before.
