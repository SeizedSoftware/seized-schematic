# Graphical Editor, Dimensions, 2D Panel Layout and Sequence Diagrams

## Overview
This area specifies the 2D drawing surface of Seized Schematic on which schematics, mechanical drawings, panel layout drawings and plain graphics are created and edited. It covers cursor and coordinate handling, positioning aids (grid, snaps, orthogonal mode), selection and editing commands, graphic primitives, texts and their formatting, images, hyperlinks and QR codes, dimensioning, direct (in-place) text editing, path function texts, the 2D panel layout (mounting panels, part placements, legends, wiring diagrams) and operational sequence sheets (functional diagrams and GRAFCET). Other areas (symbols and macros, reports, parts management, 3D layout space, numbering, connections) depend on these services and are referenced here only by concept.

## Concepts and data model

| Entity | Key attributes and rules |
|---|---|
| Page | Page type (schematic multi-line / single-line, overview, graphics, panel layout, report...), scale (graphics and panel pages), grid size (page property, mm), form, plot frame, coordinate system (derived from page type). |
| Visible page area | Extent of all elements if no plot frame; otherwise only graphical elements inside the plot frame (texts never counted). |
| Coordinate systems | Graphical (origin lower left, mm/inch, X/Y), Electrical logical (origin upper left, grid increments, RX/RY, default grid 4 mm), Fluid power and Process engineering logical (origin lower left, increments, RX/RY), 3D (X red, Y green, Z blue). Optional base point gives DX/DY or DRX/DRY. |
| Insertion point | Anchor of logical elements and texts (filled square). |
| Element point | Defining point of a graphical element (unfilled square). |
| Graphical element | Line, polyline, polygon, rectangle, circle, arc, sector, ellipse, spline; attributes: layer, invisible flag, line type, projection (lines), fill (closed shapes), geometry. |
| Text | Free text, property text, special text, placeholder text, path function text; attributes: content (multilingual), font slot, size, colour, angle, alignment anchor, row spacing, language mode, text box, alignment box (width, height, flags), leader line, docking, value/unit display, date/time format. |
| Group | Set of elements (nestable) edited together while Grouping is on. |
| Block | Merged record of graphics (and neutral texts) with a single block reference (name, object count). |
| Image / Hyperlink document | Stored by reference or copied into the project (sub-folder named from the source directory). |
| Layer | Carries line thickness, colour, invisible, text box, background flags; elements reference a layer. |
| Dimension | Type (linear, aligned, continued, incremental, baseline, angular, radius), points, offset, value (auto or manual), prefix, suffix, unit, precision, termination, help line settings. |
| Mounting panel | Special device box on a panel layout page with device tag, size, main-function flag, option to suppress window legend. |
| Part placement | Instance of a part on a panel: device tag, part, function definition, representation type (panel layout / detailed panel layout), quantity always 1, handle, rotation, extension and clearances. |
| Locked area | Rectangle on a panel that forbids placements. |
| Enclosure legend | Report listing placements by legend item number; page legend or window legend. |
| Path function text | Text on a logic page supplying the automatic function text of functions in its path. |
| Operational sequence sheet | Overview-type page with a form or GRAFCET layout; functions with representation type "functional". |

Shared behavioral rules:
- Commands may interrupt each other when compatible; the interrupted command resumes afterwards.
- All coordinate-entry mechanisms (keyboard, input box, coordinate dialogs) are available for every drawing and placing command.
- Units: graphical coordinates in mm (or inch per unit setting); logical coordinates in grid increments.
- Fonts are chosen from ten numbered slots per project/company; text formats reference the slot, not the font name.
- Grouping, snap, grid, design mode, orthogonal mode and quick snap are independent toggles in the editor status/ribbon.
- Invisible elements are stored but hidden unless shown by user setting; printing/export of them is a separate setting.

## Requirements
### GED-001 Graphical editor core behavior and multi-window use `[core]`
**Shall:** Seized Schematic shall provide a graphical editor in which schematics and mechanical/graphical drawings (overview drawings, panel layout drawings, scheme drawings, wiring diagrams, plain graphics) are created and edited, with several editor windows open at once.
**Details:**
- Several editor windows may be open simultaneously, for the same project or for different projects.
- Because engineering work involves a lot of text entry, every function must be reachable by keyboard; mouse interaction follows common desktop conventions.
- Starting a command does not necessarily terminate the command in progress. If the two are compatible, the first is only suspended and resumes at the suspension point afterwards (example: zooming while drawing a line suspends the line and, once the zoom is done, drawing continues from the same point).
- Settings exist at two levels: per user (colour scheme, cursor appearance, display of invisible elements, defaults for drawing connections) and per project (units of project pages, display of connection joints, display of connection point designations, and so on).
- Capabilities that the editor must offer: several coordinate systems with an adjustable origin; zooming; positioning aids (grid, object snap, orthogonal mode); copy/cut/paste/delete; later modification of elements and their properties; filled display of closed shapes (ellipse, circle, rectangle, polygon); insertion of raster/vector image files; text docking; hyperlinks on any page that open a linked document.
**Acceptance:** Open two editors on two pages, start a line, zoom, and confirm the line command resumes at the previous point.

### GED-002 Visible page area, cursor feedback and tooltips `[core]`
**Shall:** Seized Schematic shall define the visible page area (used for display, print and PDF output) from the plot frame, and shall give hover feedback and an info tooltip for objects.
**Details:**
- Page without plot frame: the visible area is the extent of all elements on the page.
- Page with plot frame: only graphical elements inside the plot frame form the visible area; elements outside are ignored. Texts are never counted, because they may overhang the frame edge.
- The mouse cursor shape reflects the active command (for example a distinct shape for delete).
- The cursor can also be driven from the keyboard (see keyboard cursor requirement).
- Hovering over an object in the 2D or 3D editor highlights it in a different colour; resting on it shows a tooltip with object information (for a device: its device tag and function definition).
**Acceptance:** Place a rectangle outside a plot frame and verify that "entire page" zoom and PDF output exclude it.

### GED-003 Coordinate systems `[core]`
**Shall:** Seized Schematic shall offer graphical, logical (grid based) and 3D coordinate systems, chosen by page type and temporarily switchable.
**Details:**
- The default coordinate system depends on page type (graphics, electrical, fluid power, process engineering). The user can temporarily switch in the coordinate input dialog. Internally all systems share the origin at the lower-left corner of the drawing area.
- Graphical system: origin lower left; values in mm (or inch if the unit setting says so); status bar shows X / Y.
- Logical electrical system: origin at the upper-left of the drawing area; values are in grid increments (default increment 1; grid unit 4 mm); status bar shows RX / RY. The vertical position of the logical zero is derived from the "uppermost schematic position" value stored in the plot frame; because the logical grid is anchored to the internal origin (0,0 bottom left), that value is only approximate and is rounded to the nearest grid unit.
- Logical fluid power and process engineering systems: origin lower left, values in grid increments; status bar shows RX / RY.
- When a page is enlarged by changing to a bigger format (e.g. A3 to A2) the page grows upward and to the right, so no negative coordinates arise; macros and other content stay at the lower left of the larger page.
- 3D system: all three axes visible in the isometric view; X red, Y green, Z blue.
- Base point shift (see separate requirement) changes the displayed coordinates to relative form: DX/DY (graphical) or DRX/DRY (logical).
**Acceptance:** On an electrical page, set grid to 4 mm and verify coordinate RX=2 equals 8 mm from the logical origin while the status bar shows RX/RY.

### GED-004 Page scale behavior `[core]`
**Shall:** Seized Schematic shall let graphics and mounting panel pages carry a page scale that resizes the drawing area, plot frame and form while keeping most element sizes unchanged.
**Details:**
- The scale is a page property. Changing it enlarges or shrinks the drawing area and scales the plot frame and form accordingly.
- Scale independent (stored values unchanged, so they look larger/smaller relative to the page): sizes of graphical objects, pattern (line type) length, font size of texts, symbol labels, and the numeric value of a dimension.
- Scale dependent (value changes so the object looks the same relative to the page): dimension text font size (value formatting) and the dimension line terminator size.
**Acceptance:** Change a graphics page scale from 1:1 to 1:2 and verify rectangle size values are unchanged while dimension text height changes.

### GED-005 Keyboard cursor control `[core]`
**Shall:** Seized Schematic shall allow the cursor to be moved, jumped to targets and positioned by coordinates entirely from the keyboard.
**Details:**
- Keyboard movement honours the active grid and increment. Moving by mouse is unrestricted; keyboard-driven movement can never leave the drawing area (status bar and ribbon are not part of it).
- Arrow keys: move one X or Y increment; if that would leave the visible section the section scrolls by one increment.
- Alt + horizontal arrow: jump to the next insertion point horizontally; Alt + vertical arrow: next insertion point vertically; no target means no movement.
- Ctrl + arrow: on schematics every insertion point (symbol, box, ...) spawns a virtual crosshair; all intersections of these virtual lines are jump targets in the direction of travel.
- Shift + arrow: scroll the visible section by the increment.
- Shift + Alt + arrow: jump to the next element point in the direction (elements at the same height/path); Shift + Ctrl + arrow: same virtual-crosshair intersection scheme but built from element points of graphical elements.
- Ctrl+Home / Ctrl+End: cursor to top / bottom screen edge; Home / End: left / right edge.
- P key: open a dialog to jump to a specific point; coordinates may be absolute or relative, Cartesian or polar.
- Enter on an insertion point opens the property dialog (logical elements, texts) or starts editing element points (graphical elements: move, rotate, ...).
- Alt + Home: jump to the nearest insertion or element point regardless of grid.
- Tab: step through the element points of the selected element(s) in order.
**Acceptance:** With increment 2 and 4 mm grid, pressing Right moves 8 mm; at the window edge the view scrolls by the same amount.

### GED-006 Default shortcut keys and customization `[core]`
**Shall:** Seized Schematic shall ship a default shortcut key set for editor commands and let users reassign, add and reset shortcuts.
**Details:**
- A shortcut customization dialog allows changing, adding and restoring defaults. Combinations reserved by the OS or by the application itself are rejected with a message; digit keys, plus and minus are reserved for the input box; F1, F4, F6 combined with Ctrl/Shift/Alt cannot be assigned; Ctrl+F6 and Shift+arrow are OS-reserved.
- Default editor bindings (functional list; exact keys configurable): selection window (Space), jump to element points (Tab), change symbol/macro variant (Tab or Ctrl+wheel), change macro representation type (Shift+Tab), create macro (B), duplicate window (D), insert ellipse (E), jump to counterpart (F), group (G), adopt rail length (H), toggle insertion points (I), centered rail placement (J), insert circle (K), polyline (L), insert macro/symbol via insert centre (M, Ctrl+Ins), jump to next function when placing (N), base point shift on/off (O), coordinate input (P), quick snap on/off (Q), rectangle (R), set increment (S), text (T), show/hide invisible elements (U), move (V), orthogonal on (X), zoom window (Z), macro cursor start position horizontal/vertical (x / y), orthogonal horizontal/vertical toggle (< and >), orthogonal toggle (Shift+<), relative coordinate entry (Shift+R), redraw (F5), angle connections (F3, F4, F6), T-nodes (F7 to F10), page navigator (F12), symbol via insert centre (Ins), delete window contents (Del), page up/down for previous/next page, Esc cancel, line break in text (Ctrl+Enter), select all (Ctrl+A), move property texts (Ctrl+B), copy (Ctrl+C), cut (Ctrl+X, Shift+Del), paste (Ctrl+V), edit properties (Ctrl+D), find (Ctrl+F), arc through centre (Ctrl+G), go to (Ctrl+J), rotate (Ctrl+R), path function text (Ctrl+T), undo (Ctrl+Z, Alt+Backspace), redo (Ctrl+Y), insert line (Ctrl+F2), linear dimension (Ctrl+Shift+A), grid display toggle (Ctrl+Shift+F6), show whole page (Alt+3), delete placement (Alt+Del), insert device connection points / interruption points / cable definition / shield / connection definition point / jumper / device box (Shift+F3, F4, F5, F6, F7, F8, F11), nearest point (Alt+Home), jump to cross-referenced function (Alt+PageUp/PageDown), jump from cross-reference to counterpart (Ctrl+click or Ctrl+Space; with Shift opens a new editor window).
- 3D viewpoint shortcuts (top, bottom, left, right, front, back, four isometric corners, define/return home view, rotate view 90 degrees) are defined in the 3D area.
- Many further commands (reports, project print, navigators, checks, message management) have defaults that belong to other areas.
**UI:** Shortcut customization dialog listing command, current key combination, add/change/reset.
**Acceptance:** Try assigning Ctrl+F6 to a command; the system refuses with a message.

