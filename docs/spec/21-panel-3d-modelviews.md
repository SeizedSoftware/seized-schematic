# 3D Mounting Layout, Model Views and Viewer Mode

## Overview
This area covers the 3D mounting layout (physical panel/enclosure design) of Seized Schematic. Engineers place enclosures, mounting panels, rails, ducts, electrical and fluid power devices and mechanical accessories into 3D "layout spaces" that are independent of schematic pages, check fit and clearances, define manufacturing cut-outs, and derive production documentation from the result: 2D model views, drilling views and copper unfolds placed on project pages, enclosure legends, mounting lists and exported 3D data. It also covers the authoring of reusable 3D macros and the "device logic" (placement areas, handles, mounting surfaces, points, lines, grids, base points, connection points) that makes an imported 3D body placeable. The area depends on the parts catalog (dimensions, macros, drilling patterns, connection point patterns), the device-tag/numbering system, the navigator/filter framework and the report/page generation framework, which are specified in other areas. The source material contains no separate "viewer mode" topic beyond viewing, measuring and navigating a layout space; those capabilities are specified here, and a read-only viewer behaviour is flagged in the open questions at the end.

## Concepts and data model

### Layout space
- A **layout space** is a named 3D container stored in the project. It holds 3D objects (enclosures, panels, rails, ducts, part placements, cut-outs, locked areas, mounting aids, auxiliary lines). It is independent of schematic pages.
- Attributes: name (auto-suggested as an incrementing number, editable), structure identifiers (the same identifier set used for device tags), description (shown in the navigator tree), user properties, and for macro projects the macro properties (name, description, variant, version, source/reference).
- Coordinate system: right-handed X (red), Y (green), Z (blue). Default view is an isometric, shaded view. Isometric viewpoints are named SW, SE, NE, NW, with Y pointing north and the camera tilted 60 degrees downward.
- Deleting a layout space removes only the 3D placement of objects that also exist elsewhere in the project (for instance a panel also placed in a schematic stays as a device and can be placed again); objects that exist only in the layout space (for example a rail) are deleted entirely.
- A layout space must exist before any 3D work is possible. Two project kinds exist: normal projects and macro projects (master-data authoring). Several logic-editing and import functions are macro-project only (noted per requirement).

### Object types in a layout space (hierarchy)
Layout space > enclosure / mounting panel > frame profiles, wall panels, doors, rails, ducts, part placements, busbar systems, cut-outs, locked areas (restricted placing area, restricted cut-out area), mounting aids (mounting point, mounting line, mounting grid, base point, auxiliary line), placeholder objects. Every object has a hide/show state and an indicator for automatically activated or directly activated mounting surfaces. Mounting surfaces are children of the item that owns them.
- Hierarchy rule: a superior item carries its subordinate items. Moving or deleting a superior moves/deletes the placed items, except where the "immovably attached to superior" property is relaxed temporarily (see placement options).
- Grouping sign: enclosures carry the grouping identifier "S<enclosure number>"; mounting panels carry "MP<mounting panel number>". The grouping sign is inherited by everything placed beneath and prefixes the item designation in navigator trees.
- Length-variable items: the four rail/duct kinds (mounting rail, wire duct, C horizontal rail, user rail), plus busbar systems with extra features.
- Enclosure types in the parts catalog: body type (housing is one 3D object; door and mounting panel separate) and component type (profiles, walls, doors, mounting panel are individual objects). In both, the parts are attached to the enclosure through the "immovably attached to superior item" property.

### Device logic (interactive elements)
| Element | Purpose | Display colour |
|---|---|---|
| Placement area | Face of a macro with which it sits on a target; defines mounting depth and rotation; 9 automatic handles | - |
| Handle | Point by which an object hangs on the cursor and snaps to mounting points; automatic (9 on the placement face) plus optional user-defined (projected onto the placement area) | user-defined orange, default red |
| Mounting point | Snap point/line/area on a 3D object accepting only suitable handles | user-defined green, default blue |
| Mounting line | Line on a non length-variable item along which objects can be placed with a defined alignment | - |
| Mounting surface | Planar face on which parts may be placed; has origin at bottom-left, X/Y axes, and optionally a field size (NC reference) | highlighted when active |
| Mounting grid | Rows/columns of snap intersections on a surface | - |
| Base point | Fixed mounting point for accessories at predefined positions | cyan |
| Connection point | Wiring entry on a part placement with position, direction vector and routing direction | red cuboid with arrow |
Functions "mounting aid" display toggles control visibility. Only placement areas and handles are restricted to macro projects; the rest can be used in any project.

