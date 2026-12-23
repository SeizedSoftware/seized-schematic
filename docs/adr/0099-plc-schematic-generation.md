# ADR-0099: PLC schematic generation

**Status:** accepted (2026-11-16) · **Spec:** PLC-050…055 · **Builds on:** ADR-0086 (macros), ADR-0088 (placeholder
objects), FUN-028 (placing existing functions through a macro)

## Context

PLC cards are usually configured before they are drawn: imported from a configuration tool, made from an assignment
list or added to the device navigator. They exist as unplaced functions, a PLC box and its points. Drawing them by hand
means placing the same card macro over and over, once for each block of eight channels. PLC schematic generation does
this in one run. It places each card's macro repeatedly on new pages until every point of the card is placed, for each
representation type the user asks for.

Seized Schematic can already place existing functions through a macro (FUN-028, T6.5). A macro is inserted as usual,
its function copies are paired with the unplaced functions they fit, and each pair becomes the existing function moved
onto the page with the copy's graphics. Generation should not need a second placement engine.

## Decision

* **Generation is repeated placement through a macro.** For each device and each requested representation type, the
  device's macro variant for that type is inserted through the FUN-028 path. The unplaced functions of the device in
  that representation are its targets. Insertion repeats while it places at least one more function. It stops when
  nothing is left to place, or when an insertion places nothing; in that case a message names the device. The PLC
  points of the macro are matched to the device's points by function definition and connection point designation, as
  FUN-028 does. A copy that pairs with no point joins the device with the device's DT (PLC-051: unused points get the
  card's DT; PLC-052).
* **Rows are devices.** A row is a PLC device, the main box with all its functions. A device touched by the selection
  is always listed whole (PLC-054). Its macro file defaults to the main part's schematic macro, using the standard-aware
  choice of T6.5. The user may pick another file.
* **The variant of a representation type** is the first variant, in letter order, whose representation is that type.
  A missing variant is a **message**, and the row's status turns red for that type.
* **Status per row.** Green: a file and a variant for every requested type. Yellow: a variant is missing only for a
  type that was not requested. Red: no file, an unreadable file, or no variant for a requested type. Red rows are
  skipped; "Show messages" lists why.
* **I/O overviews (PLC-051).** An overview is not placed from unplaced functions. The overview variant is inserted
  once per card that has none yet. Its functions take the card's DT, become overview functions and are never main,
  so they join the device. The copies keep that DT: a paste mode set by the placing command overrides the project's
  insertion mode.
* **Variables (PLC-051).** The placeholder variables of the rows' macros are columns of the dialog, one per name. A
  row's values are written through the placeholder objects its insertions bring, after the device is placed; an
  assignment naming a variable without a value is left alone. Assign value set fills a row from a set of its macro.
  FUN-028 pairing renames the ids macro boxes and placeholder objects hold, so they bind the existing functions a
  copy became.
* **Wiring macros (PLC-051).** A row names a wiring macro per PLC point, by connection point designation. After the
  device is placed, the macro's variant A goes, for the representation it was saved for, with its handle on the next
  grid point beyond the placed point in the point's direction. The page records each wiring insertion with its card
  (`plc.wiring`), so regeneration removes it with the device. A point not placed or an unreadable macro is a message.
* **Rack overviews (PLC-051).** Rack by rack in the PLC structure's order, each rack's members (the rack first, then
  its cards by position) get variant E, drawn like an I/O overview, on pages of the rack's own, side by side while
  they fit. A rack with a member that is not listed is left out with a message. Rack overview pages carry their own
  kind in `plc.generated`, so I/O overviews and rack overviews regenerate apart.
* **Layout.** Pages are made in this order: single-line, then multi-line, then I/O overviews (PLC-050). Within a type, a page is filled
  macro by macro. The first insertion on a page puts the macro's handle at the page origin, which is where generation
  macros are drawn to be saved. Each further insertion follows the previous one by the previous macro's extent. It goes
  to the right when the plot frame reports vertically, and downwards when it reports horizontally. A macro that would
  leave the plot frame's extent starts a new page. A device's second insertion always starts a new page (PLC-051:
  several macros of one device each get a page). The next device continues on the current page while it fits.
* **Pages.** New pages follow the start page name entered for each type. Each further page takes the next free page
  number after it. Page type and page data come from the macro's source page when it has one, otherwise from the
  representation (single-line or multi-line schematic). A generated page carries the page property
  `plc.generated` with the representation code. Setting it to "No" (empty) protects the page from regeneration.
* **Regeneration (PLC-053).** For the listed devices, the PLC functions on generated pages of the requested types lose
  their placement first: they become unplaced and keep their data (FUN-055); overview functions are deleted, as
  they are drawn anew, and so are the other objects of the same insertions (graphics, placeholder objects). Then the generated pages left without
  elements are deleted, and generation runs. Pages whose flag was cleared are left alone. Their functions count as
  placed and are not generated again.
* **One step.** The whole run is committed in one undoable step through the session.

## Consequences

* All of FUN-028's rules apply unchanged: protection, numbering of the joined functions, template groups and part
  data. A fix to placement through macros fixes generation too.
* The layout uses only the macro's extent and the page's plot frame, with no placement metadata. A macro drawn with its
  handle away from the origin is placed accordingly.
* The dialog configuration is exported and imported as TOML, rows by the card's id.
* Not done here (moved in the plan): the interruption and continuation variants of a rack that overflows its page,
  finding wiring macros already placed at points, the start page name dialog, global Properties, and locking the
  project while the dialog is open.