### GED-007 Undo, redo and view history `[core]`
**Shall:** Seized Schematic shall provide a per-project, per-user, linear undo/redo history and a separate back/forward history for views.
**Details:**
- Undo steps back one work step at a time in reverse order; redo replays undone steps in original order and is only available after at least one undo. A deleted page can be restored by undo.
- Long-running undos show a progress bar.
- Undo list / Redo list commands open a dialog listing up to the last 50 steps of the current project (undo list: newest at top; redo list: most recently undone at top). Selecting a row auto-selects all rows above it, so steps are undone/redone together up to and including the selected one. The list is kept only for the session; closing the project clears it.
- A print job appears in the list as an entry (since printing writes print info to the page) but cannot actually be undone. Running a non-undoable action (such as parts data synchronization) clears the whole list.
- Back / Forward view commands (assignable via ribbon customization) step linearly through zoom changes and page changes.
**UI:** Quick-access toolbar undo/redo buttons; dialogs "Undo in project <name>" / "Redo in project <name>" (see undo list dialog requirement).
**Acceptance:** Perform 3 edits, open the undo list, select the second row, confirm and verify two edits are undone.

### GED-008 Zoom, scroll and pan `[core]`
**Shall:** Seized Schematic shall offer window zoom, fit-page zoom, stepwise zoom, mouse-wheel zoom/scroll and middle-button panning.
**Details:**
- Line thickness and line type scale with zoom. The zoom level persists when switching pages.
- Window zoom (Z, button): draw a box (or with keyboard: Enter at upper-left corner, move, Enter at lower-right) and the area is shown maximised.
- Entire page (Alt+3 / "Zoom 100%" button): fits the area inside the plot frame to the window; elements outside the frame are disregarded.
- Zoom in / zoom out commands (available through ribbon customization) change magnification by 10 percent per use.
- Arrow keys: if the cursor would leave the editor, the view scrolls by one X/Y increment (cursor never leaves). Shift + arrow scrolls the view; cursor position is kept until it would leave the editor, then it sticks to the edge.
- Mouse wheel behaviour depends on a user setting "word processing style" vs "CAD style". Word-processing style: wheel scrolls vertically (wheel up moves view up), Ctrl+wheel zooms (up = in), Shift+wheel scrolls horizontally. CAD style: plain wheel and Ctrl+wheel swap roles. Zoom centres on the cursor position.
- Pan: hold the middle button and drag; the page content follows; cursor becomes a hand.
**Acceptance:** In CAD style, wheel-up zooms in around the cursor; in word-processing style it scrolls.

### GED-009 Text types and formatting rules `[core]`
**Shall:** Seized Schematic shall support free texts, property texts, special texts and placeholder texts, with full formatting and vertical-script display.
**Details:**
- Free text: placed anywhere. Property text: shows a property of a component beside its symbol. Special text: shows a page or project property (and the path function text) and updates automatically. Placeholder text: used in forms to mark where a record field goes; replaced by actual values when reports are generated.
- Text can be exchanged with other applications through the clipboard; existing line breaks are preserved.
- A direct-editing mode (see direct editing requirement) allows in-place text modification; it shows an editing frame and a status bar indicator.
- Every text can be formatted by size, colour, direction, font, style. Selectable fonts come from the project and company font lists; fonts are not stored inside the project. A special character picker is available from the context menu in text entry.
- Vertical Asian text: fonts whose names are prefixed with "@" render glyphs sideways on a page at angle 0 although horizontal in the editing dialog; setting angle -90 shows CJK characters upright reading top-to-bottom (Latin letters and digits then appear rotated). PDF export and printing show all characters properly oriented top-to-bottom.
**Acceptance:** Enter Chinese text with an @-font at -90 degrees and confirm upright display and PDF output.

### GED-010 Alignment boxes and text fitting `[core]`
**Shall:** Seized Schematic shall allow texts and placeholder texts to be shrunk to fit a defined alignment box, automatically during report generation and manually on command.
**Details:**
- Purpose: forms and pages have limited space; generated or translated text may overflow or overlap in multi-language displays.
- A text is eligible only if four format settings (under "alignment box" on the Format tab) are all on: alignment box active, text width fixed, text height fixed, text fitting permitted. The box need not be drawn.
- Automatic: report generation fits the output placeholder texts.
- Manual: a "Fit texts in alignment boxes" command (ribbon customization) processes the selected texts/placeholders, or selected pages / the whole project in the page navigator (including report pages with the setting, and invisible texts if they were selected). The computed smaller font size is written into the text's font size property.
- Fitting only ever reduces font size; enlarging the box later does not re-grow the font.
- Not possible in the symbol editor and the plot frame editor; not possible for texts merged into a block; for property texts only when the function is placed; for a component it only affects property texts that satisfy the preconditions.
- The four settings can be copied to other texts by format transfer.
**Acceptance:** Set the four options, shrink the box, run the fit command and verify the font size decreases and does not grow again after widening.

### GED-011 Object snap, insertion points, element points `[core]`
**Shall:** Seized Schematic shall provide a switchable object snap that attaches cursor input to insertion points, element points, centres, intersections, perpendicular and tangent points.
**Details:**
- Texts and logical elements (symbols, device boxes) have insertion points shown as small filled squares; graphical elements have element points (start, end, ...) shown as small unfilled squares.
- Snap on (status bar toggle): snap targets include insertion points, element points, midpoints of lines and polyline segments, centres of circles/arcs/ellipses, and intersections of elements; perpendicular and tangent points appear at the cursor while drawing when such a construction is possible. Snap off: those points are neither used nor displayed.
- Independent of the snap toggle, a context menu offers "Perpendicular" and "Tangential" drawing modes (cursor icon changes). Perpendicular mode: lines, polylines, polygons. Tangential mode: lines, polylines, polygons, circles, arcs about a centre, sectors.
- While changing length, intersection handles are shown even with snap off.
**Acceptance:** With snap on, drawing a line near a circle offers a tangent point.

### GED-012 Group editing priority and block editing `[core]`
**Shall:** Seized Schematic shall apply move/copy/delete to whole groups when grouping is active, while property actions target one chosen object using a defined priority.
**Details:**
- With the Grouping toggle on, delete/copy/move etc. act on the full group; property dialogs and context menu items act on a single member: logical objects (functions) take preference over graphics.
- With several functions in a group, the representation type decides priority in this order: multi-line, overview, pair cross-reference, additional multi-line representation, additional fluid power representation, additional P&I representation, single-line, P&I diagram, external.
- The user can instead click a specific function to be the target: jump functions, popup menu and property dialog then refer to that function, while move/delete/copy still use the whole group. Graphical components are ignored in this manual choice.
- Clicking a graphic or a "graphical" representation component selects the highest-priority function in the group; if none exists (group contains only graphics, texts, graphical components) the objects are edited as a block.
- Individual element points in a group are reachable by keyboard.
- Temporarily turning Grouping off (or holding Shift) allows block editing of graphic members.
**Acceptance:** In a group with a multi-line and a pair cross-reference function, opening properties edits the multi-line one.

### GED-013 Input box for numeric entry `[core]`
**Shall:** Seized Schematic shall provide a floating input box next to the cursor for typing coordinates, angles, lengths and radii during drawing and editing commands.
**Details:**
- The box has two header rows (current action; expected input as hint) and an entry line. Opacity is a user setting. It can be switched on in settings and in the editor; the two switches are kept synchronised.
- Each command defines the sequence of values to enter (for a line: point as X and Y, or angle and length).
- Two numbers separated by a blank are X and Y of a point, in graphical coordinates (origin lower left), in mm or inch per the unit setting. Only the first point is absolute; later points are relative to the previous one. Decimal separator follows the OS locale (comma or point).
- Enter commits the value and clears the box; the box closes after the last value or when the action ends. While it is open, command shortcut keys are unavailable; Esc cancels input.
- Supported for: inserting line, polyline, rectangle, circle, arc, sector, text, dimensions; editing: rotate, duplicate, move, flip, scale, stretch, cut, change length, fillet, chamfer; 3D: inserting rail, duct, enclosure, mounting panel, locked area, logic item; 3D editing: placement with length, change length, rotate about axis, define mate point and handle.
**Acceptance:** Draw a line, enter "250 180" then "45<200" and verify a 200 mm line at 45 degrees from (250,180).

### GED-014 Rotating and flipping symbols, macros and graphics `[core]`
**Shall:** Seized Schematic shall rotate and flip graphic elements by arbitrary angle/axis and symbols and macros only in 90-degree steps via symbol and macro variants.
**Details:**
- Graphic elements: any angle, any mirror axis. Symbols and macros: rotation in 90 degree steps and flipping across a horizontal or vertical axis only, since the action is realised by swapping variants.
- Symbols: rotating uses variants A (0), B (90), C (180), D (270); flipping uses the mirrored variants E to H, choosing the variant lying on the opposite side of the mirror axis (e.g. flip of A across one axis gives E, across the other gives G). The placed property texts (displayed device tag, cross-references...) turn/flip with the symbol. The symbol library must define the variants accordingly.
- Macros (symbol macros and window macros): all objects inside the macro box are recognised; logical information (displayed tag, connection point designations) is retained, graphical information (symbol graphic position, property text position, variant) is taken from the matching macro variant. If a required macro variant does not exist, objects are transformed from their symbols and a system message reports it (also for other inconsistencies). Holding Shift forces symbol-based transformation; Ctrl+Shift does the symbol-based transformation but keeps the original macro.
- Transformation point: default pivot is the symbol's first connection point; each symbol variant can define its own transformation point (coordinate relative to the variant's insertion point, e.g. "2.0/2.0") as an optional symbol property, used to correct offsets between graphic and connection points.
**Acceptance:** Rotate a valve symbol three times by 90 degrees and verify variants B, C, D are used in sequence.

### GED-015 Trim, extend, fillet and chamfer `[core]`
**Shall:** Seized Schematic shall provide cut-off, change-length, fillet and chamfer commands for precise construction of graphical shapes.
**Details:**
- General: only one element at a time. For grouped elements the user must ungroup, turn Grouping off or hold Shift. Splines are not supported, and ellipses cannot be cut by splines or ellipses.
- Cut off: removes the clicked section of line, polyline, polygon, rectangle, circle, arc, sector, ellipse. Section boundaries are intersections with other elements and/or end/corner points: between two intersections, between an intersection and an end point, or between end/corner points. A line-only element that crosses nothing is erased wholly. Command repeats until cancelled (Esc or "Cancel action").
- Change length (lines and arcs): click an end, move in the desired direction; the opposite end stays fixed. With the input box, a signed delta (positive extends, negative shortens) is typed, never an absolute length. With snap on, ends, snap points and intersections are targets; intersection handles are shown even with snap off.
- Fillet: for enclosed angles under 180 degrees (open, non-meeting lines cannot be joined). Applies to corners of two radiating lines, line-polyline, polyline-polyline, polyline corners (open and closed) and rectangles. Result between two lines: an arc of the specified radius is added and lines are shortened; with other elements an arc segment of a polyline is created. A rectangle becomes a four-segment polygon starting at the former rectangle start point. Radius is chosen by mouse distance or input box, and persists for subsequent corner clicks until the action ends. Radius can later be edited per polyline segment in the polyline properties (a straight segment can be turned into an arc segment by entering a radius).
- Chamfer: symmetric cut at an enclosed angle below 180 degrees; both lines are shortened by the chamfer width measured from the corner point; between two lines an extra line is added, otherwise an extra polyline segment; rectangle becomes four-segment polygon likewise. Width persists until the action ends. Works on single elements inside a group.
**Acceptance:** Fillet a rectangle corner with R16 and verify the result is a polygon with an arc segment and a second corner click reuses R16.