### Part placement (3D)
Attributes: displayed device tag, full device tag (structure identifiers + displayed tag), designation (meaningful only for terminals), function definition (derived from the part's item, changeable), item designation, used drilling pattern, local connection point pattern flag, mounting clearances (from part), output-in-mounting-list flag, legend item, immovably-attached flag, requires-holes-in-mounting-surface flag. Part dimensions are width/height/depth from the part, or a 3D macro; if neither exists a cuboid is built from user-entered dimensions.

### Model view
Attributes: unique view name, multilingual description, layout space reference (exactly one), basic items (subset of layout space), per-object visibility overrides, viewpoint (orthogonal: top, bottom, left, right, front, rear; isometric: SW, SE, NE, NW), style, scale setting and scale, labeling scheme, rotation (0/90/180/270 counterclockwise), do-not-auto-rotate-layout-texts flag, automatic dimensioning scheme, selection scheme, apply-viewpoint-to-mounting-surface flag, frozen flag, edge width, black-edges flag, suppress-enclosure-legend flag. The view is defined on a page by two corner points. Drilling views and copper unfolds work the same way.

### Schemes
Reusable named configurations stored in the project or user settings: item labeling scheme, automatic dimensioning scheme, item selection scheme (stored in project), export schemes (STEP/VRML/IFC/JT, stored per user), connection point column scheme.

## Requirements

### P3D-001 Layout space entity, coordinate system and deletion `[ext]`
**Shall:** Seized Schematic shall let users create, hold and delete layout spaces as page-independent 3D containers with a defined coordinate system and default view.
**Details:**
- A layout space is created from the layout space navigator with name, structure identifiers and description; a layout space must exist before any 3D object can be created.
- Axis colours: X red, Y green, Z blue; all three axes are visible in the isometric view. Default presentation is isometric and shaded (surfaces filled and lit according to angle).
- Layout spaces can be added, edited, deleted, and populated with devices. Deleting a layout space can leave devices in the project when they also have another placement (e.g. a mounting panel placed in a schematic); items that exist only in the layout space are removed with it.
- The 3D model is displayed in its own window area, separate from pages; the navigator offers a graphical preview of the selected level.
- Layout spaces are created in both normal and macro projects; in macro projects each 3D macro corresponds to one layout space.
**Acceptance:** Create a layout space, confirm axis colours and default isometric shaded view; delete it and confirm a panel that was also placed in a schematic remains in the project while a rail-only item is gone.

### P3D-002 Layout space properties `[ext]`
**Shall:** Seized Schematic shall provide a properties dialog for a layout space with name, structure identifiers, description and property list.
**Details:**
- Name: automatically proposed as a number, incremented for each new layout space; may be extended or replaced by the user.
- Structure identifiers: editable through a sub-dialog (same identifier set as device tags).
- Description: free text, also shown in the navigator tree.
- A properties group lists further layout space properties (in macro projects: macro name, description, variant, version, source/reference, and a table "macro definition" in which several macro names/descriptions can be assigned to the same layout space so that one prepared layout generates several macros).
- Opened from the navigator popup menu "Properties" on the layout space node.
**Acceptance:** Create two layout spaces and verify the proposed names are consecutive numbers; edit the description and see it in the tree.

### P3D-003 Layout space navigator (tree and list) `[ext]`
**Shall:** Seized Schematic shall provide a layout space navigator that displays layout spaces and their placed objects in tree and list views with filtering.
**Details:**
- Opened from the home ribbon or, when another editor is active, from the view/navigator menu. It works without reference to project pages.
- Filter drop-down: lists available filters; applied to both tree and list; entry "not activated" disables filtering; a button opens the filter manager (create, edit, delete, copy, export, import). The filter drop-down popup offers Deactivate (when a filter is set) and Activate <last filter> (when none is set), allowing fast toggling.
- Quick input: for an active filter, one input row per filter criterion lets the user change the criterion value in place; several quick inputs may be active.
- Tree: top level is the layout space; below it, devices are grouped starting at the mounting panel or superior enclosure, with each item nested beneath the item it is placed on. Default label is the item designation including the grouping sign (mounting panel grouping sign "MP<n>" is inherited and prefixes designations of everything beneath). Device tags are not shown by default.
- Tree icons distinguish types and their shown/hidden status: layout space, enclosure, frame profile, wall panel, door, mounting panel, rail, duct, part placement, the two kinds of locked area, cut-out, placeholder objects (collective and individual), each kind of mounting aid, and mounting surface (marked differently if activated automatically or selected directly).
- List: all devices of the layout spaces in the project; columns and sorting follow the configured representation.
- Each hierarchy level can be shown separately in the 3D area.
- A shared "configure representation" setting (item designation with grouping sign [default], item description, device tag, part number, item number) governs tree and list of the layout space navigator, the 3D object selection dialog and the show/hide dialog; changing it in one changes all. If none is ticked only the item designation without grouping sign is shown.
**UI:** Filter drop-down with manager button, quick-input rows, Tree tab, List tab, popup menu (see P3D-004).
**Acceptance:** Place a panel with two rails; the tree shows layout space > panel > rails with the "MP<n>" prefix; switching configure representation changes labels in all three dialogs.

### P3D-004 Layout space navigator actions `[ext]`
**Shall:** Seized Schematic shall offer a context menu on navigator entries with the 3D management actions listed.
**Details:**
- New: opens the layout space properties to create a layout space with name and predefined properties.
- Open in new window: shows the chosen layout space in its own detached 3D window.
- Delete: removes the layout space, or a placed device with everything beneath it (see P3D-001 for retention rules).
- Update main elements, Update part placement, Exchange parts, Edit legend item: see P3D-041 to P3D-043.
- Go to (cross-referenced / all representation types): puts related functions into the jump list and opens it.
- Go to (graphic): shows the object in the editor; when a part is then being placed, a suitable surface under a cursor that rests about one second is activated automatically (colour change and 3D snap points appear).
- Activate directly / Cancel direct activation (mounting surfaces only): see P3D-012.
- Show: choose Selection (everything below the selected node), All, Only mounting panels, Only doors. Hide: hides the layout space contents or selected component; reversible through Show > Selection.
- Simplified representation: see P3D-011.
- List with preselection (tree only): the list view opens with an automatic filter containing the currently selected elements. Select in tree (list only): reveals the selected object in the tree.
- Mounting surface > Adjust X-axis / Adjust Y-axis, Change size; Field size; Generate mounting surfaces (see P3D-027).
- Generate connection point pattern (see P3D-035).
- Edit in table: tabular editing of properties of selected objects. Properties: part placement properties; Properties (global): properties of the main function and all its representations.
- Standard table menu entries (depending on field type) are available as in other navigators.
**Acceptance:** Delete a panel from the tree and verify all devices beneath it are removed from the layout; Hide then Show > Selection restores them.

### P3D-005 Logical structure and macro-project hierarchy editing `[ext]`
**Shall:** Seized Schematic shall maintain a logical hierarchy of placed items and, in macro projects, allow users to restructure it by drag and drop.
**Details:**
- All items have hierarchical dependencies; moving or deleting a superior item moves or deletes dependents. The logical structure is usable in reports.
- In a macro project the hierarchy can be edited by drag and drop (e.g. attach an enclosure door to the right-front vertical frame profile instead of the enclosure).
- Allowed drop targets: general chassis, general rail, and items whose function category is enclosure, housing, system accessories, lock systems or 19-inch design.
- Assembly nodes (see P3D-044) restrict drops: "enclosure" and "body" definitions are fixed in place, and routing accessories (cable or tubing ties, protection) cannot be dragged at all.
**Acceptance:** In a macro project drag a door onto a vertical profile; moving the profile moves the door.

### P3D-006 3D mounting layout navigator (device list) `[ext]`
**Shall:** Seized Schematic shall provide a navigator that lists project devices with an assigned part and places them into a layout space.
**Details:**
- Tree shows electrical and fluid power devices of the project whether or not placed; identifier-based; parts without device tag grouped under a separate node; placed devices get an extra icon; devices placed in the layout space but absent from the schematic get a distinct icon.
- Same filter, quick input, tree/list behaviour as P3D-003. List sorting follows the configured representation.
- Multi-selection in tree or list is allowed; selecting a tree node places all affected devices together; drag and drop from navigator to layout space also places them.
- Menu: New device (opens part selection; places a part that is not in the project structure), Delete (only if a placement exists; asks for confirmation; deletes placements, keeps parts and functions), Place (parts in the project but not yet in a layout space; connection preview available), Go to (graphic), List with preselection, Select in tree, Configure representation.
- Opened from the 3D mounting layout ribbon group or the navigator menu.
**Acceptance:** Multi-select three unplaced devices, choose Place, and verify they are placed one after another using the chosen placing mode.

### P3D-007 Copying layout spaces and Adapt structure `[ext]`
**Shall:** Seized Schematic shall support copy, cut and paste of layout spaces with renaming of the target.
**Details:**
- Dialog table: Source (read-only), Target (editable or auto-generated), Overwrite (replace layout spaces with identical name in target project), Automatic layout space name (take the highest existing number plus one; example: spaces 1,2,3 present, copying 1 proposes 4), Reset (restore original structure identifiers).
- If the project numbering setting is "with prompt", an insertion-mode dialog asks how device tags are numbered in copies; choosing Number renumbers both device tags and grouping signs of the items.
- After OK the layout spaces are inserted with the new structure identifiers and device tags.
- Saved layout space views are not carried along when copying single layout spaces (see P3D-010).
**Acceptance:** Copy layout space 1 in a project with spaces 1-3 with automatic naming and get space 4 with renumbered tags.

### P3D-008 Camera, pan, zoom, rotate, viewpoints and background `[ext]`
**Shall:** Seized Schematic shall provide navigation of the 3D view by pan, zoom, rotate, preset viewpoints and configurable background.
**Details:**
- Pan: hold middle mouse and drag; holding Shift while dragging switches to rotating. A user setting selects whether the middle button pans or rotates (default: pan, and rotate with Shift).
- Zoom: wheel zooms around the cursor in steps; Zoom in / Zoom out commands (assignable to the ribbon) zoom around the coordinate origin.
- Viewpoints: six orthogonal (top, bottom, left, right, front, rear) and four isometric (SW, SE, NE, NW; compass-based, tilted 60 degrees downward). Commands in the view ribbon or the navigation cube; also assignable shortcuts and 3D-mouse function keys. Changing viewpoint animates the rotation unless the user setting "rotate when changing viewpoints" is off.
- Rotate viewing angle: a mode (ribbon or status bar button) in which dragging with the left button rotates the view.
- Background: user setting with two colours (Shading background 1 and 2); different colours give a vertical gradient from the top colour to the bottom colour, identical colours give a flat background.
**Acceptance:** Switch to NW isometric with and without animation; set two background colours and see a gradient.

### P3D-009 Navigation cube `[ext]`
**Shall:** Seized Schematic shall show an interactive navigation cube in the layout space for fast selection of orthogonal and isometric views.
**Details:**
- Placed at top right. Faces, corners and edges are clickable: 6 orthogonal + 20 isometric views in total.
- A home button below the cube selects the user-defined home view (any of 6 orthogonal or 4 isometric viewpoints; set via settings, a "set as home view" ribbon command, or a shortcut).
- In an orthogonal view, triangle buttons at the top, left/right and bottom of the cube turn the view by 90 degrees about X, Y or Z. Arrow buttons above the cube rotate any selected view by 90 degrees clockwise/counter-clockwise.
- Face colour follows the current axis: red X, green Y, blue Z.
- Keyboard: ten shortcuts for the 6 orthogonal and 4 isometric views, two for rotating by 90 degrees, one for home view and one to define it.
- When the status-bar "rotate viewing angle" mode changes the angle by mouse, the cube rotates accordingly. The status bar also offers a drop-down to set views without the cube.
- User settings dialog: Navigation cube visible (default on), Home view (6+4 options), Navigation cube size (five sizes from very small to very large, buttons scale too), Rotate when changing viewpoints (default on; also governs status-bar rotation commands and viewpoint shortcuts).
**Acceptance:** Click a cube corner to get an isometric view; change size to "very large" and see buttons scale; hide the cube via settings.

### P3D-010 Saved layout space views `[ext]`
**Shall:** Seized Schematic shall save up to 10 named views per layout space and re-apply them.
**Details:**
- Dialog is a pinnable/unpinnable flyout next to the insert center; when unpinned it collapses to a vertical tab. It contains 10 tiles, each showing a preview image of its stored view, plus a toolbar with Add current view and Delete view.
- Saving: select a tile, Add current view (or double-click an empty tile). Overwriting an occupied tile requires confirmation.
- Using: Use view (or double-click) applies the stored view. Before applying, the user can toggle "Viewing angle on/off" and "Visibility on/off" per tile (tile icons show whether the camera angle and/or the shown/hidden state of items and connections are applied).
- Rename view (default names View 1 to View 10). Delete view requires confirmation.
- Each tile can be given a shortcut key through the shortcut customisation (commands Activate layout space view 1 to 10).
- Storage: per layout space, per project; kept when the whole project is copied, not kept when single layout spaces are copied within or between projects.
**Acceptance:** Save a view on tile 3 with visibility enabled, hide items, then apply tile 3 and see items restored.

### P3D-011 Simplified representation and drilling view `[ext]`
**Shall:** Seized Schematic shall provide a simplified display for heavy items and a drilling view mode.
**Details:**
- Settings select which items are simplified: terminal strips (shown as one block with strip label instead of individual terminals) and 3D macros (replaced by cuboids of the item dimensions). Applies to existing and future placements. Positions of dependent parts do not change. Triggered through the navigator "simplified representation" action.
- Drilling view toggle (view ribbon): sets all part placements to 50% transparency and shows every drilling pattern stored on parts on the mounting surface where it was placed, passing through lower components; manually inserted cut-outs are not part of this view. Switching the toggle off hides it.
**Acceptance:** Enable simplified representation and see a terminal strip reduced to one block; toggle drilling view and see 50% transparency plus drill holes.

### P3D-012 Activating mounting surfaces `[ext]`
**Shall:** Seized Schematic shall let the user choose the target surface for placement either automatically under the cursor or directly from the navigator.
**Details:**
- Automatic activation works for any uncovered surface or item: when a placement command is running and the cursor rests about 1 second over a surface or item, it is highlighted in colour and becomes activated; the cursor is then confined to it. The user places devices with one point entry, mechanical components with two. To switch, use Go to (graphic) on another node and repeat.
- Direct activation (navigator action on a mounting surface): sets the front view, hides all uninvolved components, shows the surface with its placed items and a grid. Reaches covered or rear surfaces. Re-run to change surface.
- Cancel direct activation: releases the surface, returns it to normal colour, hides the grid, and re-enables automatic activation.
**Acceptance:** Activate directly the rear mounting surface of a door; only it and its devices are visible with a grid; cancel restores the display.

### P3D-013 Placement options `[ext]`
**Shall:** Seized Schematic shall provide a placement-options dialog that controls rotation, handle, offsets, hierarchy integration and multiple placement.
**Details:**
- Part placement group:
  - Angle: 0, 45, 90, 135, 180, -45, -90, -135 or any typed value; rotation around the handle and Z-axis. Disabled for enclosures and length-variable devices (for those 0/90/180/-90 are set by dragging direction after the start point) and for drill and threaded holes (symmetrical).
  - Handle: position of the object relative to the cursor (lower left, lower center, ...); cuboid-based placements have handles at base corner points; [A] cycles the handle clockwise.
  - Offset X/Y/Z: default 0, mm or inch, relative to the handle. When coordinates are typed in the input box the dialog offsets are ignored.
  - With regard to mounting clearance: when ticked, the mounting clearances defined on the part are added to handle coordinates as an offset when the handle changes.
  - With reference to original position: only for Move, Duplicate, Rotate, Insert; on OK the held objects are moved by the offset immediately and the action completes without a click.
  - Extended handle logic: when ticked only the mounting/base points named in the handle's logic are offered; always on for macros with assigned mounting points; unticking offers all points and allows free placement.
  - Integrate into enclosure hierarchy (only for mounting panel and enclosure function definitions): ticked = the placed panel/enclosure is hung below the item it was placed on (stacked panels with spacing); unticked = placed directly below the layout space node so panels can sit adjacent on one level. When items integrated in the hierarchy are moved they move with their superior. Items below the layout space node have no superior and move individually or as multi-selection. For mounting panels the "immovably attached" property is lifted temporarily when moved with the Move command or the V key; for other items it is lifted when dragged with Shift held. The option can be used afterwards to change an existing panel's hierarchy assignment (pick it up with Move, tick the option, put it back).
- Multiple placement group: Quantity; Distance in mm/inch; Distance reference (intermediate space between edges [default] or center to center; may be changed mid-placement and then applies to the rest; independent of handle); Placing mode: left to right, right to left, top to bottom, bottom to top (the last two unavailable for enclosures and panels), or Individual (selected items hang on the cursor one after another). With the first four, distance applies and the same handle is used for all.
**Acceptance:** Place four devices left to right with 10 mm gap between edges; then switch distance reference to center distance and check the remaining positions.

### P3D-014 Placing enclosures `[ext]`
**Shall:** Seized Schematic shall place enclosures from the parts catalog into a layout space.
**Details:**
- Start via the Devices ribbon "Enclosure" command and the part selection dialog. The enclosure follows the cursor as a detailed preview sized from the part's height, width and depth; current handle shown red with a red square snap point; [A] cycles back-left, back-right, front-right, front-left; Placement options available; click places.
- Two types (body, component) as in the data model.
- On placement the grouping identifier S<number> is entered in the navigator and inherited by enclosure components and everything placed in it; add-on accessories placed with the enclosure are grouped logically. Moving an enclosure or enclosure item moves everything placed on it. The part stays on the cursor for repeated placement.
**Acceptance:** Place a component-type enclosure; confirm S-grouping on all its children and that moving it moves a pre-placed rail.

### P3D-015 Placing mounting panels and free mounting panels `[ext]`
**Shall:** Seized Schematic shall place mounting panels from catalog parts or as free panels defined by dimensions.
**Details:**
- Catalog panel: panel hangs as a transparent preview of the part size; four handles marked gray with the current one red at bottom-left; [A] cycles bottom-left, top-left, top-right, bottom-right; Placement options; click places. Near a corner point of another panel or enclosure profile a red 3D snap point appears and the panel snaps to it.
- Free mounting panel (no enclosure profile, no part selection): dialog with width, height, depth (suggested values may be accepted; blanks block placement); then placed like catalog panels. It has the same properties and edit options and can later be assigned a part.
**Acceptance:** Place a free panel 600 x 800 x 3 and later assign a catalog part number.

### P3D-016 Placing length-variable items `[ext]`
**Shall:** Seized Schematic shall place mounting rails, wire ducts, C horizontal rails and user-defined rails with a freely defined length.
**Details:**
- Normally onto panels or profile mounting surfaces. Where the part has a drilling pattern, cut-outs are generated automatically; any generated cut-out lying wholly or partly in a restricted cut-out area is replaced by an alternative outside that area.
- Handle for these items: [A] cycles center, top, bottom; also selectable in placement options. Item hangs transparently with the part height but undefined length.
- Method 1 (two points): enter start point, drag like a line (item shown at current length), enter end point; the part remains on the cursor.
- Method 2 (adopt length): requires a length-variable item on the same surface; choose "Adopt length", click a placed item; the new item takes its length and may move only parallel to it; click to place.
- Method 3 (centered with length adoption): needs two placed items; after adopting length choose "Place centered" and click a second placed item; the new item is placed centrally between the two.
- Holding Ctrl while picking two consecutive geometric points places the handle/start/end point at the midpoint between them (e.g. center of a drill hole).
- Uses automatic or direct activation. Collision check engages after the first point (see P3D-037).
**Acceptance:** Place a rail by two points, then place a second rail by adopting the first one's length and parallel offset.

### P3D-017 Busbar systems `[ext]`
**Shall:** Seized Schematic shall place busbar systems consisting of busbars and supports in one step.
**Details:**
- Sources: ribbon command, parts master data navigator, bill-of-material navigator, insert center, device list, window macros, parts portal. Typically on mounting panels, but any mounting surface is allowed. Selection/placement works like length-variable items.
- Features: busbars and supports placed together; number of supports adjustable and modifiable later (also none); a placed system can be edited without losing items on it; a drilling pattern can be attached to supports via the parts catalog; delivery lengths are respected automatically; devices can be placed directly on the poles; each pole has its own part number and may have individual length (reported individually in the bill of materials); poles are manufactured individually and drilled for connections.
- Before placement the system verifies that it can be computed from catalog data; if required part properties are missing a message is shown and placement is cancelled.
- If the support part has a graphical macro, the handle defined in that macro is used first (e.g. centered on a drill hole). Default handles not defined in the macro are selectable in placement options or by cycling. For an integrated busbar system, the handle sits at the support's left side for the start point and switches to right for the end point; with a support macro, the macro's handle is used for both.
**Acceptance:** Place a four-pole system with three supports; add one support afterwards while keeping devices on the poles.

### P3D-018 Placing devices `[ext]`
**Shall:** Seized Schematic shall place electrical, fluid power and mechanical devices into the 3D layout.
**Details:**
- Devices (including panels, rails, ducts and other mechanical parts as devices) are placed on rails, panels or profile mounting surfaces; chosen from the insert center "devices" folder tree.
- Preview on cursor: dimensions from part width/height/depth; if a 3D macro exists it is shown; handle shown red with square snap point; [A] cycles left/right or through the 9 base points; Placement options for handle and offset.
- If neither dimensions nor a macro exists, the Dimensions dialog asks for height, width, depth (values prefilled from partial part data; in the user's unit). The dialog is shown only for permitted parts: electrical/fluid parts and certain mechanical ones (busbar adapters: adapter, connection adapter, device adapter; system accessories: cable gland, enclosure component); not for other mechanics or process-engineering parts.
- Devices with several mounting variants have one drilling pattern per variant; on placement a selection dialog appears (can be suppressed with a "do not show again" option, after which the first pattern is used). The selection is stored in the placement's "used drilling pattern" field and later changeable via a drop-down of the part's patterns.
- When several interactive elements (mounting point, base point, mounting grid, mounting surface) coincide at the click position, a selection list appears; navigation by click or cursor keys, each entry highlights its element and previews the resulting placement; confirm by double-click or Enter.
- An enclosure base accessory defined only through width/height/depth needs its depth/height values adjusted so it lands correctly.
- Detailed 3D macros from manufacturers can be memory-heavy; users are advised to simplify.
**Acceptance:** Place a device with no dimensions and no macro; the Dimensions dialog appears and the device appears as a cuboid with those values.

### P3D-019 Cut-outs `[ext]`
**Shall:** Seized Schematic shall let users insert manufacturing cut-outs on panels and construction items.
**Details:**
- Cut-outs are placeholders that penetrate an item and carry coordinates and material thickness for NC use; the 3D body is not modelled with the hole.
- Types (eight): drill hole, threaded hole, rectangle, slotted hole, hexagon, octagon, user-defined outline, and drilling-pattern insertion. Inserted singly or multiply. Placing aids: automatic activation and nine handles ([A] cycles center then eight surrounding positions); Placement options; coinciding mounting elements trigger the selection list (see P3D-018). Angle is disabled for drill/threaded holes.
- Dialog per type (units from project settings; inch input converted to mm):
  - Drill hole / threaded hole: diameter (drop-down lists diameters used in the project plus the latest).
  - Rectangle: type square, rounded or chamfered; width; height; radius / chamfer distance (only for rounded/chamfered).
  - Slotted hole: length (must exceed height) and height.
  - Hexagon / octagon: edge length.
  - User-defined outline: file name of an outline file (extension .fc1) selectable from the company outline directory.
  - From drilling pattern: tree of patterns defined in the parts catalog; all holes are inserted in one step, then the group is dissolved so each hole is an individual object.
- Preconditions: a panel and/or construction items exist.
**Acceptance:** Insert a rounded rectangle cut-out 40 x 20 with radius 3 and verify it appears in the tree under its surface.

### P3D-020 Restricted placing areas `[ext]`
**Shall:** Seized Schematic shall let users lock rectangular regions of mounting surfaces against part placement.
**Details:**
- Applies to panels, profiles, walls and doors; used for later drilling or to keep space for devices mounted from other sides (top cooling units, door monitors). Locked areas are separate 3D objects shown in the navigator under a "locked areas" level of each mounting surface.
- Drawn with the Locked areas > Placement command: activate the surface (auto or direct), draw the rectangle. The Placement options offsets X/Y apply to start and end points.
- Attempting a placement inside is blocked with a message; if the related check run is configured as "prevent errors", the placement is blocked on confirmation.
- Size changes: via the Format properties width and height (relative to bottom-left corner), or graphically by selecting the object and pulling direction arrows at corners and side midpoints, with handles from neighbouring objects for exact positioning.
**Acceptance:** Draw a locked area and try to place a device partly inside; the placement is refused.

### P3D-021 Restricted cut-out areas `[ext]`
**Shall:** Seized Schematic shall let users exclude rectangular regions from drilling-coordinate generation.
**Details:**
- Drawn like restricted placing areas (Locked areas > Cut-out command), but they pass through the whole item and act on the opposite side as well.
- Cut-outs cannot be placed into such an area. Items with drilling patterns can be placed, but their holes inside the area are not shown in the drilling view and not exported as NC data. Placing the area over existing items hides/suppresses pattern holes inside it; already existing cut-outs remain displayed and exported.
- Listed in the navigator under "locked areas"; size change as in P3D-020.
**Acceptance:** Put a restricted cut-out area over a device with a drilling pattern; its holes vanish from the drilling view.

### P3D-022 Duplicate, group and ungroup 3D objects `[ext]`
**Shall:** Seized Schematic shall duplicate and group 3D objects within a layout space.
**Details:**
- Duplicate: select objects/macros/group by frame, run Duplicate; objects hang from the top-left handle ([A] cycles); Placement options give rotation angle, handle and offset; place the first copy; enter total number of elements in the Duplicate dialog; an insertion-mode dialog sets treatment of structure identifiers; copies are generated at the distance of the first copy and appear in the navigator parallel to the originals. Only within the same layout space. Ctrl+drag makes a single copy.
- Group/Ungroup (edit ribbon) combine multiple 3D objects for joint duplicate, copy, move, cut, delete.
**Acceptance:** Duplicate a rail with total 5; four copies appear at constant spacing.

### P3D-023 Rotate around axis `[ext]`
**Shall:** Seized Schematic shall rotate selected 3D objects around arbitrary axes, edges or lines.
**Details:**
- Rotation is about the center of the invisible enclosing cuboid of the selection, with the chosen axis projected through that center. Axes can be edges, auxiliary lines, or axes of mounting points/base points (shown when mounting aids are visible); non-orthogonal lines are allowed.
- Steps: select objects; pick the axis (highlighted under the cursor); pick an end point of the axis to set the rotation direction (the end determines left or right sense); enter the angle. The input box appears immediately or after the first digit, depending on the user setting "always show input box (3D)".
**Acceptance:** Rotate a box 30 degrees about an edge, choosing each end point gives opposite senses.

### P3D-024 Change length of an object `[ext]`
**Shall:** Seized Schematic shall change the length of a single length-variable item after placement.
**Details:**
- One object at a time. Click the object near the end to change; a red snap point sits on that end; the end follows the cursor in both directions. Panel snap points show blue; others when the cursor touches them; panel edges are found without displayed points.
- Input forms: free click; snapping a projection point to another object; typing a value in the input box (no sign or "+" lengthens, "-" shortens).
**Acceptance:** Type -50 to shorten a rail by 50 mm.

### P3D-025 Fit length-variable items `[ext]`
**Shall:** Seized Schematic shall adjust several parallel length-variable items to a common edge or point in one step.
**Details:**
- Applies to wire ducts, mounting rails, busbars, C horizontal rails and user-defined rails. Select items by rectangle, then hover an edge (highlighted) or point (highlighted square) of a vertical duct or panel side and click; items are lengthened or shortened to it.
- Use cases: fit to a panel edge; fit next to a vertical duct; fit between two vertical ducts (two steps).
**Acceptance:** Select five rails of different length and fit them to the panel edge so all end flush.

### P3D-026 Unite objects `[ext]`
**Shall:** Seized Schematic shall merge all objects of a layout space or selection into one item for macro creation.
**Details:**
- Available only in layout spaces (deliberately different from 2D grouping). Geometry is not Boolean-added; the objects are treated as one item in navigator and selection.
- Select by frame (or preselect), then click the snap point to be used as handle of the new item.
- United items can only be separated by undo immediately afterwards.
- Uniting does not shrink macro size; with many identical detailed components it can increase size (macros cannot be compressed), so users should generate macros from the separate components instead.
**Acceptance:** Unite two imported solids and select them as one item in the tree; undo separates them, a later action cannot.

### P3D-027 Mounting surfaces `[ext]`
**Shall:** Seized Schematic shall let users define, adjust and size mounting surfaces on 3D items.
**Details:**
- Definition (Mounting surface command): hover surfaces (highlighted), click one. If other surfaces share the same plane, show them in yellow frames and ask whether to merge them into one mounting surface. A "mounting surface" node appears under the item and its properties open for description and other properties.
- During part placement: surfaces on cuboid-based placements or imported STEP solids lack mounting surfaces; the user can invoke the Mounting surface command during placement and continue afterwards. A surface without a mounting surface is not highlighted.
- Type-specific generation: for items with function definitions body, mounting panel, door, panel, partition, floor sheet (all general) or flange plate, the navigator action Generate mounting surfaces creates all matching surfaces automatically; function definition is set first in the item's properties.
- Rules: rotate the object to its correct position first; boundary points of a surface must be coplanar (poor import quality can violate this and block definition); origin usually bottom-left, and for non-perpendicular surfaces the surface takes the bounding rectangle with bottom-left origin.
- Adjust X-axis / Adjust Y-axis: select two points; points not on the surface are projected onto it; the axis aligns to their connecting direction, the origin moves to the bottom-left of the surface, and the surface is activated for immediate visual check.
- Change size: four lines (two vertical, two horizontal) delimit the usable area; origin is the intersection of left and bottom lines; drag lines; fixes cases where an imported panel plus carrier gives an origin outside the placement area.
- Field size (NC reference): defines production-relevant size and orientation of the machined surface; set via draggable lines, confirmed with the space bar; only for NC-suitable surfaces (panel front, rear/side panel outside, NC front mounting surface, flange plate inside). Automatic assignment occurs for normally machined surfaces; for macros with NC-relevant surfaces it must be set manually.
**Acceptance:** Generate mounting surfaces on a door-type item and adjust a surface's X axis with two points.

### P3D-028 Handles `[ext]`
**Shall:** Seized Schematic shall support user-defined handles on 3D macros and groups.
**Details:**
- A handle is the snap point by which a macro is placed. Besides the automatically generated ones, a user-defined handle can be added (macro projects; select it in placement options under the name "graphical macro"). Command also available for assemblies.
- Definition: object snap on, mounting-aid display on; hover geometry (edge ends, edge centers, corners of the enclosing cuboid), click; shown as an orange cuboid; repeating the command moves it. Always projected onto the placement area.
- Properties: name, description; Logic tab: "all mounting points permitted" (default on, lists each distinct project mounting point once); when off, two lists (project mounting points / assigned mounting points) with transfer arrows and a New button that creates mounting points not yet in the project. Re-enabling "all permitted" returns all entries and deletes newly created points.
- Superior handle for a group: with grouping mode active, frame-select objects, Group, insert handle, click a grouped object, press V to move by that handle. Ungrouping deletes the superior handle; individual handles take effect again.
- During macro save, "define handle" is also offered (see P3D-044).
**Acceptance:** Define a handle with an assigned mounting point list; the macro may then only snap to those mounting points while "extended handle logic" is on.

### P3D-029 Mounting points and mounting lines `[ext]`
**Shall:** Seized Schematic shall let users define snap points and snap lines on 3D objects for exclusive placement of fitting handles.
**Details:**
- Mounting point: point/surface/line snap that accepts only a suitable handle (e.g. rail hole center onto support hole center). Adopts the Z direction of the surface chosen at definition; XY orientation rotatable in 90 degree steps by shortcut or any angle through the placement options; coordinate cross at the cursor shows direction. Also insertable on mounting surfaces or grids. Later changes use Rotate around axis.
- Mounting line: lets 3D objects (e.g. cable clamps) be placed along the full line on non length-variable items (C rails) at a defined alignment, including sloping or non-orthogonal surfaces. Definition: choose a surface whose Z axis sets alignment (object snap on), enter start and end points on a surface or edge; coordinate cross shows alignment.
- Properties dialog (double-click or Properties): name (or select a name/description from existing entries through a button) and description.
**Acceptance:** Define a mounting line on a C rail and place three clamps along it with identical alignment.

### P3D-030 Mounting grids `[ext]`
**Shall:** Seized Schematic shall define grids of snap intersections on surfaces and let placements snap to them.
**Details:**
- Dialog fields per direction (X and Y): grid increment, number of grid lines (a value repeating the increment; "no limitation" extends to the surface end). The numbers of lines in X and Y cannot both be 1. Values refer to the surface origin shown by a coordinate system.
- Procedure: set values, hover/click a surface, the grid hangs freely movable; handle via [A] or placement options with offset; click places; command remains active for further surfaces; end with cancel/Esc. Single-row grids are drawn as small crosses. Stored at the part placement and used e.g. for manufacturer hole patterns on profiles.
- Properties: first tab name and description; Format tab edits increment and line counts per direction.
- Use during placement: popup "Snap to mounting grid" restricts placement to intersections; "Snap to mounting surface" returns to free placement.
**Acceptance:** Define a 3 x 5 grid and place a device only on its intersections.

### P3D-031 Placement areas `[ext]`
**Shall:** Seized Schematic shall let users define and edit a macro's placement area in a macro project.
**Details:**
- The placement area records the face and orientation with which a macro sits on its target and sets the mounting depth. Nine handles are generated on it (corners, edge centers) plus the optional user handle.
- Commands: Define (hover/click a face; parts of the body beyond the face appear transparent; face boundary points must be coplanar), Turn around (180 degrees horizontally, body rotates with it), Move (shift in Z by entered value; positive/no sign up, negative down), Rotate (rotate about center vertically; positive counter-clockwise, negative clockwise; handles stay).
- Not for downloaded catalog enclosures (their areas must not be changed or accessories no longer fit) and, for imported own enclosures, the area is set at import. Also available in assembly mode.
**Acceptance:** Move a placement area by -100 and see the macro sit 100 mm lower in the placement.

### P3D-032 Base points `[ext]`
**Shall:** Seized Schematic shall support automatic and user-defined base points for placing accessories at fixed locations.
**Details:**
- Base points are fixed mounting points used by accessory placement; accessories placed this way cannot be moved afterwards.
- Automatic base points: generated for enclosures created directly from catalog parts (enclosure group, component and body subgroups) only for automatic accessory placement, not for manual placement. Positions: horizontal floor profile (down: left front, left rear, right front, right rear); horizontal cover profile (up: same four); housings exterior and interior each with eight corners (up/down x left/right x front/rear).
- User-defined base points: mounting points with preset properties placed in a macro to define accessory positions on profiles and housings. Command: object snap on; hover geometry (snap points shown); click; coordinate cross; rotate X axis in 90 degree steps; Placement options for any angle and X/Y/Z offset; click to fix; set name/description; placed as a cyan cuboid with a coordinate system. The properties dialog lists every automatic base point as a choice. A duplicate name in the macro warns; the user may place anyway or refuse and rename.
- Also insertable on surfaces/grids; later rotation via Rotate around axis.
**Acceptance:** Define a user base point named like an automatic one and confirm the duplicate warning.

### P3D-033 Mounting aid visibility and device logic overview `[ext]`
**Shall:** Seized Schematic shall treat placement areas, handles, mounting elements and base points as the device logic of a 3D object and allow showing them on demand.
**Details:**
- Device logic enables objects to be placed on other objects, receive other objects, and fit the logical hierarchy. A placement area is the minimum for correct placement; the rest is optional.
- Graphic definition commands: STEP/JT import, Unite, Rotate around axis; logic commands: placement area (define/rotate/move/turn around), mounting point, mounting line, mounting surface, mounting grid, handle, base point. Moving of mounting points, lines, grids and base points as graphical elements (move command or drag and drop) and duplication of points, lines, grids is possible in macro projects.
- Handles can only be defined in macro projects; handles seek matching mounting points; mounting points accept only their handles; the colours of the data model apply.
- Mounting aid toggle (view ribbon): shows all existing aids so they can be selected and edited; aids are otherwise only visible while a placement uses them. Deactivating hides them again.
- Coinciding aids offer a selection list during placement (see P3D-018).
**Acceptance:** Toggle mounting aids and verify handles and points appear in their colours and can be selected.

### P3D-034 Automatic interpretation of enclosure logic `[ext]`
**Shall:** Seized Schematic shall transfer device logic from an existing, fully defined 3D macro to a new, similar one.
**Details:**
- Intended for enclosure series (same design family) and also enclosure components and other 3D macros. Prerequisite: the first item of a design is defined manually (import, function definitions, layers, transparency, placement area, mounting surfaces).
- Procedure: imported objects are in correct X/Y mounting orientation (placement area define/rotate); run Automatic interpretation (before or after selecting by frame); choose one or several template enclosures in the template dialog; with several, a similarity check runs and a results dialog is shown; confirm; the geometry is grouped under an "Enclosure" node and the template's definitions and logic are applied; then create a macro and assign it to a part.
- Result values set automatically on the new item: function definition "enclosure, general", item designation "Enclosure", transparency and colour from layer, layer for 3D graphic enclosure. Transferred characteristics: function definitions, mounting surfaces (and change-size, field sizes), handles, mounting points, base points, mounting grid, transparency, colour, layer, inherit superior layers, designation, description, item ID, property arrangements, immovably-attached flag, requires-holes-in-mounting-surface flag, create-mounting-list flag.
- Limitation: differing door counts, differently united items or large size differences may leave items unassigned; those must be defined manually.
- Similarity criteria: number of items, size and position of items, descriptions of items in the imported file.
- Template dialog tabs: Project-specific (tree of layout spaces, enclosures and panels from all open projects, including macro projects; filter, quick input; multi-select) and Part-specific (parts tree restricted to parts with a 3D macro, list of chosen templates with part number and macro).
- Matching results dialog: columns full item designation (part or item number depending on tab), function definition, quota (percent similarity); sorted by quota descending; maximum 10 entries; select one and OK.
**Acceptance:** Interpret a new enclosure from two templates, obtain the ranked results and verify mounting surfaces are generated on the new item.

### P3D-035 Connection points and connection point pattern on 3D part placements `[ext]`
**Shall:** Seized Schematic shall manage connection points of 3D part placements, defining them graphically or from parts data, with routing direction control.
**Details:**
- Source of connection points: the part's connection point pattern (or function templates). With "local connection point pattern" ticked on the placement, the data is copied, the link to parts data is cut and edits are retained across part synchronisation. Unticked: read-only except identifying fields (designation, plug designation, bus interface name, and for terminals level and internal/external index); equal identifying values mean the same connection point.
- Graphic definition (display connection point designations and directions first): command Connection point > Define; pick a surface (its Z orientation gives the direction); pick the position (snap points shown; may lie off snap points; Ctrl with two points gives their midpoint, e.g. center of a rectangular opening; placement options give X/Y/Z offset). A new row appears in the table with positions and direction vector initially X=0, Y=0, Z=1. Set designation, routing direction, other fields; OK. Shown as red cuboid with designation on the front and a red arrow for direction. Points must lie within the device's geometric dimensions or connections cannot be routed.
- Change direction: show directions, select the whole item (all points) or one point, command Connection point > Change direction, pick a surface; directions align to its Z orientation.
- Change routing direction (edit > routing connections > entry point into routing path network): select devices, choose Automatic/Up/Down/Left/Right in a dialog; sets all connection points of those devices, switches on local connection point pattern; unticking restores the part's original settings. Use case: device on adapter at the top edge of a panel whose wiring runs down to a duct.
- Generate connection point pattern (navigator action): creates a new pattern in the parts catalog named New_<n>, opens parts management so it can be renamed and assigned to a part.
- Properties tab fields: scheme selector (column configuration), local flag, table with row number, status icon (unchanged from catalog / in part but missing in placement / in placement but missing in part), connection point designation (default position: even designations at the bottom, odd at the top when no position set), plug designation, bus interface name, level, internal/external index, X/Y/Z position, routing direction, X/Y/Z vector (relative axis weights; 1 = parallel, 0 = no contribution, intermediate values between, negatives allowed; examples X=1 Y=0 Z=0 parallel to X; X=0.5 Z=1 about 26.5 degrees from X in the XZ plane; X=-0.5 Z=1 about 153.5 degrees; Y=0.5 Z=0.5 at 45 degrees between Y and Z), additional length, connection category, connection dimension (bolt diameter, thread such as M3 or G1/8), min/max cross-section, max number of connections, dual sleeve required, min/max AWG, socket size (tool tip, e.g. 3 x 0.5, PZ 1, TX 5), min/max tightening torque (N m), stripping length (mm), bus interface.
- Stripping length here serves connection lists and labels only; a wire fabrication machine export (e.g. Komax) needs its own stripping lengths in that export's settings.
- Popup: "Adapt connection point pattern" produces a local pattern and removes contradictory points if the same points exist on the schematic device.
**Acceptance:** Define a connection point graphically, edit its vector, then change routing direction to Down for the device and see the local flag set.

### P3D-036 Grid, align, distribute and line up `[ext]`
**Shall:** Seized Schematic shall provide grid snapping and arrangement commands for 3D part placements.
**Details:**
- Grid: a line grid is shown during 3D placement; insertion/element points lie on crossings. Up to five grid sizes can be stored in user settings (separately for 2D and 3D) and chosen from a status-bar drop-down. Snap to grid toggle (status bar) is independent of grid display. Align on grid moves selected objects so their key points (handle, placement point) lie on the grid, regardless of snap state.
- Align horizontally / vertically: front viewpoint required; objects must share a mounting surface or rail (otherwise unavailable); the line passes through the centers of the two objects farthest apart; all objects are aligned to it. Run Align on grid afterwards to restore grid positions.
- Distribute evenly (space horizontally / vertically): same prerequisites; first and last define the span and others are evenly spaced between. For wire ducts, spacing is based on center axes (not gaps) because widths differ. Grid is ignored; use Align on grid afterwards.
- Line up without gaps: for part placements on a mounting rail, C rail or busbar; viewpoint irrelevant. Frame the placements, run the command, hover along the rail toward the closing direction (left/right/up/down), click the last placement after the gap; all placements are moved together without gaps. Alternative: line up against a rail end by clicking the small red marker at the rail end center. Mounting clearances defined on the placements are retained; subordinate elements move along and may overlap neighbours or collide (e.g. terminals with latches).
**Acceptance:** Select four modules with gaps on a rail and line them up leftward without gaps.

### P3D-037 Collision check `[ext]`
**Shall:** Seized Schematic shall detect overlaps between 3D items during editing and in a subsequent check run.
**Details:**
- Active when placing, moving, copying, duplicating, rotating or extending items; toggled by a ribbon option and can be turned off. Colliding items are coloured with a user-configurable collision colour; the collision is reported in the status bar; further point entry is prevented (e.g. second point of a rail).
- All item types are included regardless of visibility; for length-variable items the check starts after the first point; touching items without overlap show snap points but are not collisions.
- Intentional overlaps (such as a monitor integrated into a door) are not collisions. Safety areas (mounting clearances) of parts are taken into account.
- A separate check run reports collisions after the fact ("3D graphic of the placement collides with <x>").
**Acceptance:** Drag a rail through a placed device; both items colour, status bar shows the collision and the end point cannot be set.

### P3D-038 Mounting clearances `[ext]`
**Shall:** Seized Schematic shall show part mounting clearances as transparent surrounding volumes.
**Details:**
- A part carries mounting clearances in width, height and depth (mounting data) guarding thermal limits for neighbouring parts. A ribbon toggle shows them as transparent bodies around placements that have them.
- During placement the handle can be referenced to the item edges (default) or to the clearance envelope (placement options). Collision check and line-up consider clearances (see P3D-036, P3D-037).
**Acceptance:** Toggle clearances on and see a transparent body around a device whose part defines them.

### P3D-039 Auxiliary lines `[ext]`
**Shall:** Seized Schematic shall support 3D auxiliary lines as positioning aids.
**Details:**
- Types: line through 2 points; line parallel through a point (copy of an existing line or edge hung on the cursor and placed parallel). Commands are available through ribbon customisation.
- Placed on mounting surfaces (automatic or direct activation) but also allowed elsewhere; unlike 2D lines endpoints carry a Z coordinate. Object snap finds end points, center points and true intersections (lines at the same height).
- Can be moved, copied, duplicated and deleted like 2D lines; displayed in model views; usable as rotation axes (P3D-023); not exported to IFC/STEP by default.
**Acceptance:** Draw two crossing auxiliary lines and snap a device to their intersection.

### P3D-040 Measuring `[ext]`
**Shall:** Seized Schematic shall measure distances between points and edges in a layout space.
**Details:**
- Command in the 3D layout space ribbon group; a result window shows the coordinates of the measured elements, distances and the shortest distance between them. Prompts for first and second point or edge; hovered edges highlight yellow; points show as yellow squares; Shift temporarily shows grouped enclosure elements individually. Connecting line drawn between the measured points.
- Points/lines are projected onto a common mounting surface and correlated there; if no common surface exists, values are relative to the layout space origin. Marker colours: first point red, second yellow, projection points on the surface green.
- Result dialog fields: length (shortest distance), dx/dy/dz, first element X/Y/Z and second element X/Y/Z (only for point selections). Option "parallel to mounting surface": values are relative to the surface origin and Z distances are ignored (0); disabled if elements share no surface (then relative to layout space zero point); when off, values refer to the global origin and show Z. Hiding the docked window keeps measuring active for new measurements.
**Acceptance:** Measure two points on a panel with the option on and see Z ignored; switch off and see dz.

### P3D-041 Update main elements and update part placement `[ext]`
**Shall:** Seized Schematic shall synchronise part references and geometry between 3D placements and the rest of the project.
**Details:**
- Update main elements: for selected layout spaces, copies the part references of placements to the main function with identical full device tag. Requirements: a placement with complete device tag on a mounting surface; function definition one of fluid device, fluid connection splicer/line connector, device box, terminal, terminal strip, PLC card, busbar, plug, normal item; a symbol on a page in the same project with identical full tag marked as main function. Confirmation is required.
- Update part placement: required after replacing a part number or when dimensions, macro name, image name or macro content (e.g. a new mounting point) changed. Works for devices, rails and ducts on mounting surfaces and for individually inserted and free mounting panels. Applies to selected nodes and everything below. Graphic adapts to new dimensions if width/height/depth exist or a macro is assigned. Each update asks for confirmation listing full device tag and part number, with a "do not show again" option; failures give a message "updating of part placement not possible".
**Acceptance:** Exchange a part number on a device with a different width and update; the cuboid grows accordingly.

### P3D-042 Exchange parts and exchange mounting surface `[ext]`
**Shall:** Seized Schematic shall replace enclosure parts in place and swap the contents of mounting surfaces.
**Details:**
- Exchange parts (enclosure): select at least one enclosure, choose new part in selection dialog, choose macro variant if the new part has several (e.g. hinge left/right). All properties and equipment move over graphically unchanged; accessories transfer when the new enclosure also provides them; others must be added manually; size differences and line-up gaps must be corrected by the user. Objects that cannot be placed are collected under an "incorrectly placed" level directly below the enclosure, to be placed manually; the level disappears after correct placement (a project compression function removes it if it persists). Errors and untransferred accessories are reported by message; a check run lists placements whose mounting surface is missing in the new enclosure.
- Exchange mounting surface: swaps all items on two mounting surfaces (same item or different parts); target areas may be unpopulated. Requires an isometric viewpoint. Procedure: pick source item (light green), click a surface or item on it (its items medium green), pick target item (light green), click its surface or item (yellow); both are swapped. With preview: after choosing the source (and target), Tab cycles previews over all available mounting surfaces; space ends the selection and applies.
**Acceptance:** Exchange two mounting panels' surfaces using Tab preview and confirm the devices swapped.

### P3D-043 Legend items `[ext]`
**Shall:** Seized Schematic shall allow editing and renumbering of legend items in a layout space.
**Details:**
- Navigator action Edit legend item on a layout space with legend items: dialog table column "legend item" is editable; a Number button opens the numbering dialog to change numbering settings and renumber. Confirm to apply.
- Default sorting of listed objects in the mounting list is by legend item (see P3D-046).
**Acceptance:** Renumber legend items starting at 10 and verify the new values in the dialog.

### P3D-044 3D macros and assemblies `[ext]`
**Shall:** Seized Schematic shall create, store, place and rotate 3D macros and 3D assembly macros.
**Details:**
- Technique: 3D macros are managed in a macro project and a macro navigator; stored as macro files with two extensions (one recommended); assigned to a part (the graphic macro of the part defines its graphics; without a macro the part is a cuboid from height/width/depth). In 3D actions the part's graphical macro is checked first, and used if it contains the "3D mounting layout" representation type; otherwise the schematic macro is used; outline drawings in the graphical macro field take precedence. 2D and 3D data should be kept in separate macro files (name extension convention suggested, e.g. _3D / _2D) so 2D users do not load 3D volume.
- Each macro corresponds to one layout space in a macro project (no macro boxes). A model view of a 3D macro may be placed on a 2D page with a jump back to its layout space via popup.
- Creating: (a) from selected objects of a layout space: frame-select, Save as dialog; (b) from imported STEP/JT: edit, define placement area (define + rotate) so rotated graphics place consistently; optionally unite; save; (c) automatically from a macro project: all or selected layout spaces are stored; (d) directly from STEP/JT files into macros without opening them in a layout space (command assignable to the ribbon).
- Save as dialog: Directory; File name (the dialog presets the last used name, directory and variant when the same macro type is saved again); Representation type (only "3D mounting layout"); Variant (default "Variant A"; up to 26; angle and other variants must be created manually in the layout and saved under the same name with another variant letter; choosing an existing variant asks to confirm overwrite; variants are selectable on insertion); Description (shown in the insert center preview info); Extras > Define handle (dialog hides, click a 3D handle on the objects, dialog returns; handle always projected onto placement area; default is top-left of the first insertion point; the handle can be re-defined repeatedly and is shown by a special symbol in macro preview).
- Placing: from the insert center window/symbol macros folder; macro hangs on the cursor with its handle as an orange cuboid; [A] cycles handles (current red); activation of mounting surfaces/snap points as with devices; click to place; insertion-mode dialog sets numbering options.
- Rotation angle: "Change rotation angle" (ribbon option or shortcut) rotates the macro by a further 90 degrees counter-clockwise; each of the nine default handles plus a user handle can have four angles, hence up to 40 mounting positions; applies also to devices with assigned 3D macros.
- Properties of 3D macro layout spaces: name, description, variant, version, source/reference, set automatically when saved or generated.
- Uniting: see P3D-026.
- Assembly macros (macro project, mechanical assemblies only, no nesting): create from imported solids by assigning each solid a mechanical function definition and a matching item, then Create assembly (an assembly node with items beneath), arrange hierarchy by drag and drop, define placement area and handle for the assembly, store a DT ID on each item, save the macro, create the assembly part with subparts in parts management, assign DT IDs to the assembly positions, and assign the macro to the assembly part. To add items the assembly must first be broken up (node deleted, items kept). Benefits: individual items removable/replaceable after placement without falsifying total weight (computed from all items including supplemental parts); reports and manufacturing data export can output the assembly part only or all subparts (with or without supplemental parts) via "break up assemblies" and "include supplemental parts"; supplemental parts are linked by DT ID and can carry machining/material info; assembly enclosures can be placed as a whole.
- Placeholder objects in 3D macros: like 2D placeholders, but layout space properties are used instead of page properties and are variable-capable; they are not shown as anchor symbols in graphics but as an anchor icon in the navigator tree.
**Acceptance:** Save two variants of a macro under one name, place the macro choosing variant B, rotate it twice and verify the position.

### P3D-045 Part placement (3D) properties `[ext]`
**Shall:** Seized Schematic shall provide a properties tab for 3D part placements.
**Details:**
- Fields: displayed device tag (auto-suggested if automatic numbering is on; can be created/selected through menu or button), full device tag (read-only text with a sub-dialog to edit structure identifiers, e.g. choose another mounting location), designation (used for terminals only), function definition (derived from the item; selectable through function definition dialog), item (mechanics item designation).
- A properties group lists further settings including used drilling pattern, output in mounting list, requires holes, immovably attached, and legend item.
- Further tabs: function templates, connection point pattern (P3D-035).
**Acceptance:** Open properties of a placed rail and change its function definition.

### P3D-046 Mounting list report `[ext]`
**Shall:** Seized Schematic shall generate hierarchical mounting lists from 3D part placements.
**Details:**
- A function-based report evaluating placements with the "output in mounting list" property on (selectable for all 3D objects except mounting surfaces). For each such placement, its own data goes into the header and all devices on the hierarchy level immediately below go into the data area, sorted by legend item by default. Deeper levels (e.g. devices on a panel inside an enclosure) require the property on the intermediate item, which then produces its own list.
- Report type "mounting list" in the report selection; at output a manual selection dialog lists all eligible placements.
- Form: the project's output-to-pages setting for the mounting list form type; placeholder texts selectable from parts data, part placements, part reference data, device data and record, identical for header and data area.
- Filter: the record type property can be a filter criterion, e.g. to include or exclude supplemental parts.
- The navigator filter can use "output in mounting list" to show which devices are earmarked.
**Acceptance:** Enable the property on an enclosure and a panel; two lists result, each with its own header and direct children.

### P3D-047 Export of 3D data (STEP, VRML, IFC, JT) `[later]`
**Shall:** Seized Schematic shall export layout space 3D data to STEP, VRML, IFC and JT using configurable schemes.
**Details:**
- Export formats: STEP writes faceted geometry only (no analytic surfaces/volumes) for use in other CAD systems or later re-import; VRML writes geometry for viewing in browsers and also writes a side file (extension wri) in which items with a part number or device tag are numbered ID000001 ... n; IFC writes enclosure geometry for BIM, always in the largest extension with an open door (graphical), default scheme exports enclosure height/width/depth of the enclosing cuboid including base and protruding parts and full weight, plus freely selectable enclosure properties and contained items' properties; JT writes faceted data, product/manufacturer info and metadata and needs boundary representation data (items without it are excluded with a message, advice to regenerate macros).
- Command dialog fields: Source (read-only; project name or full layout space names), Scheme (with settings button), Output directory (default from user settings; path variables insertable via menu), File name (free for a single space; empty = generated from scheme setting; fixed to scheme rules for multiple spaces; disabled if separate export per enclosure is on), Apply to entire project (extends selection to all spaces; greyed out if the project itself is selected). Existing file prompts for overwrite.
- Multi-selection of layout spaces allowed; one IFC file per layout space; a layout space without an enclosure cannot be exported to IFC.
- Scheme dialog (stored per user, copyable): Scheme, Output directory, Generate file names (consecutive number, from layout space name, from properties including layout space/project properties and separators), Generate subdirectories (IFC: none or from properties, with directory-separator format element), IFC version (all supported; do not change in an existing scheme because mapping tables do not adapt), Degree of detailing slider 1-3 (1: one enclosing cuboid for everything visible from outside; 2: one cuboid per visible component; 3: visible components in detail; file size grows), STEP format version (AP 203; AP 214 CD, DIS, IS), "only external representation of the enclosure" (STEP/JT, default on: everything visible when closed, also applies to free panels; placements with items one level below enclosure or panel), "separate export per enclosure" (STEP/JT, default on: one file per enclosure and per free panel; with name-from-layout-space the enclosure name is appended), "export auxiliary elements" (STEP/JT, default off: routing paths, ranges, wiring cut-outs, restricted cut-out/placing areas, cut-outs excluded), "export routing connections" (STEP), simplified representation group (STEP: terminal strips as block default on; 3D macros/rails/ducts as cuboids default on).
- Not exported to IFC: routing connections, cut-outs, mounting aids, locked areas, routing aids, auxiliary lines, textures.
- IFC scheme creation: pick scheme matching IFC version (a default per version exists; copy or new from default); IFC object tab: table with filter (function definitions, functions or parts; the default filter selects enclosure definition so all enclosures export with graphics, other items only properties) and IFC object; IFC properties tab: IFC object, own property (one per row, from 3D functions or parts), IFC property set, IFC property. Customer-specific property sets can be imported from Excel or CSV with three columns: property set name, property name, unit or value type.
**Acceptance:** Export two layout spaces to IFC with detail level 2; two files result and neither contains cut-outs.

### P3D-048 Import of 3D data (STEP, JT) `[later]`
**Shall:** Seized Schematic shall import STEP and JT geometry into new layout spaces in macro projects.
**Details:**
- Import only in macro projects; only STEP AP 203 and AP 214; JT must contain boundary representation data or import fails with message. Each import creates a new layout space named after the file; function definitions are generated for each object; then rotate, unite, define logic.
- Settings (project-level): function definition auto-assigned (default "part placement, normal item", changeable); degree of detailing slider (five steps between low, medium, high; low speeds import with coarse roundings, high costs time and size); Separate items (if file objects were not organisationally combined as an assembly: ticked = several logic items, unticked = one; for assemblies the setting is ignored and items are always separated; can be reunited via Unite); Correct normal vectors and orientation (inward-pointing normals would render transparent; correction makes surfaces opaque from both sides; works only on closed objects and cannot be combined with Separate items).
- Complex manufacturer models are memory-heavy; advise simplifying.
**Acceptance:** Import a STEP AP214 file with Separate items off and get one logic item.

### P3D-049 Model views: concept and orientations `[ext]`
**Shall:** Seized Schematic shall represent standardized 2D views of a 3D layout on any page type.
**Details:**
- Model views document whole systems, equipped surfaces or single components; they can carry manual or automatic dimensions and texts and serve as production documents. Defined by two corner points; content scaled to fit.
- Orthogonal viewpoints: top, bottom, left, right, front, rear. Isometric: SW, SE, NE, NW (compass relative to model base, Y north, tilted 60 degrees downward).
- Sloping surfaces: viewpoints follow layout space coordinates, so a tilted face is foreshortened and dimensions would not show true lengths. Property "apply viewpoint to mounting surface" aligns the view to the item's mounting surface so it appears orthogonal with true dimensions.
- Cross-references: from a 3D placement or schematic function a cross-reference jump lists model views; "go to graphic" highlights the function's representation; if it is not visible (drilling view) or shading style is used, the whole view is highlighted.
- Copy/paste: sensible only within a project; pasting into another project loses internal links to the layout space (graphics copy only, no update reactions).
**Acceptance:** Insert a front view of a tilted panel with and without the alignment property and compare dimensioned lengths.

### P3D-050 Inserting model views and View tab `[ext]`
**Shall:** Seized Schematic shall insert model views, 2D drilling views and copper unfolds on pages and expose their view settings.
**Details:**
- Insert: Insert ribbon > View; set first corner by click or Enter, open the frame in any direction, end with Enter; dialog tabs View, Display, Format (graphical properties of the border: start point, end point, width, others); OK places it.
- View tab fields:
  - View name: unique, stored in the current language.
  - Description: multilingual free text.
  - Layout space: one per view; default is the first main layout space.
  - Basic items: button opens 3D object selection; for model views and 2D drilling views any hierarchy level (e.g. mounting surface) is allowed, for copper unfolds not; if selected items have no graphics, the nearest superior item with graphics is added.
  - Toggle: opens show/hide dialog for per-object visibility independent of basic items.
  - Viewpoint: 6 orthogonal and 4 isometric (dimensions and texts cannot be inserted in isometric views).
  - Style: wire frame (hidden edges visible; black lines 0.5 mm), hidden lines (default for new views), hidden lines / simplified, shading (bitmap; no dimensioning since no snap points), shading / simplified. The simplified variants force simplified display of terminal strips and 3D macros regardless of layout space setting.
  - Scale setting: automatic (best fit using standard series), fit (any integer-ratio scale, e.g. 1:12), manually defined (then Scale field enabled, format 1:x).
  - Properties group: item labeling scheme (settings dialog); rotation 90/180/270 counter-clockwise (border not rotated; texts rotate with it; right-reading property texts rotate by -90 degrees to stay legible); do not automatically rotate texts from layout space (keeps layout-space property texts aligned, only for texts transferred from layout space); scheme for automatic dimensioning; selection scheme (stored in project; always one active; manual changes via Toggle switch it to "user-defined"); apply viewpoint to mounting surface; frozen; edge width (fixed value e.g. 0.5 mm, scaled while zooming and preserved in PDF); display item edges in black (not for shading styles, texts and dimensions); suppress generation of enclosure legend.
- Frozen: view is locked against updates, even if layout space changes or is deleted; used to document different versions.
**Acceptance:** Insert a hidden-lines view with scale 1:5 rotated 90 degrees; texts rotate unless the do-not-rotate option is set.

### P3D-051 Display tab of a model view `[ext]`
**Shall:** Seized Schematic shall let users configure how item label texts are displayed in a model view.
**Details:**
- Table of property/assignment with hierarchy levels format, value/unit and position, using the same placed-property display settings as the property arrangement elsewhere (font size, alignment, width/height of alignment box). Individually placed property texts can be docked into a single block so they move together and multi-line text does not overlap.
**Acceptance:** Dock two property texts and move them as one block.

### P3D-052 Changing model views (update, center, move contents) `[ext]`
**Shall:** Seized Schematic shall keep model views current and reposition their content.
**Details:**
- When a layout space changed, opening the page shows the notice "model view not up to date". Update (Tools > Reports > Update) with the view selected refreshes: new components appear, removed ones vanish. A frozen view must be unfrozen first.
- Center contents (popup) centers the graphic after frame resizing, moves or updates.
- Move contents (popup): content hangs centered on crosshairs; place by click or input box coordinates; centering can be restored.
**Acceptance:** Delete a device in the layout space, open the page, see the notice, update, and verify the device vanished.

### P3D-053 Managing views per project and numbering `[ext]`
**Shall:** Seized Schematic shall provide project-wide management dialogs for model views, copper unfolds and 2D drilling views, with renumbering.
**Details:**
- Three dialogs (one per report type) opened from the Tools > Reports ribbon: top level report type, second level layout spaces, then views, then pages where placed. Toolbar and popup: Update (synchronise with layout space), Delete (all views below selected node); popup adds Open page (closes the dialog). Property/value table includes Frozen.
- Number views: assigns sequential view names across the whole project irrespective of type or selection; starts at the lowest value and keeps existing order; Start value; Number of digits (minimum digits, zero-padded; 0 disables padding).
**Acceptance:** Delete view 2 of 4, run Number views with start 1, 3 digits: names become 001, 002, 003.

### P3D-054 Automatic generation of view pages `[ext]`
**Shall:** Seized Schematic shall generate pages containing model views, 2D drilling views and copper unfolds from report templates.
**Details:**
- Prepare a view, save it as a page macro, open the model views dialog, Templates tab, create a template, fill in properties, assign the macro, Generate report (toolbar or popup). Also included in the generation of project reports when templates exist; existing views are then updated. Macros are not stored in the project, so a template copied elsewhere requires the macro in the target user's macro directory.
- Template toolbar: Generate report, New (name increments from 1), Delete, Import, Export. Properties: name; start page of report block; filter setting (basic items, one page per match; no match -> none; empty filter -> one view per layout space); sort setting; functions filter (model views only: which functions or subordinate items appear); trade of generated pages; manual view description; automatic view description flag; format for automatic description; manual page description; automatic page description; page sorting (same as the project's output-to-pages setting); macro (window, symbol or page macros).
- Templates hold formatting and selection of basic items only, no geometry.
**Acceptance:** Create a template with a filter matching three panels and generate three pages.

### P3D-055 Enclosure legends of model views `[ext]`
**Shall:** Seized Schematic shall generate enclosure legends from model views rather than from layout spaces.
**Details:**
- A page may hold several model views covering different areas (set by basic items, restricted further by Toggle); a separate legend is produced per view containing the components preselected for it. To get a legend of the full layout space, insert a view with unrestricted basic items.
- A per-view property "suppress generation of enclosure legend" excludes the view from legend creation and from legend labeling output.
**Acceptance:** Page with two views yields two legends; suppressing one leaves one.

### P3D-056 Automatic dimensioning `[ext]`
**Shall:** Seized Schematic shall dimension devices and NC-relevant cut-outs in model views, 2D drilling views and copper unfolds automatically using schemes.
**Details:**
- Scheme selected through the view property; scheme settings are project-specific (also reachable through project settings). Settings do not affect manual dimensions.
- Not possible in non-vertical views of the mounting surface (isometric and side views) and not in the 2D panel layout; for slightly slanted planes the message "automatic dimensioning was not generated; coordinates for a basic item were not found in the model view" appears and the remedy is the apply-viewpoint-to-mounting-surface property.
- Regeneration deletes previous automatic dimensions and recreates them; manual dimensions stay; user edits to automatic dimensions (position, readability) are lost.
- Dimensioning rows: for mounting rails, horizontal rails, busbar systems (supports) and rails, only an incremental dimension from start to end of the item is created; the first measuring point is one of four selectable corners of the enclosing rectangle; the first item in a row is dimensioned (also for terminal strips); after a gap, the next row's first item is dimensioned again. Measuring point choices: item, mounting surface enclosing rectangle, field size enclosing rectangle.
- Scheme dialog tabs: Dimensioning (first measuring point: measuring point at item = item corner points, or applied to mounting surface/field size/enclosing rectangle; dimension line position: horizontal and vertical relative to the topmost item, distance of dimension line in mm from item edge, length of dimension help line at subsequent points) and Items (toolbar New/Delete; table with items to be dimensioned by function definition, dimension up to hierarchy level, measuring point at item).
**Acceptance:** Auto-dimension a panel with three rails: each rail gets one incremental dimension; rerun and verify the manual dimension survived.

### P3D-057 Model view selection, visibility and labeling dialogs `[ext]`
**Shall:** Seized Schematic shall provide dialogs for choosing basic items, toggling visibility, item selection schemes and labeling schemes.
**Details:**
- 3D object selection: tabs Tree and List; filter as in P3D-003; popup: select all and adjust column width (list only), configure representation (shared, see P3D-003). The list shows item designations and names.
- Show/hide 3D objects: not usable for frozen views; filter and quick input; Tree tab with check symbols per device and structural level; List tab with designation, name, part number and legend item and check symbols; popup: select all, adjust column width (list), Toggle (current structure level), Hide all, Show all, configure representation. In the navigator context, the tree popup also has Toggle and "show/hide all devices below the selected level".
- Item selection scheme dialog: scheme drop-down with toolbar and a table of criteria for automatic selection of item types shown in the view.
- Labeling dialog (item labeling scheme): scheme drop-down with toolbar and a table: function definition (selected through the function definition dialog), property arrangement (selected through the property arrangements dialog: format, unit/value, position), "from layout space" (use the property arrangement set in the layout space instead of the one in the view).
**Acceptance:** Hide all devices, show only a rail, and see only that rail in the view; switch the labeling to "from layout space" and see the layout-space arrangement.

### P3D-058 Moving property texts in model views `[ext]`
**Shall:** Seized Schematic shall let users reposition item property texts inside model views and reset them.
**Details:**
- Requires item labeling to be on. Select the view, use Text > Move property text, click the text to reveal its element points (small squares), drag to move. Holding Shift divides the current grid snap by four for fine positioning.
- Reset moved property text (items selected): deletes the moved copies and restores the item's default property texts.
**Acceptance:** Move a label, then reset and see it return to the default position.

### P3D-059 Viewer behaviour and interaction mode (open) `[later]`
**Shall:** Seized Schematic shall allow a layout space to be navigated, measured and inspected without modifying it.
**Details:**
- The source describes only navigation (P3D-008 to P3D-010), measuring (P3D-040), show/hide (P3D-004) and views; no distinct read-only viewer product mode is described. A read-only flag disabling all editing commands while keeping these capabilities is recommended but not specified.
**Acceptance:** In a read-only session, navigation and measuring work while placement commands are disabled.
