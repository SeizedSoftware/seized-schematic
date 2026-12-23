# Phase 2 Task Plan: Graphical Editor, Layers, Output

Small, ordered tasks, as in [`phase-0-1.md`](phase-0-1.md): each names the requirements it delivers (from
[`../spec/`](../spec/README.md)), the code it touches, what it depends on, and its tests. Tests come from the
requirements' **Acceptance** lines. The data model of page content is fixed in
[ADR-0007](../adr/0007-page-graphics.md).

Status: `[x]` done · `[ ]` todo · *(partial)* = the task delivers the named part; the rest is listed in the mapping below.

**Definition of done for every task:** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and
`cargo test` pass; editor behaviour is tested headless with `egui_kittest`, geometry with unit tests; the change is
looked at in the real app (screenshot under Xvfb) where it shows on screen.

## Execution order

A **vertical slice** first, so every later tool is built on real elements, selection and undo:

1. **Slice:** T2.1 (geometry) → T2.2 (elements on pages, drawn) → T2.4 (tool framework) → T2.7 (line, polyline,
   rectangle) → T2.11 (selection) → T2.12 (move, delete, copy, rotate). Result: draw, select, move and delete lines;
   undo; close and reopen and everything is there.
2. **Precision:** T2.3 → T2.6 → T2.9 → T2.10 (coordinates, grid, input, snaps).
3. **Content:** T2.8 → T2.13 → T2.14 → T2.15 → T2.16 → T2.17 → T2.18 → T2.19 → T2.20 → T2.21.
4. **Output:** T2.23 → T2.24 → T2.25 → T2.26.
5. **Rest** in table order (T2.5, T2.22, T2.27, T2.28).

---