### GED-016 Cursor increment setting `[core]`
**Shall:** Seized Schematic shall allow the keyboard cursor step size to be set in grid increments or drawing units.
**Details:**
- The increment applies from the current cursor position. Logical mode: value in grid increments (minimum 1; grid 4 mm and increment 2 gives 8 mm). Graphical mode: value in mm or inch.
- On graphics pages the graphical increment is used only if no grid is active; an active grid (e.g. 16 mm) overrides it.
- A checkbox switches the dialog between graphical and logical coordinates.
**UI:** "Select increment" dialog: checkbox for graphical coordinates, increment field, OK. (Also see increment dialog requirement.)
**Acceptance:** Set graphical increment 5 mm with no grid; arrow key moves 5 mm.

### GED-017 Coordinate base point shift `[core]`
**Shall:** Seized Schematic shall provide an optional movable coordinate base point used for relative coordinate display and entry.
**Details:**
- Activated by command; the cursor is placed where the new base point goes; drawn as a small coordinate cross. Status bar changes to DX/DY (graphical) or DRX/DRY (logical). Remains until a new page is opened or the command is repeated.
- Relative entry normally refers to the last placed point; the base point, if set after the last point, takes over that role. Input box coordinates also use the base point but always in graphical coordinates regardless of page system.
- During a drawing command after the first point, entered values (absolute or relative) define the next point. If relative entry begins with no start point it is handled as absolute. With no active command, the cursor jumps to the entered coordinate (the view may scroll).
- Example: with a line started, shift base point to a corner, enter relative X=50, Y=20 to end the line 50/20 mm from the corner.
**Acceptance:** Set base point, enter relative 50 / 20 and verify the point lies at base + (50,20).

### GED-018 Grid display, snap to grid, align to grid `[core]`
**Shall:** Seized Schematic shall support a configurable grid with independent display and snap toggles and an align-to-grid command.
**Details:**
- Insertion and element points are placed on grid points; in 3D layout spaces a line grid is used and points sit on line crossings.
- Grid size is a page property (not for layout spaces), shown in the status bar, chosen from defaults or typed. Up to five grid sizes can be stored per user, separately for 2D and 3D, and selected from a status-bar drop-down.
- Grid display on/off and snap-to-grid on/off are independent. With snap on all subsequent actions land on grid points.
- Align on grid moves selected objects so their significant points (start points, curve ends...) lie on the grid. Objects not on the grid may become unreachable if snap is switched on afterwards.
**Acceptance:** Draw off-grid, select, run Align on grid, and verify the endpoints coincide with grid points.

### GED-019 Quick snap `[core]`
**Shall:** Seized Schematic shall provide a quick snap mode for picking symbols and for snapping symbol connection points onto connection lines.
**Details:**
- Toggle in status bar. Selecting: with quick snap on, holding Q before moving over a symbol makes its insertion point a strong snap target (small circle shown).
- Placing: after choosing an insert action (e.g. insert centre, symbols), pressing Q makes the symbol's connection points pulled toward existing or possible connection lines (small double-cross shown).
**Acceptance:** With quick snap, placing a symbol near a wire pulls its connection point onto the wire.

### GED-020 Design mode `[core]`
**Shall:** Seized Schematic shall provide a design mode in which edits require explicit pick of the element, a start point and a target point.
**Details:**
- Toggle in status bar. While on, area selection is not used for move/delete/duplicate; the element is picked by clicking, and the user defines a start (reference) point and a target point.
- Example: move a rectangle so its centre (found via auxiliary diagonals) lands on a line's start point.
**Acceptance:** In design mode, move a rectangle by reference centre point to a line end and verify exact coincidence.

### GED-021 Orthogonal mode `[core]`
**Shall:** Seized Schematic shall restrict cursor movement to horizontal and/or vertical on demand.
**Details:**
- Shift+< turns on free orthogonal (both axes; four-arrow cursor); < turns it off. Pressing < once from off restricts to horizontal (two-arrow cursor), again to vertical, a third time off.
- While drawing, after the start point, X or Y keys also switch it on; < turns off. Intended for aligning insertion points horizontally/vertically when inserting symbols.
**Acceptance:** Press < twice and verify only vertical movement is possible.

### GED-022 Display toggles and diagnostic overlays `[core]`
**Shall:** Seized Schematic shall provide view toggles for insertion points, invisible elements, empty texts, property names, connection point designations/descriptions, cable connection points and external targets.
**Details:**
- Insertion points: toggle (I) shows black squares at symbols' and texts' insertion points to enable selecting them for property editing.
- Invisible elements: toggle (U) makes invisible elements visible and editable in graphical, symbol, form and plot frame editors; also a user setting, plus a user setting deciding whether invisible elements are printed/exported.
- Empty texts: toggle highlights empty texts with a placeholder string so they can be selected and deleted. Empty special texts (empty page/project properties) are not shown by this toggle; they are found via insertion points and deleted one by one.
- Property names: user setting that shows names instead of values for all placed properties in all projects (useful when editing macro properties on a mounting panel).
- Connection point designations/descriptions: visibility is controlled by layer management (property placement layer, sublevels for designations and descriptions). Project setting "display rotated connection point designation" switches between two symbol-defined sets (normal and 90 degree rotated, e.g. for DIN-style editing); the symbol must define both sets.
- Cable connection points: toggle marks connection points of functions with the cable-connection-point logic property with an arrow; automatic cable generation considers only such points (or functions defined as cable connections). The flag is set in the connection point logic dialog.
- External targets: toggle marks external connection points (internal/external property in connection point logic) with an arrow to ease target tracking, e.g. which terminal-diagram page shows the target.
**Acceptance:** Place a function with an external connection point, enable the toggle and verify an arrow appears.

### GED-023 Selecting elements `[core]`
**Shall:** Seized Schematic shall support click, multi, window and select-all selection.
**Details:**
- Click selects; filled shapes are selectable by clicking inside. Ctrl+click toggles members (Ctrl+Space by keyboard).
- Window selection: dragging left-to-right selects elements fully inside; right-to-left also selects partially inside. Ctrl+click removes one element from the selection.
- Keyboard area selection via a "highlight area" command (ribbon customization): Enter sets first corner, arrow keys open the frame in any direction, Tab switches between the two corners, Enter ends.
- Ctrl+A selects all on page/form; Esc deselects.
- Selected elements are drawn in a different colour.
**Acceptance:** Window-select right-to-left and verify partially covered elements are included.

### GED-024 Clipboard, duplicate, delete and move `[core]`
**Shall:** Seized Schematic shall provide copy, cut, paste, duplicate, delete and move for selected elements, including drag-and-drop variants.
**Details:**
- Copy/cut puts elements into the application clipboard. A user setting enables multiple clipboards; then a dialog asks for a description on copy/cut and paste offers a chooser. With a single clipboard each copy/cut overwrites it.
- Paste: choose Insert, move the cursor to the position, Enter. Pressing X or Y while pasting aligns the copy horizontally/vertically with the original. Pasting can target another page.
- Copying table cells from property tables stores HTML on the clipboard so spreadsheet pasting includes the column header; pasting as plain text omits it.
- Ctrl+drag with left button copies. Plain drag moves; Ctrl+drag copies; with the input box, holding Ctrl while confirming the last input copies instead of moves.
- Duplicate: single page only. Choose element, place the first copy, enter total count in a dialog; the system creates that many copies at the same spacing.
- Delete (Del or menu) removes elements permanently without clipboard; undo can restore. Area delete works by frame; command-first workflow requires area selection. Ctrl+A then Del clears a page entirely (components and graphics); redraw refreshes display.
- Move: pick elements, menu Move, place with Enter; originals removed.
**Acceptance:** Duplicate a rectangle with total 5 and verify 4 additional copies at equal spacing.

### GED-025 Element groups `[core]`
**Shall:** Seized Schematic shall let users group, ungroup and nest groups of elements, and toggle whether groups are honoured.
**Details:**
- Group/Ungroup need the Grouping toggle on. Ungroup dissolves one level (sub-groups remain). Groups may combine groups and loose elements (nesting). 3D objects in layout spaces can be grouped, moved and duplicated.
- Plot frames and forms are special: not selectable, so never groupable. A symbol is the smallest unit and cannot be decomposed into graphics. Symbols can be grouped freely.
- With Grouping on, selecting any member selects the whole group and all commands act on the group; Shift+move moves a single member while keeping membership. Shift also temporarily bypasses grouping for properties and insertion points access.
- Grouping off: all elements individual; copies lose group membership; Group/Ungroup unavailable.
- Grouping also governs grouped functions of a device group.
- Docked texts must not belong to different groups.
**Acceptance:** Group two items, delete one with Grouping off and verify the other remains.

### GED-026 Arrange: distribute, align, front/back `[core]`
**Shall:** Seized Schematic shall provide commands for even spacing, alignment and z-order of elements.
**Details:**
- Space horizontally / vertically: only for elements with insertion points (texts, symbols, placed functions); simple graphics are not handled well. The first and last element define the span, others are spaced evenly in between. Grid is not considered; run Align on grid afterwards.
- Align horizontally / vertically: only for elements having a single insertion point. The alignment line passes through the midpoint of the two elements farthest apart. Afterwards run Align on grid to restore grid positions.
- Foreground / Background: places the selected element at the top or bottom of the stack; default stacking has the newest on top. After editing a sent-back element, redraw (F5) re-applies the stored order.
**Acceptance:** Select 4 symbols, space horizontally and verify equal gaps between first and last.

### GED-027 Background images and layers `[core]`
**Shall:** Seized Schematic shall support background layers whose elements sit beneath everything (even auto-connect lines) and are not selectable unless background editing is on.
**Details:**
- Image files, graphics and imported DXF/DWG content can be background. A layer in layer management carries a Background flag.
- To make an element background, set its layer in the Format tab of its properties to a background-flagged layer (e.g. a default wallpaper graphic layer). It then is not selectable.
- "Edit background" command (toggle) makes background-layer elements selectable and editable (double-click to open properties); toggle off to restore.
**Acceptance:** Assign an image to a background layer, verify it can't be selected, enable Edit background and verify it can.

### GED-028 Blocks of graphical elements `[core]`
**Shall:** Seized Schematic shall let users merge graphical elements into a block (single record) and break it up again.
**Details:**
- Rationale: fewer records, faster database access.
- Selection of only graphics and language-neutral texts: creates a block plus a block reference showing it. Selection of exactly one component plus graphics/neutral texts: graphics form a block shown as part of the component, component behaviour unchanged.
- Existing groups in the selection are dissolved before blocking. If the selection holds more than one logical object (or a logical object together with language-neutral texts beyond the single-component case above), a message is shown and block creation is cancelled.
- Created blocks are not individually editable; "Break up" restores individual elements.
**UI:** Edit block reference properties dialog (see that requirement).
**Acceptance:** Block three lines; verify clicking selects the whole block; break up and verify each line is selectable.

