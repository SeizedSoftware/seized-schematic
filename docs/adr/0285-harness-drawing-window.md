# ADR-0285: What a nailboard owns, how it is worked on, and how it is printed

**Status:** accepted (2026-12-23) · **Spec:** HDOC-005 to HDOC-011, HDOC-029, HDOC-030, HDOC-033 to HDOC-038,
HDOC-040 to HDOC-048, HPRJ-085, HPRJ-086 (T14.24) · **Changes:** ADR-0158, ADR-0160

## Context

A nailboard and a cable drawing are pages (ADR-0158). Their harness content is derived and is removed and drawn again at
every update. Users also need things on them that nobody derives: a border and a header, print areas, balloons, images,
saved views, hidden and locked objects. Drawn as ordinary page elements these either vanished at an update or were left
behind in the wrong place, and a drawing of three metres could only be printed on one sheet.

## Decision

* **What the drawing owns is an object, not elements.** Borders and headers, print frames, rasters, wire fans, spiders
  and annotations are objects of the drawing document. An update draws them from their objects again. `OWN_CLASSES` in
  `harness_board` lists the classes; one function removes any of them, and deleting its elements on the page deletes
  the object.
* **The look of one object is kept on its source.** Hidden, locked, highlighted, layer, position: stored with the
  drawing by the object's identity, so an update and a comparison see the same object.
* **A border or header is a copy of a library item.** Its fields are filled from the general info of the drawing until
  a user unlocks one. Changes in the library do not change a finished drawing.
* **Print frames are the unit of printing.** A frame has a paper, margins, a scale and columns by rows. Every field is
  one sheet. A drawing with frames prints and exports its frames, one without prints the page. The frame is drawn with
  elements marked as not printed, so the same drawing code serves the screen and the paper. At most 50 fields per frame.
* **"Plot frame" stays the page border.** The program used that word for it already. The print area is a print frame.
* **A template is one file with chosen parts**: border, header, free objects, tables, display configuration, print
  frames, translation. Tables come without their content and fill themselves from the new harnesses.
* **Page tools are placement modes of the editor** (`harness_board_tools`): one click places, Esc ends. Every change is
  one undo step together with the update it causes.

## Consequences

* Rotating a header or drawing a border bigger than the page is a change of one object, and survives an update.
* On Linux and macOS the paper of the frame is passed to the printer driver. On Windows the driver's own dialog cannot
  be read back, so the paper there comes from the frame alone.
* Applying a display configuration of a template that differs from the project's configuration of the same name adds it
  under a new name. It never overwrites.