| Task | Title | Requirements | Depends | Code |
|---|---|---|---|---|
| [x] T2.1 | Geometry crate `seized-geom`: points, shapes, transforms, bounds, distances, intersections, hit tests | ADR-0007 | – | geom |
| [x] T2.2 | Elements on pages: `Value::Shape`, element classes, persistence, copy with pages; the editor draws them | GED-002, GED-054 *(partial)* | T2.1 | core, store, app |
| [x] T2.3 | Coordinate systems per page type, page scale, base point; coordinates in the editor status bar | GED-003 *(partial)*, GED-004 *(partial)*, GED-017 *(partial)* | T2.2 | core, app |
| [x] T2.4 | Tool framework: active command, Esc and right-click, interrupting commands, cursor feedback, keyboard cursor, editor shortcuts | GED-001 *(partial)*, GED-005 *(partial)*, GED-006 *(partial)* | T2.2 | app |
| [x] T2.5 | Zoom, scroll and pan commands with view history; editor undo/redo of views | GED-008, GED-007 *(rest)* | T2.4 | app |
| [x] T2.6 | Grid display, snap and align to grid, grid sizes, cursor increment and its dialog, orthogonal mode | GED-016, GED-018 *(2D)*, GED-021, GED-040 | T2.4 | geom, core, app |
| [x] T2.7 | Draw lines, polylines, polygons and rectangles | GED-033 *(partial)* | T2.4 | app |
| [x] T2.8 | Draw circles, arcs, sectors, ellipses and splines; perpendicular and tangential construction | GED-034, GED-035, GED-036 *(partial)* | T2.7, T2.10 | geom, app |
| [x] T2.9 | Coordinate entry while drawing: keyboard, input box, coordinate and relative coordinate dialogs | GED-013 *(partial)*, GED-037 *(partial)*, GED-038, GED-039, GED-052 | T2.3, T2.4 | app |
| [x] T2.10 | Object snap with markers; insertion and element points; design mode | GED-011 *(partial)*, GED-020 | T2.1, T2.4 | geom, app |
| [x] T2.11 | Selecting elements: click, window, crossing, add and remove; the property panel shows the selection | GED-023 *(partial)* | T2.2 | app |
| [x] T2.12 | Cut, copy, paste, duplicate, delete and move; rotate, flip, scale and stretch | GED-024 *(partial)*, GED-029 *(partial)*, GED-014 *(graphics)* | T2.11 | core, app |
| [x] T2.13 | Formats: colour palette, line type, thickness, line ends, projection, fill and pattern, visibility; colour dialog; copy and assign format; geometry fields; 2D editor settings | GED-054 *(partial)*, GED-032 *(graphics)*, GED-049 *(partial)*, UI-039 *(partial)*, GED-022 *(invisible elements)* | T2.2 | geom, core, app |
| [x] T2.14 | Layers: model and visibility, layer management (tree, properties table, create, delete, rename, assign, find, export and import, selection dialog); background layers; layers as synchronizable project data | PDAT-014 *(graphics)*, PDAT-015, PDAT-016 *(partial)*, PDAT-017, PDAT-018 *(2D)*, PDAT-019 *(project)*, PDAT-020, PDAT-021 *(graphics)*, GED-027 *(graphics)*, PRJ-013 *(layers)* | T2.13 | core, store, app |
| [x] T2.15 | Texts: insert, text types and formatting, alignment boxes and fitting, fonts (ten slots), text properties | GED-009, GED-010, GED-041, GED-042, GED-053, GED-055, GED-022 *(insertion points, empty texts)* | T2.13 | core, app |
| [x] T2.16 | Text editing and docking; direct (in-place) editing of texts | GED-031 *(texts)*, GED-070 *(texts)* | T2.15 | app |
| [x] T2.17 | Trim, extend, fillet and chamfer | GED-015 | T2.8 | geom, app |
| [x] T2.18 | Groups and group editing, arrange (distribute, align, front/back), blocks and block references | GED-012, GED-025, GED-026, GED-028, GED-056 | T2.12 | core, app |
| [x] T2.19 | Dimensions: linear, aligned, continued, incremental, baseline, angular, radius, via midpoint; editing; settings and properties | GED-061, GED-062, GED-063, GED-064, GED-065, GED-066, GED-067, GED-068, GED-069 | T2.10, T2.15 | geom, core, app |
| [x] T2.20 | Images, hyperlinks and QR codes; referenced file storage; basic projects embed images and linked files | GED-043, GED-044, GED-045, GED-046, GED-047, PAGE-026, PAGE-011 *(rest)*, PRJ-003 *(rest)* | T2.12 | core, store, app |
| [x] T2.21 | Plot frames v1 with title-block placeholders bound to properties; standard plot frame and path numbering per project | PAGE-024 *(rest)*, PRJ-007 *(rest)* | T2.15 | core, app |
| [x] T2.22 | Editor windows: main working window, flyouts, undocked editors with their own ribbon, editor status bar items, colour of the main window; dimension editing remainders (inner help line handles, properties per chain segment); file references with path variables (insertion menu) and file-type icons in the navigator; elliptical arcs; DXF/DWG import remainders (identifier pickers and Number button per page row, formatting preview, limits from the largest element) | UI-007 *(rest)*, UI-008 *(rest)*, UI-012 *(rest)*, UI-013 *(rest)*, UI-016 *(rest)*, UI-017 *(rest)*, GED-001 *(rest)*, GED-066 *(rest)*, GED-068 *(rest)*, PAGE-011 *(rest)*, GED-046 *(rest)*, GED-015 *(rest)*, PAGE-029 *(rest)*, PAGE-031 *(rest)*, PAGE-034 *(rest)* | T2.4 | app |
| [x] T2.23 | PDF export: vector, searchable text, bookmarks; schemes; margins, paper formats; only filtered pages; external document pages (plot frame) and hyperlinks in the PDF | PAGE-043, PAGE-045, PAGE-046, PAGE-047, PAGE-051, PAGE-052, PAGE-010 *(rest)*, PAGE-011 *(rest)*, GED-045 *(rest)* | T2.15, T2.21 | io, app |
| [x] T2.24 | Image export (BMP, GIF, JPG, PNG, TIFF) with schemes | PAGE-041, PAGE-042 | T2.23 | io, app |
| [x] T2.25 | Printing: print dialog, settings, external and attached documents | PAGE-053, PAGE-054, PAGE-055, PAGE-056 | T2.23 | io, app |
| [x] T2.26 | DXF/DWG export and import: pages, insertion, formatting, settings and schemes, layer, colour, font and line type mapping | PAGE-027, PAGE-028, PAGE-029, PAGE-030 *(partial)*, PAGE-031, PAGE-032, PAGE-033, PAGE-034, PAGE-035, PAGE-036, PAGE-037, PAGE-038, PDAT-022 | T2.14, T2.15 | io, app |
| [x] T2.27 | Project groups | UI-046 | – | app |
| [x] T2.28 | Multiple clipboards with descriptions and a chooser on paste; table cells copied as HTML with their column header | GED-024 *(rest)* | T2.12 | app |