### GED-029 Rotate, flip, scale and stretch commands `[core]`
**Shall:** Seized Schematic shall provide interactive rotate, flip, scale and stretch commands for selected elements.
**Details:**
- Rotate: pick pivot, rotate with mouse, click to end. Flip: define mirror axis by start/end points. Symbols (alone or in selection): rotate only in 90 degree steps, flip only about horizontal/vertical axis. Inputs can come from the input box. Holding Ctrl creates a rotated/flipped copy, leaving the original (with input box: hold Ctrl at final confirmation). Macros: see rotate/flip rules (Shift/Ctrl+Shift).
- Scale: pick origin, enter scaling factor in the Scale dialog; elements grow/shrink about the origin; texts scale including font size.
- Stretch: frame-select element points (of rectangles, lines, polylines), then drag; fully enclosed elements move as a whole. Dimensioned points update their dimension. Only graphics may be stretched, not components.
**UI:** Scale dialog with scaling factor.
**Acceptance:** Scale a rectangle by 2 about a corner and verify dimensions double.

### GED-030 Convert component to graphic `[core]`
**Shall:** Seized Schematic shall convert a placed symbol/component into plain graphics, discarding logic.
**Details:**
- Result has no logic information, is excluded from reports and cannot revert to a functional device (unlike a "graphical" representation-type component). Use: internal circuits drawn inside device boxes.
- Symbols inserted in symbol, form or plot frame editors become graphics automatically.
- After conversion, Ungroup exposes individual graphic parts.
**Acceptance:** Convert a contact symbol and verify it disappears from the device report.

### GED-031 Text editing, docking and property text movement `[core]`
**Shall:** Seized Schematic shall allow editing text properties, docking texts to a main text and manually moving or resetting property texts.
**Details:**
- Double-click a text opens its property dialog (Text and Format tabs); OK applies immediately.
- Dock: pick a text and a main text; the docked text keeps its own colour, size, font, style but takes angle and orientation from the main text and moves as a block with it; prevents overlap when a one-line text becomes multi-line. Mainly for component property texts. It stores its former position and returns there when undocked. Docked texts must not belong to different groups.
- Property text docking in the component properties Display tab: a docking direction is configured per property; docked properties show no leading symbol; Dock/Undock context actions change state.
- Move property texts: command activates property text handles (small square frames) on clicked components; drag with mouse; leader lines (defined under border settings) follow. Contact image can be moved manually. Texts must be undocked. Holding Shift reduces the snap step to one quarter of the grid. Selection stays until another is chosen or cancelled.
- Reset: removes all manually moved/copied property texts of selected symbols and restores the symbol's default property text set.
**Acceptance:** Dock text B to A, move A and verify B follows; undock and verify B returns.

### GED-032 Copy and assign format `[core]`
**Shall:** Seized Schematic shall transfer format and display settings from one object to others of the same type.
**Details:**
- Select source, Copy format, click targets (one by one or by area), Assign format; Esc cancels. Mixed target types: only matching type receives the format. Commands also exist in the Edit tab.
- Transferable per type: Display tab settings (normal items, terminals, terminal definition texts, pins, plug definition texts, cables, device boxes, PLC boxes, structure boxes, macro boxes, interruption points, connection definition points, potential definition points, PLC and bus terminals, shields, part placements, mounting panels); Format tab settings (cables, device/PLC/structure/macro boxes, shields, part placements, mounting panels, path function texts, texts, lines, curves/sectors/circles, ellipses, rectangles, polylines, splines, dimensions). The complete content of the tab is transferred.
- Grouped symbols and symbol macros: per symbol the following are recorded: symbol number, position in library, schematic path sequence, object type. Matching priority: object type, graphical sequence, symbol number. Group-to-group: assignment occurs if the source symbols also exist in the target; if the target has extra symbols not in source a message appears and nothing is assigned; extra source symbols are ignored; if the target has more identical symbols than the source, the source sequence is reused from the start (e.g. source 3 NO contacts "1,2;3,4;5,6" onto 5 contacts gives "1,2;3,4;5,6;1,2;3,4").
- Group-to-single symbol and single-to-group: the matching symbol must exist in the group, else a message; Shift separates the group and copies directly from the chosen symbol.
**Acceptance:** Copy format from a lamp and assign to a rectangle; nothing changes for the rectangle.

### GED-033 Drawing lines, polylines, polygons and rectangles `[core]`
**Shall:** Seized Schematic shall let users draw lines, polylines, polygons and rectangles (two construction methods) with continuous placement until cancelled.
**Details:**
- Line: start point then end point; repeats until Esc or "Cancel action". Orthogonal mode constrains direction.
- Lines support an optional projection (extension beyond both ends, useful for centre lines) enabled in the line's format properties; a default centre-line layer exists.
- Polyline / polygon: click successive points; finish with Space bar or "Complete polyline". A polygon automatically closes from last to first point.
- Adding segments: selecting a polyline shows squares at its corner points and at segment midpoints; dragging a midpoint inserts a new corner and increases the segment count by one.
- Rectangle by start and opposite corner (dragged in any direction), or "rectangle through centre": centre then a corner.
**Acceptance:** Draw a polygon with 4 clicks and Space; verify a closing segment exists.

### GED-034 Drawing circles, arcs, sectors and ellipses `[core]`
**Shall:** Seized Schematic shall provide circle, arc, sector and ellipse construction methods.
**Details:**
- Circle by centre + radius; circle through 3 circumference points.
- Arc or sector about a centre: centre, radius, then first and second angular points. Arc through 3 points: first and second points, then pull out the circle to fix the arc.
- Ellipse: centre, then pull out to set size.
- All commands repeat until cancelled. Radius entry may use tangent mode (see perpendicular/tangent requirement) and the input box.
**Acceptance:** Draw a circle through three clicked points and check it passes through all three.

### GED-035 Perpendicular and tangential construction `[core]`
**Shall:** Seized Schematic shall draw lines perpendicular or tangent to existing objects and radii that touch a tangent.
**Details:**
- Perpendicular (line, polyline, polygon): choose Perpendicular in the context menu (cursor icon changes), click the target object (line, rectangle, circle, ...); while the end point is not yet fixed the start point slides along the selected segment; a further click fixes the end (or next polyline corner).
- Tangential (line, polyline, polygon): same with circle, arc or sector targets; start point slides along the target.
- Radius through tangent: for circle / arc about centre / sector, set the centre, choose Tangential, move to the target; a preview shows once a tangent point is reached; click to create.
**Acceptance:** Draw a line tangent to a circle and verify it touches at exactly one point.

### GED-036 Drawing splines `[core]`
**Shall:** Seized Schematic shall draw splines defined by two end points and two control points giving tangents.
**Details:** Order of entry: start point, end point, first and second control points; repeats until cancelled; input box supported; spline properties tab exists (coordinates of the four points).
**Acceptance:** Create a spline and verify four editable points.

### GED-037 Coordinate entry while drawing `[core]`
**Shall:** Seized Schematic shall allow absolute and relative coordinate entry for start/end points and symbol insertion points during any drawing command.
**Details:**
- Start and end points can both be entered, or start picked by mouse and only the end entered; combinable with the input box (which always uses graphical coordinates regardless of page system). For symbols only the insertion point is entered.
- Absolute: the Coordinate input command opens a dialog; OK moves the cursor to the coordinates, acting as a click point for the active command. Repeat for the end point.
- Relative: after placing the start point (by mouse + Enter or absolute entry) the Relative coordinate input command accepts either X/Y distance from the start or angle and length (for a rectangle: diagonal length).
- On graphical pages with an active grid, a relative entry in mm is applied as the closest matching grid step, not exactly.
**Acceptance:** Start a line at (10,10) via coordinate input, then relative 30 at 0 degrees; end point is (40,10).

### GED-038 Coordinate input dialog `[core]`
**Shall:** Seized Schematic shall provide a dialog to jump the cursor to absolute coordinates in a chosen coordinate system.
**Details:**
- Shows current cursor position; X and Y fields for target. Entries are relative to the origin of the selected system.
- Coordinate system group: Graphic (origin lower left, mm), Electrical engineering (origin upper left, grid increments), Fluid power (origin lower left, increments), Process engineering (origin lower left, increments). Defaults to the page type's system; switching is temporary and changes the base point.
**UI:** Fields X, Y; radio group coordinate system; OK/Cancel.
**Acceptance:** Switch to electrical system, enter 5/3, and verify cursor lands at 5 and 3 grid steps from the upper-left origin.

### GED-039 Relative coordinate input dialog `[core]`
**Shall:** Seized Schematic shall provide a dialog to move the cursor by an offset from its current position.
**Details:** Fields: Distance X and Y (positive or negative; displays the active coordinate system and current position), Angle (direction from current position), Length. Editing X/Y updates angle/length and vice versa. With the grid on, length-based jumps snap to the grid and are therefore approximate.
**UI:** Distance X/Y, Angle, Length, OK.
**Acceptance:** Enter angle 90 and length 20 and verify the cursor goes 20 mm upward.

### GED-040 Select increment dialog `[core]`
**Shall:** Seized Schematic shall provide a dialog to set the keyboard increment separately for X and Y.
**Details:** Shows current increment; X and Y fields; checkbox "Use graphical coordinates" chooses drawing units (mm/inch) versus grid increments for logical coordinates.
**UI:** Current increment X, Y; checkbox; OK.
**Acceptance:** Set X=2, Y=1 grid increments and verify differing horizontal and vertical key steps.

### GED-041 Inserting text `[core]`
**Shall:** Seized Schematic shall insert free texts via a properties dialog followed by placement.
**Details:**
- Sequence: command, enter text on the Text tab (status bar shows the data-entry language), set Format tab (size, colour, alignment, border/alignment box settings), OK, place on page.
- Context menu in the text field offers special characters and line breaks (Ctrl+Enter).
- Checking "Path function text" makes it a path function text (see path function text requirements).
**Acceptance:** Insert a two-line text and verify the line break is kept.

### GED-042 Text properties: Text tab `[core]`
**Shall:** Seized Schematic shall provide a Text tab for entering and editing texts in graphical, form, plot frame and symbol editors.
**Details:**
- Opened on insert and via properties of a text or path function text; in form/plot frame/symbol editors multiple texts can be selected and edited together.
- Fields: Text (multilingual entry; context menu depends on field type); "Path function text" checkbox converts between plain and path function text and, when default layers are used, moves the text between the default text layer and the default path-function-text layer (other layers unchanged); "Do not translate automatically" prevents online and offline translation; on OK the system checks language neutrality and, if the text has translations, asks whether to remove them (Yes makes it language-neutral and deletes translations). With the box unchecked, language-dependent texts are translated automatically.
- Status bar shows the current input language.
**Acceptance:** Tick "Do not translate automatically" on a translated text and confirm translations are removed after Yes.

### GED-043 Inserting image files `[core]`
**Shall:** Seized Schematic shall insert raster images (JPG, BMP, ICO, PNG, TIFF, GIF) either as a reference or as a copy stored in the project.
**Details:**
- Flow: select file, choose storage mode in the copy dialog, then drag a frame; the original aspect ratio is kept.
- Copy: placed in the project's image folder inside a sub-folder named from the source directory. Reference: only path stored; image refreshes when the page is opened.
- Tooltip shows file with source directory for references; for stored images also the storage type (manual or automatic copy) and location.
- Backup includes project-folder images; referenced images only if the backup option to copy referenced files is on. A "store documents" synchronisation command can later copy referenced files into the project and change the storage type.
- Deleting a page does not delete copied images; compressing the project removes unused stored images and documents.
- Missing source file: a rectangle with the file path is displayed.
- Drag and drop of an image from the OS file manager inserts it.
- Report pages can show a part's image through a placeholder text whose display mode is set to image.
- In the symbol editor the dialog differs: store in the symbol library (survives master data synchronisation, symbol import/export, but not auto-updated) vs keep reference.
**UI:** Select image file dialog; Copy image file dialog (Keep source directory, Copy, Overwrite with prompt); Store image file dialog for symbols (Keep source directory, Transfer back).
**Acceptance:** Insert a PNG with Copy and verify it exists under the project image folder.

### GED-044 Image file properties `[core]`
**Shall:** Seized Schematic shall provide an Image file tab with file info, size, aspect and angle.
**Details:** Fields: File (name and source directory; indicates referenced vs copied), Display size (coordinate values or percent of original), Keep aspect ratio, Angle (relative to X axis). On the Format tab for images only layer and invisible can be changed.
**Acceptance:** Set 50 percent size with aspect lock and verify both dimensions halve.

### GED-045 Hyperlinks `[core]`
**Shall:** Seized Schematic shall place hyperlink texts that open files, web pages or e-mail addresses.
**Details:**
- Created through the hyperlink command; in the Hyperlink tab enter the Document (file, URL or mailto address) and a display text.
- For files, a copy dialog (Keep source directory / Copy / Overwrite with prompt) decides referencing vs copying into the project's document folder (sub-folder named from source directory). URLs and mail addresses are never copied and are always opened at source. Opening a mail address starts the installed mail client with a new message.
- Place like normal text. Open with Ctrl+click (hand cursor), or select and use an "Open hyperlink" command; visited links do not change colour. Ctrl+drag copies the hyperlink.
- Automatic detection: a property value that is a hyperlink becomes a hyperlink when placed in the editor, also when output in reports via placeholder text, and in exported PDF.
**Acceptance:** Ctrl+click a hyperlink to a PDF and verify the document opens.