---

## Requirement mapping (machine-checked)

Every GED requirement is assigned below: to a task, or to the phase that owns it. Every requirement the Phase 0–1 plan
handed to Phase 2 is assigned too. Check with
`python3 tools/check_plan.py docs/plan/phase-2.md GED --inherit docs/plan/phase-0-1.md "Phase 2"`.
A trailing `~` marks the *remaining part* of a requirement a task only partly delivers.
Remainders so far: GED-005 (T2.4 has arrows, Shift+arrows, Home/End, Ctrl+Home/End, Alt+Home and Enter) gets the
P dialog in T2.9, the jumps to insertion and element points in T2.10, and Tab and Enter on selected elements in T2.11;
GED-006 gets the default keys of the commands its tasks add; GED-033 gets line projection with the line formats
(T2.13) and inserting polyline corners by dragging segment midpoints with the element-point editing of T2.8;
GED-023 (T2.11 has click, Ctrl+click, both windows, Ctrl+A, Esc and Tab through element points) gets the keyboard
area selection in T2.9 and selecting filled shapes by their inside in T2.13; Enter on a selected element (GED-005)
starts editing its points in T2.12. GED-024 and GED-029 (T2.12 has delete, move and copy by command and by drag,
paste with X/Y alignment on any page, duplicate, rotate, mirror, scale and stretch, each with Ctrl for a copy where the
spec asks) get the input-box confirmations in T2.9, texts scaling with their font size in T2.15, dimensions following
stretched points in T2.19, and multiple clipboards and HTML table cells in T2.28. GED-003, GED-004 and GED-017 (T2.3
has the coordinate system of each page type, the scaled sheet and plot frame, the base point and the status bar) get
the switch in the coordinate dialog and relative entry from the base point in T2.9, the scale-dependent dimension
text in T2.19, and the 3D coordinate system in Phase 8. T2.6 leaves out what needs objects that come later: quick snap
(GED-019) pulls symbol connection points onto wires (Phase 3); design mode (GED-020) is checked by snapping to a
centre and a line end, so it comes with object snap (T2.10); of the display toggles (GED-022), insertion points and
empty texts come with texts (T2.15), invisible elements with formats (T2.13), and the connection point overlays with
the electrical logic (Phase 4); the 3D line grid is Phase 8's. T2.9's input box serves the commands that exist; the
commands still to come take their values through it as they arrive (circles and arcs T2.8, texts T2.15, change length,
fillet and chamfer T2.17, dimensions T2.19, 3D Phase 8), and entering a symbol's insertion point comes with symbols
(Phase 3). T2.13 leaves to later tasks what needs their objects: the layer of an element and "From layer" colours
(T2.14); the display tab settings and symbol groups of Copy format, "From symbol" colours and the colours of symbols and
connections in the 2D settings, and showing property names (Phase 3); the scroll behaviour (T2.5); printing invisible
elements (T2.23). GED-048 (project settings for connection junctions, macro boxes, PLC connection points, structure
boxes, ...) and GED-051 (property dialogs after inserting splicers, shields, routing points) concern Phase 4 objects
and go there, except the text box size, minimum font size and project fonts (T2.15), QR coding (T2.20) and model view
colours (Phase 8). T2.14 gives layers to graphical elements (ADR-0008); texts, symbol graphics and property placements
take theirs, and open the layer selection dialog, when they arrive (T2.15, Phase 3, where the PDAT-014 acceptance with
symbols is checked); the Print switch is checked in print output (T2.23) and numeric layer fields offered as lists come
with the other UI remainders (T2.22); transparency and layout spaces belong to 3D (Phase 8), translated layer
descriptions to translation (Phase 6), narrower find ranges and the shared search results dialog to Find (Phase 3), and
background images to images (T2.20). T2.10 snaps to element points, midpoints, centres, intersections, and perpendicular and tangent points from
the command's last point, and jumps between element points by keyboard; insertion points (snapping to them, Alt+arrow
jumps) come with texts (T2.15) and symbols (Phase 3, with the Ctrl+arrow crossings of schematics), the Perpendicular and
Tangential drawing modes of the pop-up menu with the construction commands (T2.8), and intersection handles while
changing length with T2.17. T2.8 makes a spline's four points editable in the editor; the properties tab with their
coordinates comes with the element property tabs (T2.13). T2.15 has free and special texts with their format, the ten
font slots (ADR-0009), vertical "@" fonts, alignment boxes with the fit command, texts under move, rotate, mirror and
scale, the insertion point and empty text toggles, and the project's text box size and minimum font size; it leaves
direct editing to T2.16, texts in PDF output to T2.23, exchanging texts with other programs through the clipboard to
T2.28, property texts and their leader lines to Phase 3, the path function text checkbox to Phase 4, placeholder texts
with fitting at report generation, value/unit and date/time sections and the check for undersized texts to Phase 5,
and texts showing several languages, and translation honouring "Do not translate automatically", to Phase 6. T2.16
edits texts in place (F2, a slow second click, or double-click in direct editing mode) and docks texts to main texts;
the property texts of components (docking directions on the Display tab, moving and resetting them, Tab to the next
property in the editing frame, and the list of directly editable properties, GED-071) come with components in Phase
3, and the rule that docked texts belong to one group with groups in T2.18. T2.17 cuts off, changes length, fillets
and chamfers (polylines gain arc segments, ADR-0010); what grouped elements need (ungrouping, Shift, editing single
elements of a group) comes with groups (T2.18), and cutting off a part of an ellipse with an elliptical arc shape
with the editor remainders (T2.22); until then DXF import (T2.26) reads elliptical arcs as polylines along them. T2.18 groups, nests and ungroups elements under the Grouping switch, makes and breaks up
named blocks and arranges texts and stacking (ADR-0011); property priority among functions in a group, symbols in
groups, blocks and the arrange commands, and the component-with-graphics block come with Phase 3, the block name in
DXF with T2.26, and grouping 3D objects with Phase 8. T2.19 makes all seven dimension types with their project
defaults and properties (ADR-0012); dragging a help line's inner handle (its length is set in the Lines section) and
properties per segment of a chain come with the editor remainders (T2.22), midpoints in 3D model views with Phase 8.
T2.20 inserts images (copied or referenced, dropped from the file manager, on background layers), hyperlinks and QR
codes, and keeps every file reference with its storage and original (ADR-0013): the referenced file storage dialog
copies and updates them, pasting pages into another project brings stored files along, and basic projects and
backups embed referenced documents, hyperlinked files and images. Hyperlinked files are copied flat into the
documents folder under a free name, like external documents, rather than into a sub-folder with an overwrite
prompt. Path variables in references and the navigator's file-type icons come with the UI remainders (T2.22),
external document pages and hyperlinks in PDF with T2.23, images in symbols and master data, storing from master-data
synchronisation and property values placed as hyperlinks with Phase 3, images, QR codes and hyperlinks from report
placeholders with Phase 5, and removing unused stored files by project compression with Phase 6.
T2.21 draws pages in their plot frame (built-in A3 landscape and A4 portrait, ADR-0014): sheet size, column and row
designations and a title block of page and project properties; the project chooses the standard frame and how paths
are numbered (per page, through the project, per structure identifier; logic pages only, missing page numbers,
subnumbers), and pages keep their designations until "Update path designations" runs, with a question when added
pages leave others behind. Plot frames as files with their editor and properties (MD-025, MD-046, MD-047) and
browsing for a standard frame come with Phase 5 (P5.7), device and PLC numbering formats (PRJ-007) with Phase 4.
T2.23 draws pages once for every medium (ADR-0015) and exports them to PDF: vector, searchable text in embedded fonts,
bookmarks by structure or page type, hyperlinks and QR addresses as links, external document pages with their frame
and a link to the file, colour, black and white or grey, original size or fitted to a paper format, print margins
shared with printing, PDF/A-1b, the page filter, one file per page in page-tree folders, and documents linked from
outside copied along; layers that are not printed and invisible elements stay out. Jumps between functions and
devices come with cross references (Phase 4), 3D models and file names from layout spaces with Phase 8, output
languages, the texts-in-PDF table and read-only or linearised files (the PDF writer has neither encryption nor
linearisation) with Phase 6, and the print position and printing only filtered pages with printing (T2.25).
T2.24 rasterises pages with the same drawing (tiny-skia, glyph outlines from the texts' fonts) into BMP, GIF, JPG,
PNG or TIFF, one file per page named after it in a folder named after the project (or a given name for a single
page), every page the scheme's width in pixels, in colour or black and white (white inverted on request) at 1, 4, 8
or 24 bits per pixel with the format's compression levels; image schemes are shipped by the company (the company
schemes folder) and kept per user. Fewer bits than 24 give greys, not indexed colour palettes.
T2.25 prints through the system spooler (ADR-0016: CUPS on Linux and macOS, PowerShell on Windows) a PDF laid out
for the paper: fitted with or without the aspect ratio, or 1:1 (to page scale) with adjustment factors and a print
position, inside the shared margins, black and white with white inverted on request; current, marked (filtered),
all or changed pages (a page's print date), copies, collation, reverse order, print to file, and a preview drawn
the same way. External document pages and attached documents (hyperlinked files, not web links, ticked in their own
dialog) print last as separate jobs. Printing symbol libraries and macro projects comes with Phase 3, forms, plot
frames and documents of parts with Phase 5, and the driver's own properties dialog with Phase 6.
T2.26 writes pages as DXF (the `dxf` crate, ADR-0017) with real CAD entities, the plot frame on its own layer,
layers, colours (ACI), fonts and line types (LTYPE from the internal patterns) mapped by DXF/DWG schemes, file names
and folders per scheme, images referenced or copied into an Images folder, and DWG through the ODA File Converter
named in the settings. It imports DXF and DWG files as numbered graphics pages (sorted numerically or
alphanumerically, from a start page by an increment, existing pages replaced only with Overwrite) or places one on
an open page with the mouse; blocks and dimensions are exploded, frozen and hidden layers skipped or kept hidden and
locked, layers, colours and line types mapped back (unknown layers created), scaled automatically, manually or not
at all, centred, at the origin or at a typed point, and very large drawings kept at 1:1 with the page scale set to
hold them. The scheme's Import tab holds these options. A named block is written as a CAD block of its name
(GED-056). Source, assign-pages and formatting choices share one dialog;
identifier pickers, sheet numbers and the Number button per row, the formatting preview and limits from the largest
element come with the UI remainders (T2.22). Macros from DXF/DWG and inserting into the symbol editor come with
Phase 3, inserting into form and plot frame editors with Phase 5; so do blocks and their attributes on export
(PAGE-039, PAGE-040) for symbols (Phase 3) and forms and plot frames (Phase 5).
T2.5 zooms a window (Z: two corners, by mouse or keyboard; the running command waits and then continues, GED-001),
fits the entire page (Alt+3), zooms in and out by 10 percent, turns the wheel by the user's scroll behaviour (word
processing: the wheel scrolls, Ctrl+wheel zooms around the cursor; CAD: swapped; Shift+wheel scrolls sideways) and
pans with the middle button under a hand cursor. Back and Forward step through zoom changes (a turn of the wheel is
one step) and page changes; each page keeps its own view.
T2.22 (in parts) so far: elliptical arcs as a shape of their own (ADR-0007's shape set grows by one): cutting off a
part of an ellipse leaves one, cutting again shortens it; they move, turn, mirror, scale, snap and take typed
geometry like arcs, and DXF reads and writes them as partial ELLIPSE entities. Dimensions: the end of each help line
past the dimension line is a handle, and dragging it along the line sets how far the help lines extend (the handle at
the measured point resizes the dimension; the gap at the measured point stays in the Lines section, as a handle there
would sit on the measured point whenever the gap is 0). A chain's segments are listed in the properties (Ctrl
chooses several); prefix, suffix and automatic or typed value go to the chosen segments, each stored in a slot of its
own per-segment key, and a segment without its own takes the dimension's. DXF/DWG import: each page row has its own
identifiers with the identifier picker, a Number button names the rows from the start page by the increment, the
drawing limits come from all coordinates, the header or the largest element (a drawing's own frame), and the
formatting options preview the drawing as placed in the sheet. The sheet number is not a row of its own: it follows
from the page order, as the plot frame shows it. Path variables: every field that takes a path (an external document
page's file, a hyperlink's document, the PDF, image and DXF output folders, the DXF import folder) has a menu that
inserts `$(NAME)`; references keep the variables as written and every place that opens, prints, exports, copies,
embeds or carries a file resolves them (the store's resolvers take the path variables). The navigator shows an
external document page's file kind as a glyph by its extension; the operating system's own file-type icons are not
reachable from the UI toolkit on every platform, so the glyph stands in for them. Editor windows (part 5 of 6):
"Open in new window" in the navigator opens a page in an undocked editor, or in the main working window once one is
designated (pop-up of an undocked editor's tab; it gets a blue frame); "Dock" in that pop-up puts a tab back, the
built-in "Undock" ejects one. An undocked editor shows its own ribbon of the context tabs, and in them only editor
commands (Insert, Edit and View categories), never user tabs or other commands. The main status bar shows a marker
while a text is edited in place, the editor status bar the language it is entered in. Two editors at once: a line
started in an undocked editor continues after a window zoom there (GED-001). Flyouts (part 6): a panel's pop-up
pins it to the right, top or bottom margin, where it waits as a tab; pointing at the tab shows it over the work area,
leaving hides it, and Dock restores it; flyouts are kept with the window layout and in workspaces. Undocked editors
are windows inside the main window (egui_stack surfaces), not separate desktop windows: one per screen and task-bar
thumbnails need several native viewports, which the dock library does not drive yet.
T2.27 defines the five project groups in the user settings (the first two named Schematic projects and Macro
projects, three more named freely), each with a palette colour that, when activated, marks its projects: a coloured
edge at the project in the navigator (the current project and the other open ones), at the project settings, and a
border around its editors. A project's group is a project setting. Up to ten additional navigators, each for the
open projects of one group, open and close together under View (Further navigators); each keeps its own view and
page filter. The page navigator is the only navigator type until devices and other project data have navigators.
T2.28 keeps several element clipboards when the user setting asks for them: copy and cut ask for a description, and
paste offers a choice (newest first); otherwise each copy replaces the one clipboard. Texts copied in the editor go to
the system clipboard as plain text for other programs, and text another program copied comes back on paste as a new
text placed with the mouse, its line breaks kept (GED-009). With the page list's cell cursor active, Copy puts the
selected rows on the system clipboard as an HTML table with the column headers and as tab-separated text without
them; the page list is the only table that edits properties cell by cell so far, and tables that come with later
phases share its cell cursor and with it the copy.

```
Phase 0–1 (T1.4: command history, undo and redo lists): GED-007 GED-057
T2.1:
T2.2: GED-002 GED-054
T2.3: GED-003 GED-004 GED-017
T2.4: GED-001 GED-005 GED-006
T2.5: GED-008 GED-007~ GED-006~ GED-049~
T2.6: GED-016 GED-018 GED-021 GED-040
T2.7: GED-033
T2.8: GED-034 GED-035 GED-036 GED-006~ GED-033~ GED-013~ GED-011~
T2.9: GED-013 GED-037 GED-038 GED-039 GED-052 GED-005~ GED-023~ GED-024~ GED-029~ GED-003~ GED-017~
T2.10: GED-011 GED-020 GED-005~
T2.11: GED-023 GED-005~
T2.12: GED-024 GED-029 GED-014 GED-006~ GED-005~
T2.13: GED-054~ GED-032 GED-049 UI-039 GED-033~ GED-023~ GED-022~ GED-036~
T2.14: PDAT-014 PDAT-015 PDAT-016 PDAT-017 PDAT-018 PDAT-019 PDAT-020 PDAT-021 GED-027 PRJ-013~ GED-054~ UI-039~
T2.15: GED-009 GED-010 GED-041 GED-042 GED-053 GED-055 GED-029~ GED-022~ GED-013~ GED-011~ GED-005~ GED-048~ PDAT-014~ PDAT-021~
T2.16: GED-031 GED-070 GED-009~
T2.17: GED-015 GED-013~ GED-011~
T2.18: GED-012 GED-025 GED-026 GED-028 GED-056 GED-031~ GED-015~
T2.19: GED-061..069 GED-029~ GED-004~ GED-013~
T2.20: GED-043..047 PAGE-026 PAGE-011~ PRJ-003~ GED-048~ GED-027~
T2.21: PAGE-024~ PRJ-007~
T2.22: UI-007~ UI-008~ UI-012~ UI-013~ UI-016~ UI-017~ GED-001~ PDAT-016~ GED-066~ GED-068~ PAGE-011~ GED-046~ PAGE-029~ PAGE-031~ PAGE-034~ GED-015~
T2.23: PAGE-043 PAGE-045..047 PAGE-051 PAGE-052 PAGE-010~ GED-049~ PDAT-016~ GED-009~ PAGE-011~ GED-045~
T2.24: PAGE-041 PAGE-042
T2.25: PAGE-053..056 PAGE-010~ PAGE-051~
T2.26: PAGE-027..038 PDAT-022 GED-056~
T2.27: UI-046
T2.28: GED-024~ GED-009~
Phase 3 (symbols and macros: printing symbol libraries and macro projects; rotating and flipping them, converting components to graphics, quick snap, entering and jumping to insertion points, symbol formats and colours, layers of symbols and placements, Find with its results dialog, property texts and their leader lines, docking, moving, resetting and directly editing them, symbols and functions in groups, blocks and arranging; images in the symbol editor and in master data, storing them from master-data synchronisation, property values placed as hyperlinks; window macros from DXF/DWG and inserting drawings in the symbol editor; symbols exported as CAD blocks with their properties as attributes): PAGE-039 PAGE-040 PAGE-030~ PAGE-054~ GED-043~ PAGE-026~ GED-045~ GED-012~ GED-025~ GED-026~ GED-028~ GED-014~ GED-030 GED-019 GED-037~ GED-005~ GED-032~ GED-049~ UI-039~ PDAT-014~ PDAT-019~ PDAT-021~ GED-009~ GED-055~ GED-031~ GED-070~ GED-071
Phase 4 (path function texts need paths and functions; connection point overlays; settings and dialogs of connections, macros, PLC and shields; jumps between functions, devices and reports in PDF with their zoom and the simplified jump option): PAGE-043~ PAGE-047~ GED-058..060 GED-022 GED-048 GED-051 GED-041~ GED-042~
Phase 5 (forms and reports: placeholder texts, fitting them at report generation, value/unit, date/time and display of placeholder and special texts, the check for undersized texts; placeholders shown as images, QR codes and hyperlinks; plot frames as files with their editor and properties, browsing for a project's standard plot frame; printing forms and plot frames, and documents entered at parts; inserting DXF/DWG in the form and plot frame editors, forms and plot frames exported as CAD blocks): PAGE-039~ PAGE-030~ PAGE-054~ PAGE-056~ PAGE-024~ PRJ-007~ GED-043~ GED-047~ GED-045~ GED-009~ GED-010~ GED-055~ GED-048~
Phase 7 (2D panel layout, operational sequence sheets and GRAFCET): GED-072..090
Phase 6 (translation, and texts showing several languages; project compression removing unused stored images and documents; PDF output languages and the texts-in-PDF table; read-only and linearised PDFs, which the PDF writer cannot make yet; the printer driver's properties dialog): PAGE-054~ PAGE-045~ PAGE-047~ GED-043~ PDAT-016~ GED-042~ GED-055~
Phase 8 (3D models and model view pages in PDF, file names from layout spaces; 3D graphical editing settings, the 3D coordinate system and line grid, 3D input box values, model view colours, 3D layers and layout spaces, grouping 3D objects, dimensioning to midpoints in 3D model views): PAGE-045~ PAGE-046~ GED-025~ GED-065~ GED-050 GED-003~ GED-018~ GED-013~ GED-048~ PDAT-016~ PDAT-018~
```