### GED-046 Hyperlink properties tab `[core]`
**Shall:** Seized Schematic shall provide a Hyperlink tab with document, text and description.
**Details:** Fields: Document (browse for file, paste URL or file path, or e-mail such as a mailto address; "insert path variable" menu entry opens a path-variable picker; links should start with http:// or https:// for universal behaviour, e.g. in PDF export); Text/designation (multilingual; defaults to file name without extension when a file is chosen); Description (optional).
**Acceptance:** Select a file and verify the displayed text defaults to its base name.

### GED-047 QR codes `[core]`
**Shall:** Seized Schematic shall generate QR codes from free text, URLs or property values and place them on pages and reports.
**Details:**
- Placement: first corner, drag a square. In the QR code tab, a "block format" field holds text or a format built from properties (picker dialog with separators). Empty format yields an empty code. Hovering shows the content as tooltip. Properties allow only start point (X, Y) and size (height/width) to be changed; no other format settings.
- Encoding default UTF-8; project setting offers Shift JIS (needed for Japanese).
- Cannot be rotated or flipped.
- Reports: a placeholder text with display mode "QR code" outputs a QR code per value; the alignment box size determines code size.
- If the content is a URL or e-mail, "Open hyperlink" opens it.
**Acceptance:** Generate a QR code from a URL and verify tooltip shows the URL and Rotate is refused.

### GED-048 Project settings: graphical editing general `[core]`
**Shall:** Seized Schematic shall provide project-level settings for connection junction display, property arrangement, macro boxes, path function text search and related display behavior.
**Details:**
- Display connection junctions as: with target specification (normal connection symbols such as T-nodes and double junctions showing the order of targets), point wiring (always drawn as dots), or as drawn (as chosen at insertion). User settings separately control drawing of connection symbols.
- Display rotated connection point designation: default off. When on, the 90-degree rotated designation set from the symbol is used; also influences the terminal/pin designation property.
- Also insert macro boxes (schematic projects only; effective only when the macro project's macro box setting says "from project settings"): when on, inserting window/symbol macros (and inserting a device that has a macro stored) also inserts the macro box with macro name, source project and parts assignment, allowing later update and later removal at project compression; when off only the components are inserted, and a device insertion then ignores the parts assignment held in the macro box.
- Insert macros referencing (macro projects only): when on, macros whose usage type is "defining" are inserted into a macro project as "referencing" macros with a source project entered (updatable, few edits allowed at the box); when off they are inserted as "defining" without source.
- Reverse search direction for PLC connection points: normally path function texts are searched against the connection direction first and then with it; the checkbox reverses.
- Use alternative property arrangement: for symbols following the GOST convention (device tag right/upper-right) switches special-library symbols with an alternative arrangement to it ("default (alternative)"); symbols without such arrangement are unaffected.
- Extend path function text on the schematic path: when on, the path function text is looked up anywhere within the same schematic path (as limited by plot frame), searching left to right and bottom to top and taking the first found; when off, only a text directly above/below the component's insertion point counts. Applies to general functions in schematic projects only (terminals, shields, PLC points differ).
- Draw structure boxes with recess: upper-left corner is cut out for the device tag and docked properties (requires property texts positioned upper-left inside, e.g. arrangement "upper left, inside, 0"); alternative tag properties (full, identifying) may be used; off draws plain rectangles.
- Apply property arrangements from the project: user-defined arrangements are stored per project and tied to a symbol variant (for part placements in layout space tied to the function definition). On copy/paste of pages or functions across projects and on macro insertion, identical or non-existent arrangements keep their name (and are created if missing). If a same-named but different arrangement exists, the checkbox decides: on, the project's arrangement is applied and the name kept; off, the function's own arrangement is kept and renamed "User-defined".
- Do not use new property configurations from macros: when on, user-defined properties arriving via macros (also via forms, plot frames, etc.) are flagged "do not use anymore", hidden at objects and removed when the project is compressed; off keeps them visible.
- Text box: default width and height for text frames, adoptable from text property dialogs.
- Model view: background colours for shaded model views.
- Min. font size for check: threshold used when checking for undersized texts (including those shrunk by fitting).
- QR code coding: UTF-8 or Shift JIS.
- Project fonts: see font settings requirement.
**UI:** Settings page with those groups and fields.
**Acceptance:** Switch to point wiring and verify all T-nodes are drawn as dots.

### GED-049 User settings: 2D graphical editing `[core]`
**Shall:** Seized Schematic shall provide per-user 2D editor settings.
**Details:**
- Colour scheme: white, black or grey background with element colours adapted; individual colours for: symbols whose function has graphic/external/pair cross-reference representation; symbols with additional representation types; invisible elements; highlighting of connections of the same potential / signal / net. Colour picker for each.
- Scroll behavior: as for word processing, or as in CAD (wheel/Ctrl+wheel semantics, see zoom requirement).
- Cursor display: full crosshairs or small cross.
- Default grid sizes A through E (five user grid sizes selectable from the status bar).
- Show invisible elements (drawn in a different colour); Print / export invisible elements (to PDF, DXF; off prints only visible ones).
- Show tooltip: info tooltip on hover (2D and 3D).
- Show property names instead of values (all projects; default off).
- Deactivate anti-aliasing: sharper but possibly stair-stepped rendering of circles and oblique lines; default anti-aliasing on.
**UI:** Settings page "2D".
**Acceptance:** Select black scheme and verify background changes with element colours adapted.

### GED-050 User settings: 3D graphical editing `[ext]`
**Shall:** Seized Schematic shall provide per-user settings for the 3D layout space view.
**Details:**
- Colours: shading background 1 and 2; collision indication; active mounting surface; active copper bundle.
- Default grid sizes A to E for layout spaces.
- Simplified representation applies to: terminal strips (block definition; default on, shown as simplified block) and 3D macros, rails and wire ducts (default on, reduced to cuboids). The simplified view is toggled per layout space.
- Middle mouse button mode: either "rotate, Shift pans" or "pan (default), Shift rotates".
**UI:** Settings page "3D".
**Acceptance:** With "pan, Shift rotates", middle-drag pans and Shift+middle-drag rotates.

### GED-051 User settings: property dialogs on insert `[core]`
**Shall:** Seized Schematic shall let users decide whether a property dialog opens right after inserting specific objects.
**Details:** Three flags: when inserting connection splicers / line connectors; when inserting shields; when inserting routing points and routing paths (topology). If on, the properties dialog appears immediately to enter device properties.
**Acceptance:** Enable the shield flag and verify the dialog opens after placing a shield.

### GED-052 User settings: input box `[core]`
**Shall:** Seized Schematic shall provide input box display and transparency settings.
**Details:** Always show input box (2D) and (3D) as separate checkboxes, kept in sync with the editor toggle. Transparency without focus and with focus, each in percent, maximum 85.
**Acceptance:** Enter 90 and verify it is rejected or clamped to 85.

### GED-053 Font settings (company and project) `[core]`
**Shall:** Seized Schematic shall maintain a list of ten permitted fonts at company and project level.
**Details:** Fields Font 1 to Font 10 chosen from system-installed fonts (OpenType-flavoured fonts unsupported by the original; Seized Schematic may decide to support them), with preview. Project fonts have priority over company fonts; a project font missing on the machine falls back to the company entry. Copy actions (such as inserting a macro) use the target project's list. Text format dialogs list fonts in slot order, and a text refers to the slot, so changing a slot updates all texts using it. Fonts must be installed on every computer that uses them.
**Acceptance:** Change Font 3 and verify texts using slot 3 re-render.

### GED-054 Graphical element format properties `[core]`
**Shall:** Seized Schematic shall provide a Format section in the properties of graphical elements (and closed comment graphics) with layer, visibility, line type, projection and fill.
**Details:**
- Geometry sections per element type: line, polyline, rectangle, arc/sector/circle, ellipse, spline (coordinates and lengths).
- Layer: assigns the layer's display properties (line thickness, colour, invisible, ...).
- Invisible: yes/no; element stays in project; shown/printed per user settings.
- Line type: most line types only render correctly when selected through layer (some standard ones excepted). Line types containing extra graphics (for P&I diagrams) are ignored for arc/curve elements (drawn continuous, other attributes kept). The extra symbols have fixed sizes and may be unrecognizable with big changes in pattern length/thickness; double lines show as single at tiny thickness.
- Projection: lines only; length 12 times the line thickness per DIN; snap points and dimensions unchanged.
- Fill (closed elements only; also comments with closed graphic): no fill; single-colour (option to use a colour different from the line); fill pattern (P&I pages only: predefined pattern picked from searchable list by name/description, scaling by predefined percentages without changing line thickness, rotation counter-clockwise from X); single colour with pattern (both).
**Acceptance:** Set fill to single colour with different colour and verify interior colour differs from outline.

### GED-055 Text format properties `[core]`
**Shall:** Seized Schematic shall provide a Format tab for all text-like objects (texts, special/placeholder/path function texts, comments, hyperlink labels, dimension texts, image files, QR codes).
**Details:**
- Available hierarchy sections: Format, Text box, Alignment box, Value/unit, Position, Date/time. Dimensions, hyperlinks and images only get Format (images: only layer and invisible); QR codes only QR section; Value/unit applies only to special and placeholder texts; Date/time only to special texts.
- Format: Alignment (12 insertion-point anchors: upper/middle/basis/lower for left, centre, right; the imported-legacy special orientations shift texts down 2 mm and horizontally 5 mm); the alignment also positions the alignment box and the angle rotates it; any angle allowed; Font (from the ten slots); Invisible; Row spacing (1 = single, 2 = double; single = 1.9 times the font height of capital M); Language (all displayed languages arranged vertically or horizontally per project display-language list; one variable language per translation setting; language-neutral; or a fixed language). An alignment box overrides vertical/horizontal arrangement.
- Text box: Draw text box = from layer / rectangle / ellipse / oval (rectangle plus two semicircles; project size refers to the rectangle only) / none. Size from project setting (else fits the text). Activate leader line draws a line to the function; leader lines follow when property texts are moved.
- Alignment box: activate; draw (graphic style or invisible); width and height (zero = none); text width fixed (wrap at word boundaries, extend down/up per alignment; word longer than the box is split); text height fixed (lines extend sideways; user line breaks replaced by blanks, blanks before the break removed, after the break kept); remove breaks; never hyphenate words (long words overflow); fit graphic (do not fit / always / only when too large); text fitting permitted (needs the previous three). Fit command in editors; placeholder texts auto-fit at report generation.
- Display (placeholder texts only): text, QR code or image file for a property; box size controls the output size; nothing is shown if impossible. Use cases: hyperlink as QR code in a device list, part image in reports, documents on process-control loop data sheets.
- Value/unit: Displayed measuring unit (default unchanged; else chosen from hierarchical physical-dimension tree with base units marked; unit systems outside SI follow US definitions; for length-type dimensions can follow project/user setting); Display = all / hide unit / hide value / only first value / only unit; Decimal places (or take from user length-unit setting); Decimal places variable (no trailing zero padding but rounding still applies); Zero as blank for numeric properties. Conversion rules: if the string has units from two groups only one is affected; a number without unit is assumed in the base unit of the chosen display unit; display unit of a different group makes all values treated as base unit of the chosen one (750 W shown in mV becomes 750000 mV). Example: "750 W" displayed as kW with 3 decimals gives 0.750 kW.
- Position: Docking direction (below, above, right, left) set on the main text and applying to the whole block; Centered (none, all texts, first text, first two, first three) centring relative to the main text's insertion point incl. line spacing except after last; docked texts have these grayed out; X / Y coordinates in graphical system.
- Date/time: date format and time format default to project settings; individually overridable for date/time special texts.
- QR code section: start X/Y and size.
**Acceptance:** Set Value/unit to kW with 3 decimals for "750 W" and verify "0.750 kW".

### GED-056 Block reference properties dialog `[core]`
**Shall:** Seized Schematic shall show block properties and allow naming and breaking up.
**Details:** Number of objects (read-only); number of references (currently one); name of referenced block (written to DXF/DWG on export); Break up block button.
**Acceptance:** Name a block, export DXF, and verify the block name.

### GED-057 Undo and redo list dialogs `[core]`
**Shall:** Seized Schematic shall provide dialogs for undo and redo lists.
**Details:** Up to last 50 steps since opening the project; kept only while the project is open; redo list is cleared on any new action. Columns: Action and Page (empty if the action cannot be tied to a page, e.g. tabular edits). Selecting a row selects all rows above; popup "Select all". A print job is listed but not reversible.
**UI:** Dialogs "Undo in project" and "Redo in project", opened from quick-access toolbar.
**Acceptance:** Edit on page 3, open the undo list, and verify Page shows 3.

### GED-058 Path function text principle and automatic function text `[core]`
**Shall:** Seized Schematic shall let a single text placed in a schematic path supply the function text of all components in that path, via an automatic function text property.
**Details:**
- Purpose: avoid typing a function text on each component. Used by PLC cross-reference generation, terminal diagrams and parts lists. Without a manually entered function text, the path's text is used in reports.
- Each function has two properties: Function text (manual) and Function text (automatic). The automatic one is read-only: it equals the manual text if that is non-empty, otherwise the matching path function text.
- Default adoption requires the path function text's insertion point to be directly above or below the component's insertion point. With the project setting "extend path function text on the schematic path" the whole path is searched (left to right, bottom to top, first found wins). If the plot frame has only columns or only rows, the whole path applies; if it has both, only a text in the same field (column and row) is taken.
- When displaying the automatic function text on a page, line breaks from either source are removed (they would disturb PLC overview and report pages).
- A path function text otherwise behaves like a graphic text (same orientation options). It lives on its own default layer separate from ordinary texts.
- Placing a function from a navigator onto the page takes over the path text if one exists. Returning a function to the navigator reverts its function text if the text came from the path (not if entered directly). Cut and re-insert elsewhere (another place or project) likewise recomputes function texts that were derived from the path.
**Acceptance:** Place a path function text above a relay and verify its automatic function text shows it; shift the text away and verify it becomes empty unless the extend setting is on.

### GED-059 Path function text evaluation rules `[core]`
**Shall:** Seized Schematic shall evaluate path function texts with defined search order per object kind, only on logic pages.
**Details:**
- Evaluated only on logic pages (multi-line, single-line, overview). Elsewhere they behave as ordinary graphic texts.
- On PLC overview pages, PLC connection points and channel symbols lacking their own function text behave specially: the automatic function text shown is that of the corresponding connection point on the multi-line page (which may itself come from a path text). For channel symbols the transfer uses the symbol's insertion point, not the I/O point position.
- General functions: the plot frame's reporting direction decides whether the path is searched top to bottom or left to right; the text farthest up (or left) wins. Applied to every function (main and auxiliary). Connection lists use the function text of the component at the connection target; device tag lists and parts lists use only the main function's text.
- Cables and shields: take the path text via the graphically first associated connection definition point; if none, from the insertion point of the cable definition line / shield.
- Terminals, pins (and the same for shields, cables, conduits): vertical reporting direction: search upward in the same path starting at the terminal, then downward, then the paths to the left of the terminal entirely from bottom to top. Horizontal direction: search left in the same path, then right, then the paths above entirely from right to left. Multi-level terminals evaluate per level; connection lists use the level that was the target, parts lists use level 0.
- PLC connection points and device connection points: first search against the connection point direction, then along it. Project option reverses the order. If nothing is found, the function text of the connected sensor/actuator is shown. A further PLC project option "extended adoption" searches the entire schematic path like terminals: for connection direction up or down, take from the left (down-then-up search for up-facing points, up-then-down for down-facing); for left or right direction, take from above (right-then-left for left-facing, left-then-right for right-facing).
- Channel symbols follow the first connection point's direction.
- Terminal strip definitions, plug definitions and potential connection points do not evaluate path function text (manual text only).
**Acceptance:** Terminal X2:1 with a text below it in the same path takes it; with none in its own path, text from the left path is used.

### GED-060 Inserting and editing path function texts `[core]`
**Shall:** Seized Schematic shall insert path function texts on logic schematic pages like graphic texts.
**Details:** Only on pages with multi-line or single-line representation. Text tab entry (with special characters, Ctrl+Enter line break), Format tab as for texts. Place with the text's insertion point aligned to the component's insertion point. Edit by double click (Text and Format tabs); clear the "path function text" box to convert to ordinary text. Stored on the dedicated path function text layer.
**Acceptance:** Insert, edit, convert to normal text and verify it no longer feeds the automatic function text.

### GED-061 Dimension types and anatomy `[core]`
**Shall:** Seized Schematic shall provide dimensions with value, dimension lines, line terminations and help lines, in seven types.
**Details:**
- Types: linear (horizontal or vertical only), aligned (any angle, parallel to the measured points), continued, incremental, baseline, angular, radius.
- Dimensions use object snap and are independent of the grid; results can be changed afterwards; prefix and suffix can be predefined; arrow and help line styles can be chosen for different standards.
- Line weight and colour of dimension lines and help lines come from the layer (default dimension layer: 0.25 mm, blue); colour of the value text is a property of the dimension (Format tab).
- Value: normally centred on the dimension line, default font height 3.5 mm (depends on type), movable afterward, overridable for unscaled lengths; prefix/suffix (e.g. "Diameter 10 mm"); decimal places configurable, trailing zeros not shown; unit can differ per dimension.
- Line terminations: usually arrows, other marks available; may be omitted individually for space (left and right independently); dimensions on arcs allow arrows only.
- Dimension line: drawn outside the object between the two help lines, 0.25 mm thick; subsequent chain dimensions align to the first; value readable from below or from the right.
- Help lines: parallel, normally perpendicular to the dimension line, extending 2 mm past it, 0.25 mm thick, can be suppressed.
- Page scale influences the dimension text size and termination size but not the dimension value (see page scale).
**Acceptance:** Create each dimension type and confirm the listed components appear.

### GED-062 Linear and aligned dimension creation `[core]`
**Shall:** Seized Schematic shall create linear and aligned dimensions from two measuring points and an offset.
**Details:** Pick start point, pick end point, move the mouse perpendicular to set the offset and click; help lines are drawn to that height; value centred by default; repeat until cancelled. Holding Ctrl while picking a measuring point enables mid-point mode (see centre-point requirement).
**Acceptance:** Dimension a 100 mm rectangle edge and verify "100" is shown centered.

### GED-063 Continued, incremental and baseline dimensions `[core]`
**Shall:** Seized Schematic shall create chained dimensions that reuse the previous point as the next start.
**Details:**
- Continued: each new end point starts from the previous end point; each segment has its own value (its own length); subsequent dimension lines use the height and direction of the preceding one, value centred in the section.
- Incremental: values are computed from the common start to each end point; all lines at the same height; value placed at the segment end; a first total dimension then partial ones is possible; later points may lie inside or outside the first. A project option displays the start value (also applied to existing incremental dimensions).
- Baseline: the base point is reused as every start; value computed from start to each end; lines at staggered heights (spacing per DIN standard), value centred in the section; later points may lie inside or outside the first.
- Common flow: start point, first end point, offset click, then further end points until cancelled.
**Acceptance:** Baseline-dimension three points and verify three lines at increasing heights with values from the base.

### GED-064 Angular and radius dimensions `[core]`
**Shall:** Seized Schematic shall create angular dimensions and radius dimensions for circles and arcs.
**Details:**
- Angular: pick the angle vertex, then the start point (its distance from the vertex defines the dimension line radius), then drag counter-clockwise to the end point; value centred by default. Two units cannot be shown for angular dimensions.
- Radius: pick a circle or arc (centre becomes start point); then pick the dimension line end point; value always the radius, textual position any angle. End point inside the circle: short arrow on the inner edge; outside: line from the end point to the outer edge.
**Acceptance:** Radius-dimension a circle of radius 10 from an outside point and verify value 10.

### GED-065 Dimension via midpoint of two points `[core]`
**Shall:** Seized Schematic shall allow the start or end point of any dimension (except radius) to be the midpoint of two picked points.
**Details:** Hold Ctrl and pick two points (possibly on different objects); the auxiliary line on the cursor changes colour; the computed midpoint becomes the start (or end) point. Repeat with Ctrl for the second measuring point. Also applies in 3D model views (e.g. to the centre of a circular logic item).
**Acceptance:** Midpoint of two lines' ends used as dimension start; verify exact centre.

### GED-066 Editing dimensions `[core]`
**Shall:** Seized Schematic shall edit dimension properties and geometry interactively.
**Details:**
- Double-click or Properties opens Dimensioning, Lines and Format tabs.
- Click the dimension: its elements highlight; dragging moves all. Dragging the value's insertion point moves only the value. Dragging the outer handle of a help line resizes the dimension (value updates). Dragging the inner handle changes the help line length. Dimensioned points are also updated by the stretch command.
**Acceptance:** Drag the outer handle of a help line and verify the value changes.

### GED-067 Project settings: dimensioning `[core]`
**Shall:** Seized Schematic shall provide project defaults for new dimensions.
**Details:** Existing dimensions are not changed, except the incremental start value option. Fields: Font (project font slots), Distance to dimension line, Unit, Display units, Display two units (metric plus inch in square brackets, e.g. "88 mm[3.46"]", max two decimals for the second), Precision, Suppress zero, Display value as fraction (only exact halves, quarters, eighths, sixteenths and multiples as 1/2, 1/4, 1/8, 1/16...), Horizontal dimension value, Value centred in dimension line (interrupts the line; forces horizontal and centred; disables the horizontal and centre options and the angle/alignment formatting), Extension of help line, Line termination, Line interrupted by value (if unticked, never interrupted), Display start value for incremental dimension.
**UI:** Project settings page "Dimensioning".
**Acceptance:** Enable fractions; 0.25 shows 1/4 while 0.3 stays decimal.

### GED-068 Dimension properties: Dimensioning tab `[core]`
**Shall:** Seized Schematic shall provide a per-dimension Dimensioning tab.
**Details:**
- Segments list (only for continued/incremental/baseline); multi-select with Ctrl to change segments together.
- Prefix and suffix (any characters, selectable list or free entry).
- Dimension value: read-only automatic value; clear "Automatic" to type a manual value (allows dimensioning unscaled lengths). Warning: changing unit or precision on a manually entered value can lose digits (e.g. 1,234 mm with precision 0.000 becomes 0.001 m after switching to m, and 1.000 mm when switched back).
- Value group: Distance to dimension line (default from project), Centre dimension value (middle of dimension/section; disables angle and alignment formatting; moving the value by mouse clears this option and the distance; re-enabling with the original distance restores position), Unit, Display units, Display two units (not for angular), Precision, Suppress zero, Display as fraction, Horizontal value, Value centred in line (same semantics as project setting).
**Acceptance:** Uncheck Automatic, type 123, and verify the displayed value is 123.

### GED-069 Dimension properties: Lines tab `[core]`
**Shall:** Seized Schematic shall provide a per-dimension Lines tab.
**Details:** Help line group: Extension past dimension line; Distance of 1st and 2nd help line from the measured point (positive shortens, negative lengthens); Suppress first / second help line. Also: Line termination type; Suppress dimension line (value only); Line interrupted by value.
**Acceptance:** Suppress first help line and verify it disappears while the value stays.

### GED-070 Direct (in-place) text editing `[core]`
**Shall:** Seized Schematic shall provide an in-place editing mode for graphical texts and displayed property texts.
**Details:**
- Mode toggled by a button (Edit options; in layout spaces under Insert options). Also available temporarily without the mode: select the text/component and press F2, or select and briefly press-and-release the left button on the text (like renaming a file in a file manager). F2 behaves like a spreadsheet cell edit.
- In mode, double-clicking a text object opens an editing frame instead of the properties dialog; status bar shows an indicator.
- Applies to free texts and path function texts (on schematic pages, graphic pages, reports, master data such as forms and plot frames) and to property texts of functions (not for interruption points or structure boxes).
- Frame editing: context menu (right click) offers special characters, line breaks, etc.; Enter saves and closes, Esc discards, clicking outside saves.
- Tab moves to the next editable property of the component: saves the current one and opens the next. Order: main properties by graphical position (top-left to bottom-right); after each main property, its docked properties; empty and hidden properties are skipped.
- Restrictions: no formatting; no multi-selection (frame opens only for the clicked text); special texts (project/page properties, property texts in symbol editor, plot frame column/row texts, form placeholder texts) cannot be edited directly.
**Acceptance:** Select a device tag, press F2, type a new tag, press Enter and verify the tag changes without opening a dialog.

### GED-071 Properties editable by direct editing `[core]`
**Shall:** Seized Schematic shall restrict direct editing of function properties to a defined list.
**Details:** Editable placed properties: function designation, location designation, functional assignment, installation site, user-defined structure, higher-level function number (each also with preceding sign); displayed device tag, function text, device tag prefix / identifier / counter / subcounter, describing mounting site, engraving text, function definition, technical characteristics, terminal/pin designation, level, all connection point designations and descriptions, cable/conduit type, number of connections, cross-section/diameter and its unit, part number, number of units, PLC address, symbolic address, plug designation, channel designation, position (slot/module), device description file name, PLC type designation, object description, version, CPU name, legend item, saddle jumper option, sort code, allow same designations, terminal/plug connection diagram form, connection cross-section/diameter, connection length with unit, connection colour/number, connection description, connection designation, exchange source and target, connection type designation, pair index, connection association.
**Acceptance:** Direct edit the technical characteristics text; the property value updates.

### GED-072 2D panel layout concept `[core]`
**Shall:** Seized Schematic shall support 2D panel layout drawings with mounting panels, part placements, locked areas and legends on pages of type "panel layout".
**Details:**
- Mounting panels exist only on panel layout pages. Items are shown by graphical objects or composite macros stored with the part in the parts management master data. Besides panels, item legends can be bound to the project in several ways. Schematics with charts and lists can also be produced.
- Mounting panels may be portrait or landscape; each has a device tag defining the project structure of its contents, and is represented in the editor by a special device box.
- When equipping with several selected parts, the orientation of the placed part references determines how they sit relative to each other; labelling orientation follows the angular placement and can be changed in placement properties afterwards.
- Part placements are only allowed on the mounting panel; outside it, a message appears and the placement is rejected.
- The part's width, height, depth and mounting clearance are stored on the placement and come from parts data or the part's macro; a setting controls the source.
- The "function has ... representation type" filters allow narrowing; a filter requiring the property false lists only functions/parts existing solely on the panel.
- The navigator filters only by part reference data, not part master data (e.g. mounting surface in the filter refers to the reference's value, which may differ from the master part's).
- Legends: option per panel to generate a page legend with a chosen form; when not active, the full device tag is written at the part symbol; when active, every placement gets a sequential number and the legend can sit beside the panel.
**Acceptance:** Try placing a part outside a panel and verify the rejection message.

### GED-073 Panel layout navigator `[core]`
**Shall:** Seized Schematic shall provide a navigator listing all part placements of the project in list and tree views with filtering, quick input and actions.
**Details:**
- List view: device-tag-oriented, columns configurable (part number, device tag, quantity, quantity unplaced, legend item...). Tree view: placement-oriented, top level shows part status. Default tree configurations: macro-based (part status, identifier blocks such as function/location designation, [macro name], device tag, part number) and identifier-based (mounting panel name with structure identifier, or part status, identifier blocks, device tag, part number). In identifier-based view the parts of a device appear in the order of the Parts tab, terminals and strip accessories in terminal-strip-editor order; macro-based places parts under a macro node when a graphical macro is stored with the part.
- Part status levels: "All parts" (all parts always; a green check at the part number means placed; check at the device tag means all parts placed; devices on the panel but absent from the schematic are specially marked), one level per mounting panel, and "Incorrectly placed" (arises when a placed item was moved outside the panel and the view refreshes; normal placement refuses it). Devices sorted by structure identifiers; those without structure identifiers go to "Without structure identifier" (only in projects with an identifier structure such as IEC), and devices without a device tag to "Without DT" below it. Parts that are connections are permanently hidden from the tree.
- Graphical preview: shows macro preview or the stored dimensions as a rectangle for the marked part.
- Filter: drop-down of saved filters applied to list and tree; "not activated" entry disables; filter dialog to create/edit/delete/copy/export/import; popup Deactivate / Activate <last filter> for quick toggling.
- Quick input row per filter criterion for fast value changes.
- Context menu: select all and adjust column width (list only); New device; Locked area; Delete (only with an existing placement; deletes the placement after warning, keeps parts and functions); Place on mounting panel; Place on mounting rail; Update main elements; Update part dimensions; Edit legend item; Edit/Delete revision marker (when a revised object is selected); Go to (graphic); Insert into search results list; Settings; Configure representation; View (identifier-based / macro-based, tree only); Properties; Properties (global).
**UI:** Dockable navigator "2D panel layout - <project>".
**Acceptance:** Place a part; verify green check appears and unplaced quantity drops.

### GED-074 Placement types and part placement semantics `[core]`
**Shall:** Seized Schematic shall support individual placement, multiple placement, device-style mounting panel placement and locked areas.
**Details:**
- Clearances (mounting clearance per device from parts data) are respected so neighbouring device walls sit side by side, not overlapping.
- Individual: source list from schematic devices (or parts preselection) subject to filters. During placement the X/Y position on the panel (not on the page) is displayed. The placement handle defaults to middle-left (suits rail mounting; changeable in settings but should stay consistent per project). If insertion points are displayed and the handle differs from the insertion point, both are shown.
- Multiple: after the first placement (positioned like an individual one), subsequent selected parts attach automatically to the previous one according to the equipment direction (horizontal: left to right; vertical: top to bottom) if space is available, even without cursor movement. Dimensions from parts management mounting data.
- Representation types: part placement normally uses "panel layout"; "detailed panel layout" allows the same part to be shown a second time (e.g. enlarged view on another panel) without increasing the bill-of-materials quantity; a detailed placement can occur only once per part placement and is ignored in the bill of materials.
- Mounting panel as device: a panel part stored as a (graphical or schematic) macro saved with representation type "part placement" can be inserted as a device if its product classification is mechanics / housing / mounting panels; otherwise treated as a normal device. If no macro exists, a message offers to adopt the part's dimensions; if no dimensions exist, the action is cancelled. Ways to insert: insert centre (devices), drag-and-drop from the device list, from the parts catalog portal.
- Locked areas: an independent rectangle object; placements inside are blocked with a message.
**Acceptance:** Multi-place three parts horizontally and verify they abut with clearances.

### GED-075 Placing mounting panels `[core]`
**Shall:** Seized Schematic shall allow mounting panels to be placed either as a catalog device or as a free-drawn rectangle.
**Details:**
- As device via insert centre: Home > Devices > mechanics > component > housing > mounting panels > manufacturer; pick the panel tile; click on the page; properties dialog opens; enter displayed device tag on the Mounting panel tab; OK.
- Free: command "Mounting panel (2D)": a box symbol hangs on the cursor; drag a rectangle; properties dialog Mounting panel; enter device tag; OK.
- Only on panel layout pages.
**Acceptance:** Draw a free panel with tag "MP1" and verify it appears in the navigator tree.

### GED-076 Placing parts on a panel from the navigator `[core]`
**Shall:** Seized Schematic shall place unplaced parts onto the mounting panel by selection in the navigator.
**Details:**
- Preconditions: panel layout page with a mounting panel; navigator open; list has parts with unplaced quantity; none of the "manual input" options selected.
- Select unplaced parts (multi-select allowed) and choose "Place on mounting panel"; the first placement hangs on the cursor; click to place; repeat for each. Unplaced quantity falls; in tree the part moves under the panel with a check mark.
- Terminal strips: if nothing of the strip is placed yet, a prompt offers placing the whole strip: all terminals are marked placed; strip width is the sum of stored terminal widths and height is the largest stored terminal height; answering no allows terminals one by one.
- Symbols are placed left to right even without cursor movement; one that extends beyond the panel edge raises an error.
- With a manual-input option, the Extension and distance dialog must be completed first.
**Acceptance:** Place a terminal strip as a whole and verify total width equals the sum of terminal widths.

### GED-077 Placing parts without a schematic `[core]`
**Shall:** Seized Schematic shall allow building a panel layout with parts that have no schematic counterpart.
**Details:**
- Flow: panel layout page with panel; navigator popup "New device"; pick part in part selection; part symbol scaled to the specified size (only values greater than 0 accepted) hangs on the cursor; place; properties dialog (Part placement tab) opens to give device tag and other properties.
- Placement validity check: page must be a panel layout page and the placement inside a mounting panel, otherwise rejected with message.
- Function definition from part master data classification: terminals with mounting rail subgroup become a "part placement terminal strip"; other terminals "part placement terminal"; plugs "part placement plug (male/female pin)"; PLC "part placement PLC card"; all other groups "part placement normal item".
**Acceptance:** Add a contactor part via New device and verify its function definition is "normal item".

### GED-078 Placing parts on a mounting rail `[core]`
**Shall:** Seized Schematic shall place unplaced parts along a rail drawn as a line, polyline, polygon, rectangle or spline.
**Details:**
- Circle, ellipse and other shapes are not permitted as rails. The part placement's insertion point lies on the chosen object; clearances from parts management apply.
- Use dimensions/macros from master data options if defined, otherwise manual input. Flow: select unplaced parts in the tree, "Place on mounting rail", pick the rail object, define dimensions in Extension and distance dialog if needed, move along the object, click to fix, repeat. New parts leave the "unplaced" level and appear under the populated rail. Occupied parts block overlap: only free sections accept new placements. Left-to-right default placement; error if beyond the panel edge.
**Acceptance:** Place two parts on a line rail and verify they occupy distinct sections.

### GED-079 Locked areas `[core]`
**Shall:** Seized Schematic shall support drawn locked rectangles that block placements.
**Details:** Command: Mounting panel (2D) drop-down > generate locked area, then draw a rectangle on a panel layout page (or via navigator popup "Locked area"). Placement attempts inside are prevented with a message.
**Acceptance:** Draw a locked area, try to place a part into it, and verify refusal.

### GED-080 Part placement properties editing `[core]`
**Shall:** Seized Schematic shall provide property editing and display configuration for part placements.
**Details:**
- Placed properties can be docked together into a block so that all move together without overlaps.
- Part placement tab: Displayed device tag (picker via DT selection), full DT (structure identifiers, can select another mounting location), designation (terminals only), function definition (auto-derived from the item's function definition; changeable), part (picker), representation type (panel layout vs detailed panel layout); property list with value entry, add properties via property selection dialog (multi-select), delete properties (values lost, re-assignable).
- Display tab: property arrangement incl. "user defined"; per-property display settings (defaults from default settings). Format tab: formatting.
- A device may have several part references with different quantities, but a placement always has quantity 1; several placements with the same device tag can exist on a panel. Multi-select properties allowed.
- Mounting panel tab: Displayed DT (auto-suggested when automatic numbering is on), Full DT, Main function checkbox (if not main function, Parts tab is hidden), property list including "suppress generation of enclosure legend".
**Acceptance:** Add a property via the property selection dialog, set a value, and verify it persists.

### GED-081 Placement checks `[core]`
**Shall:** Seized Schematic shall verify that a placed device belongs to the panel it is placed on.
**Details:**
- On placement, the part placement inherits the location designation of the panel. The check compares structure identifier blocks of panel and device (e.g. panel =A1+O1-MP1 with device =A1+O1-K1 is correct, device =A1+O2-K1 is an error; location-only designations compare the same way). It can also compare the "mounting site (describing)" property of the panel with the main function.
- Severity and check type per message are configured in message management under class "2D panel layout" via the check-related settings (schemes available).
- Violations produce messages during placement.
**Acceptance:** Place device with location O2 on panel with location O1 and verify an error message.

### GED-082 Enclosure legends `[core]`
**Shall:** Seized Schematic shall generate enclosure legends as page legends (separate form pages) or window legends (placed on the panel layout page).
**Details:**
- Enclosure legend is a report specific to a function; the panel's device tag must therefore be unique. Rationale: the drawing is to scale so labels may be tiny; instead each placement shows a short item number linked to a legend entry listing name and optionally further part properties (type number, cross-reference...).
- Identical part numbers can be combined into one line via a "combine in a line" form property (part number selected); total count of combined placements via a placeholder for total amount.
- Page legend: report with output-to-pages form for the report type; created via reports dialog (new, choose output format and source project, report type enclosure legend; optional manual selection of panels; structure identifier and designation of target pages). No legend in editor; items show numbers rather than device tags. Optionally assemblies and modules may be broken into single parts (reports parts settings).
- Window legend: an independent list per panel, named after the mounting area; freely positionable object with insertion point, symbol properties and/or device tag. Generated by choosing "manual placement" output format and report type enclosure legend; the legend hangs on the cursor, placed on the page; the system collects the items on the page and builds a provisional parts list for items on the panel. Window legends are produced by default for each panel unless the panel's "suppress generation of the enclosure legend" property is ticked.
**Acceptance:** Suppress the legend on a panel and verify no window legend is generated.

### GED-083 Editing and numbering legend items `[core]`
**Shall:** Seized Schematic shall let users reorder and renumber legend items of a panel.
**Details:**
- Edit legend item (from navigator tree selection of one panel, graphical editor, or layout space navigator): table whose columns follow the representation configuration; only the Legend item column is editable and cannot be hidden; buttons move rows up/down/top/bottom; Number button opens numbering settings; OK applies. Results visible in the list view after adding the legend item column.
- Number dialog: start value; increment; numbering direction (given sequence = order in dialog, keeps sequence; horizontal or vertical = by position of the placement handle on the panel, available only in 2D navigator not 3D layout space; automatic = two-level hierarchy sort by item class hierarchy/subhierarchy then geometric, only for the 3D module); "same number for identical devices" checkbox (important for GOST; off assigns numbers regardless of device identity).
**Acceptance:** Number with start 1 increment 1 horizontal and verify left-most item is 1.

### GED-084 Update main elements and part dimensions, jump to graphic `[core]`
**Shall:** Seized Schematic shall provide synchronisation and navigation tools for part placements.
**Details:**
- Update main elements: when placements were created before the schematic components, main functions may lack part references; the action copies all part references of the associated placements to the main function, after a warning that existing parts data on the main function of the selected devices will be deleted and replaced (matching by device tag). Select placements in navigator or editor.
- Update part dimensions: for each part with changed master dimensions a confirmation prompt asks to accept or reject; accepted values are written into the placements.
- Go to (graphic): from the navigator jump to all cross-referenced parts' main function; if unplaced, opens the page with the main function highlighted; if placed, jumps to the macro on the panel.
**Acceptance:** Change a part width in master data; run update; accept; placement width changes.

### GED-085 Wiring (connection) diagrams on panel `[core]`
**Shall:** Seized Schematic shall generate wiring diagrams where devices are arranged in panel sequence and each connection target gets a line.
**Details:**
- Coordinates and dimensions are irrelevant; the diagram lists cable connections and targets. One line per target; extra spacing may be added when a connection point has several targets; one symbol per function (need not match connection points).
- Preconditions: panel with placements; a device box carrying the panel's device tag with representation type "overview" placed beside the panel or on an overview page (not on a report page).
- Flow: reports > new > output format manual placement > report type device / terminal / pin connection diagram (for wiring diagram) > manual selection > choose panel > option "hide devices already reported" > select devices (terminal diagram lists only terminal strips, pin only plugs) > generated report hangs on cursor > place in the device box.
**Acceptance:** Generate a terminal connection diagram and verify it lists only terminal strips.

### GED-086 Panel layout settings and Extension and distance dialog `[core]`
**Shall:** Seized Schematic shall provide defaults for equipment direction, rotation, handle and dimension source, and a manual dimension dialog.
**Details:**
- Settings available from navigator and user settings. Direction of equipment: horizontal or vertical (vertical multiple placement runs top to bottom). Part placement: rotation angle on placement; handle position on the part; "by preference from macro" (if a macro-based option is chosen and the macro has a handle, use it).
- Apply: dimensions from parts master data; macro and dimensions from parts master data; macro from parts master data (original macro size, part dimensions ignored); manual input; manual input with macro from master data (defaults from master).
- Extension and distance dialog (used for manual options): Extension width and height of the part; Distance horizontal and vertical to neighbours.
**UI:** Settings: 2D panel layout; Extension and distance dialog.
**Acceptance:** Choose manual input and verify the dialog appears before each placement.

### GED-087 Operational sequence sheet types and the "functional" representation type `[ext]`
**Shall:** Seized Schematic shall support operational sequence sheets: text-based functional diagrams, symbol-based functional diagrams and GRAFCET diagrams.
**Details:**
- Purpose: simple structured overview of the process of a plant, machine or device. Functional diagrams are simple path-time or path-step diagrams in the spirit of VDI 3260; GRAFCET diagrams follow DIN EN 60848. Prefabricated forms and symbols assist creation.
- Layout of a functional diagram: a form with preset row division (set in the page's form property); left "describing part" holds devices (actuators such as motors, pumps, valves) placed from the project; a time/step scale is part of the form (values insertable by a macro of sample numbers); right "representing part" is the process drawn with graphic elements.
- Type determination by project settings: text-based: special symbol type 1, text-based form, "functional placing with symbol graphic" off, places text. Symbol-based with symbols: special symbol type 2, symbol-form, setting on, places text + symbol. Symbol-based with macros: special symbol type 2, symbol-form, setting has no effect, text + symbol. GRAFCET: special symbol type 3, no form needed, setting off, text.
- Special symbols carry no graphic; they only define which properties are placed and how. They are of representation type "functional". A bundled library provides three such symbols (types 1 to 3). They produce correct placement only with the bundled forms; custom forms may require adapted or new special symbols (creatable in the symbol editor, which offers the functional representation type).
- Representation type "functional": a function is drawn only as graphic, not as logic (no auto-connect). It can be placed multiple times (e.g. on several pages). It is excluded from the duplicate-connection-point-designation check. Placing a function or part macro functionally creates a copy managed as auxiliary function with this type; the device navigator marks it with a special icon. The type is considered in global property editing (the representation type order decides which data a shared property takes), in reports and in data synchronisation between representation types.
**Acceptance:** Place a motor functionally twice and verify both appear while duplicate-designation check raises nothing.

### GED-088 GRAFCET diagrams `[ext]`
**Shall:** Seized Schematic shall support GRAFCET elements and variable tables in operational sequence sheets.
**Details:**
- May be built on any new or existing page, no form needed. Layout: variable table (heading/header via macro; one row per device through functional placing: variable, device tag, function text) and the structure diagram area.
- Elements: step (state of part of the sequence; needs a designation; recommended as square), action (one or more per step, usually a rectangle, defines what happens to a variable), transition (usually a perpendicular line; optional name on the left in brackets; condition to the right). Steps and transitions must always alternate. Variable tables list variables; placing device tags links them to project devices; devices are normally placed as texts only, so the symbol-graphic setting stays off.
**Acceptance:** Place step, transition, step and verify alternation is respected by the provided commands.

### GED-089 Creating operational sequence sheets `[ext]`
**Shall:** Seized Schematic shall provide placement and drawing tools for functional and GRAFCET diagrams.
**Details:**
- Page: new page, recommended type "overview"; for functional diagrams set the form in the page properties; two forms are supplied (text-based and symbol-based), both on a 3 mm grid; set page grid to 3 mm so grid points fall in the centre of table rows. Bundled symbol library must be added to the project; the special symbol must be chosen in project settings; devices need property values (function text, indexed State 1 to 10; State 10 by default feeds the GRAFCET variable text).
- Placing functions: in the device navigator select a function (placed or newly created via New device) and choose Place functional > With symbol graphic. Property texts (displayed device tag, function text, state) and, depending on the setting, the symbol graphic, hang on the cursor and are placed grouped. Insertion point of the special symbol at the top-left of a table row. Symbol used is that of the selected function (for a device-level node, the first main function); if none, the user is asked to choose a symbol.
- Placing macros: select a main function whose part has a stored macro; Place functional > With macro graphic; the macro's functions are converted internally into graphics (first representation type and variant), grouped with the main function's property texts. Macro always inserted regardless of the symbol-graphic setting; the part macro of the main function is used regardless of which function is selected; if no macro, prompt to select one.
- Scaling: graphics larger than the target size setting are reduced; never enlarged. Position setting gives offset relative to the special symbol's insertion point.
- Tab cycles symbol/macro variants; Shift+Tab cycles representation types when placing macros.
- Process drawing: with polylines etc.; helper commands (via ribbon customization) for arrows (Tab selects variant), signal points, AND and OR conditions; extra special elements (slashes, signal marks) as window macros from a bundled macro directory.
- GRAFCET commands: step, step with transition, action, action with connection, transition. Tab cycles preconfigured variants (initial step, inclusive step, macro step, ...). Elements contain an asterisk placeholder for names, conditions, action identifiers; the parts are grouped; Shift+click on the asterisk opens the text dialog without ungrouping. Comments go in quotes as graphic texts. Special characters (up arrow, down arrow, not equal) require suitable fonts. Bundled macros: table header for GRAFCET variable table, prefabricated arrows. Special symbol variants C (device tag only) and D (variable only) allow placing those as texts inside the sequence.
**Acceptance:** Place a function functionally with symbol graphic on a symbol-based page and verify text plus symbol are grouped.

### GED-090 Project settings: operational sequence sheets `[ext]`
**Shall:** Seized Schematic shall provide project settings for functional placing.
**Details:** Symbol for property placement: library, number/name, variant, description (may be empty if unused; delete button). Checkbox "Functional placing with symbol graphic" (adds the function's symbol graphic to text placing; no effect on macros). Target size for symbol/macro graphic: width and height (maximum; reduce only). Position for symbol/macro graphic: X and Y offset relative to the property-placement symbol's insertion point.
**UI:** Project settings page "Operational sequence sheets".
**Acceptance:** Set target width 10 mm; a 20 mm symbol is placed at 10 mm.
