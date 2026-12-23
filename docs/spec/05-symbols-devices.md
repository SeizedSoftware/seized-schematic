# Insert Center, Symbols, Devices, Change Protection and DT Syntax Check

## Overview
This area covers how engineering objects get into a schematic and how they are described once there. The insert center is the single palette from which symbols, devices (parts) and macros are searched for, previewed and placed. Symbols supply the graphics and connection points of functions; devices (components identified by a device tag, DT) bundle one or more functions with part data, display properties and cross-references. Change protection and device protection keep selected data from being overwritten by automatic processes, and the DT syntax check validates device tags against configurable rules. Everything here is used by the schematic editor and, for parts and macros, by the 3D layout space.

## Concepts and data model

**Object types of the insert center**

| Object type | Source | Preview content | Insertable on |
|---|---|---|---|
| Symbol | symbol libraries loaded in the project | symbol graphic | schematic pages only |
| Device | part database (system parts) or project parts | part image, else macro graphic, else function-template symbol graphic, else a placeholder "no graphic" icon | schematic pages and layout spaces |
| Window macro / symbol macro | macro collection built from the macro directory | macro graphic (variant A, in the representation type matching the open page) | schematic pages and layout spaces |

Page macros are not part of the insert center; they have their own insertion command.

**Insert-center user data**
- Favorite: a non-project-specific marker on an object; stored with user settings; at most 5000.
- Tag: a free-text keyword (any characters, no multilingual variants); stored with company settings; each tag has name, count of assigned objects, creation date and creator. An object may carry several tags (limit 5000 per object). A tag with no remaining objects ceases to exist.
- Recent list: the last 20 inserted objects (mixed types), newest first, remembering the variant used.
- Scheme: a named configuration of the insert center (see DEV-016).
- Only the first (default) variant shown on a tile can be marked as favorite or tagged.

**Symbol**
| Attribute | Rule |
|---|---|
| Symbol number | unique within its library, internal reference key (used by reports and macros) |
| Symbol name | human identifier, should start with the device identifier letter(s); searchable |
| Symbol description | free text, searchable |
| Function definition | holds the logic; the symbol is only graphics plus connection points and text placeholders |
| Connection point designation | consecutive number on the symbol, unique per connection point; the function definition stores the logic for each number |
| Connection point description | additional text, not unique |
| Variants | up to 8 graphic variants named A to H plus one contact-image variant; all share function and connection point count, differing only in graphics/orientation of connection points |
| Default variant | settable per symbol and per library; the symbol-level value wins |
| Prevent new placement | flag blocking use of the symbol for new placements |
| Preceding sign | per-library short identifier, default suggestion is the library's first letter, duplicates allowed |

Relation symbol/function: a symbol may carry no function (corner, T-node), one function (contact), several functions (motor protection switch, triple fuse) or a part of a function (device connection point, contact hook). A "component" is a symbol placed in a schematic with a function attached.

**Device** (see DEV-030 onward): the logical unit identified by a device tag, consisting of main function, optional auxiliary and further functions, a part assignment and properties. Properties are of two kinds: device-level (identical for all functions) and function-level (per function).

## Requirements

### DEV-001 Insert center panel and availability `[core]`
**Shall:** Seized Schematic shall provide an insert center panel in the graphical editor from which symbols, devices and window/symbol macros are chosen and placed.
**Details:**
- Available only while a project page is open in the graphical editor or a layout space is open; not available in the plot frame, form or symbol editors. A project must be open.
- Displayed as a flyout attached to the right edge of the editor with a vertical tab labelled for it. Hovering the tab or pressing the Insert key shows it. A pin toggle in the title bar keeps it permanently visible; unpinned it collapses back to the tab.
- Pinned state and size are remembered between sessions (dialog memory).
- The start view shows quick-access folders (Recent, Tags, Favorites) and the object-type folders (Symbols, Devices, Window macros / symbol macros). Below object-type folders the hierarchy mirrors symbol libraries, part tree (system parts or project parts), or macro directories.
- On a schematic page symbols, devices and macros can be inserted; in a layout space only devices and macros (no symbols offered).
- If the project settings define a company standard and/or standard filter for macros and devices, the active standard(s) are shown in the panel title.
- If the part selection is restricted (parts pre-filtering or pre-selection), an indicator icon with tooltip is shown.
- The tree layout configured for the parts management also determines the folder layout under Devices.
- A scheme chosen in the panel can limit the visible object types and configure search (DEV-016).
**UI:** Scheme drop-down with a button opening the customization dialog, Find field with scope buttons, breadcrumb trail, tile preview, information table.
**Acceptance:** Open a schematic page: panel shows Symbols/Devices/Macros; open a layout space: no Symbols folder; open the symbol editor: panel is unavailable.

### DEV-002 Folder navigation, breadcrumb and tile preview `[core]`
**Shall:** Seized Schematic shall let the user browse folders by mouse or breadcrumb and show objects as preview tiles.
**Details:**
- Breadcrumb controls: a menu to jump to a sibling, parent or child folder; a Home control returning to the start view; a one-level-up control; an overflow control when the path no longer fits (widening the panel reveals the full path).
- Selecting a folder holding objects shows its tiles; a folder higher in the hierarchy shows the tiles of all folders beneath it.
- Each tile shows: the preview graphic, an identifier (symbol name, part number, or macro name; long part numbers wrap to two lines), a favorite star (filled or empty), a tag icon (filled when tagged), a variant-count badge when more than one variant exists, and when variants are expanded a letter A to H naming each variant.
- Symbol tile default variant: the symbol's own default variant if set, otherwise the library default.
- Device tile content precedence: part image file, then macro graphic, then symbol of the function template; if none exist a placeholder icon is shown. On schematic pages the macro/graphic macro/function template of variant A is preferred; in layout spaces the graphic macro or macro of variant A is preferred. For function-template-only devices the symbol is drawn with property values (displayed DT, connection point designations ...); for devices with a macro the preview shows the schematic section that would hang on the cursor.
- Macro tile: graphic of variant A in the representation type that fits the open page type, if available.
- Search results show only the default variant per tile.
**Acceptance:** Navigate Home > Symbols > library > subfolder; tiles appear; Home returns to start view.

### DEV-003 Keyboard navigation in the insert center `[core]`
**Shall:** Seized Schematic shall support full keyboard navigation of folders and tiles.
**Details:**
- Folder tree: Left moves to the next lower level, Right to the next higher level, Up/Down to the neighbouring folder on the same level, Enter descends one level.
- Preview tiles: arrow keys move to the adjacent tile in that direction and select it; Page Up / Page Down jump to the next / last tile in the visible area; Ctrl+Home / Ctrl+End select first / last tile in the folder.
- On a selected tile: F toggles favorite, T opens tag assignment, V shows variants of the object.
- Enter on a selected tile starts insertion.
**Acceptance:** With a tile selected press F; star becomes filled and object appears in Favorites.

### DEV-004 Information table below the preview `[core]`
**Shall:** Seized Schematic shall show a configurable property table for the tiles in the current folder.
**Details:**
- Columns depend on the object type (symbol, part, macro properties); the column set is configurable via a "Configure representation" context action, shared with the tag-management tables.
- Selecting a tile highlights its row and vice versa. Double-clicking a column header sorts ascending/descending, and the tile order follows the table order.
- Double-clicking a cell inserts the object.
- In the Favorites folder holding several object types, the table is split into one tab per type (Symbols, Devices, Window macros / symbol macros).
- Device-only context actions: Open hyperlink (opens an external document or image referenced by the part), and Assign (attach the selected part to a chosen function in the schematic).
- The generic table context menu items (sort, filter, copy etc.) apply as in other tables.
**Acceptance:** Double-click the header of the part-number column: rows and tiles reorder.

### DEV-005 Recent folder `[core]`
**Shall:** Seized Schematic shall keep a Recent folder of the most recently inserted objects.
**Details:**
- Maximum 20 entries across all object types; the newest is always first; re-inserting moves an entry to the front.
- The variant used last is remembered and displayed on the tile.
- Hidden when its object type is hidden by the active scheme.
**Acceptance:** Insert 21 distinct objects; Recent lists the latest 20 in reverse insertion order.

### DEV-006 Favorites `[core]`
**Shall:** Seized Schematic shall allow objects to be marked as non-project-specific favorites.
**Details:**
- Toggle by clicking the star on a tile or pressing F; works from any folder including Recent.
- Favorites live in a Favorites folder; maximum 5000.
- Only the first displayed variant can be a favorite; to use another variant, drag the favorite into the editor and cycle variants while placing (Tab or Ctrl+mouse wheel).
- Removing: click the filled star in the Favorites folder; the tile disappears.
- Stored in user settings; carried by user-settings export/import.
**Acceptance:** Mark a symbol, restart, open a different project: it is still in Favorites.

### DEV-007 Assigning tags in the insert center `[core]`
**Shall:** Seized Schematic shall let users attach keyword tags to objects and browse objects by tag.
**Details:**
- Tag icon on a tile or key T opens an "Assign tags" dialog for that object: a New tag field, an assigned-tags list with delete buttons, OK/Cancel, and a button opening the tag management. Clicking in the New tag field lists existing tags not yet assigned to the object; typing an initial prefix filters the list case-insensitively; a click picks one.
- Tags are arbitrary strings with special characters allowed; no per-language variants; one object can have many tags and many objects share a tag.
- Tags folder: one subfolder per tag with an object count. When an object has several tags, the sibling tag folders are listed above its tiles.
- Removing: in a tag folder, open the tag dialog on a tile, select the tag, delete, OK; the tile leaves the folder, count decreases, and a tag whose count reaches zero is removed.
- Tags stored in company settings. Changes made in the tag management and in the insert center are synchronized both ways.
- Search term `t:<tag>` finds objects by tag (see DEV-010).
**Acceptance:** Tag a motor symbol "Motor"; Home > Tags shows folder "Motor (1)" with the symbol; search `t:Motor` finds it.

### DEV-008 Tag management `[core]`
**Shall:** Seized Schematic shall provide a tag management dialog to maintain tags and their object assignments centrally.
**Details:**
- Opened from the master-data ribbon or from the Assign tags dialog (then the last assigned tag is preselected and the tab of that object type shown).
- Left: Tags list with columns name, assigned-object count, creation date, creator. A Find field above filters tag names: case-insensitive, supports `*`, `?` and `|` (OR) only; no AND/NOT; clear button restores the list.
- Toolbar: New, Delete (with confirmation, multi-select; removes assignments only), Copy (new name; copies all assignments), Edit/Rename, Import, Export (XML including assignments, date and creator; importing overwrites existing tags and their assignments).
- Context action Merge tags (two or more selected): dialog proposes the first selected tag's name, user may type another name or choose one of the selected; all assignments move to the result and the others are deleted.
- Right side tabs Symbols / Devices / Window macros / symbol macros, each with the count in the header, listing objects assigned to the selected tag(s) (multi-select allowed). New adds assignments through the symbol selection, the part selection or a file selection dialog respectively (multi-select); Delete removes selected assignments. Dragging selected rows onto another tag also assigns them. Symbol assignment requires an open project; macros can only come from the current macro directory, require the macro collection to exist, and are added to the collection if missing.
- A graphical preview shows the symbol, part or macro of the selected cell (macro preview needs an open project).
**Acceptance:** Select tags A and B, Merge into "A": one tag "A" remains containing the union of objects.

### DEV-009 Inserting objects from the insert center `[core]`
**Shall:** Seized Schematic shall insert a chosen object into the page or layout space by dragging a tile (or equivalents) and allow repeated placement.
**Details:**
- Methods: drag a tile into the editor; double-click then move; select and press Enter; double-click a table cell.
- Variants: click the variant badge to expand all variants as tiles and drag the wanted one, or drag the default and switch variant while it hangs on the cursor (Tab, or Ctrl plus mouse wheel).
- After the click that places it, the object-appropriate dialog appears (properties dialog, Insert device dialog, insertion mode dialog or follow-up dialog); after OK the object remains on the cursor for repeated placement until cancelled (context action Cancel or Esc).
- A macro inserted from a page whose representation type matches one stored in the macro is inserted in that representation type.
- Window/symbol macros require an existing macro collection. Objects are filtered by the open page type or layout space.
**Acceptance:** Drag a symbol tile onto a page, click, confirm properties: symbol is placed and a second one hangs on the cursor until Esc.

### DEV-010 Search semantics for insert center and parts management `[core]`
**Shall:** Seized Schematic shall support one search syntax across the insert center and the parts management.
**Details:**
- Operators: blank = AND, `|` = OR, `-`/negation prefix = NOT (negated search), `*` any number of characters, `?` one character, quotation marks for an exact phrase. Case-insensitive.
- Behavior depends on the parts database type. Local file-based part databases: search in the current dialog language only; a term matches anywhere in a word ("Bus" also finds "Interbus"). Server (SQL) part databases: search is executed on the server, all languages are searched, matches only at word start; the server may offer full-text or direct search (direct search speed scales with server CPU cores); wildcards must not be used with the full-text mode.
- Default searched properties: symbols - symbol name, symbol description, function definition, function definition description; devices - part number, type number, order number, part designations 1-3, manufacturer, supplier, description, technical characteristics, attributes, ERP/PDM number 1, manufacturer name, supplier name; macros - macro file name, macro description.
- Different or reordered properties can be configured through a scheme (DEV-016); when restriction is off all properties of the type are searched.
- The tag prefix `t:<tag name>` restricts to objects with that tag.
**Acceptance:** In a local database search `Bus`: finds "Interbus"; in a server database it does not.

### DEV-011 Searching in the insert center `[core]`
**Shall:** Seized Schematic shall provide a Find field with scope selection and a persistent result view.
**Details:**
- Scope buttons: all types including external catalog portal (default when signed in), all types excluding the portal, symbols only, devices only, devices plus portal, macros only.
- Confirm with Enter. Breadcrumb becomes Home > Search results; results are grouped in collapsible folders per object type, each with a hit count; with a single-type scope the folder opens directly. Tiles can be dragged into the editor immediately; only default variants are displayed.
- Returning to Home keeps the search term and a Search results folder; clearing the term (clear button next to it) deletes results and the folder.
- Visibility of types (DEV-016) does not restrict search results; only the scope buttons do. Page-type filters of the scheme do reduce results (a result valid on a multi-line page may vanish on a fluid page).
- Quick keys: Insert opens the panel with focus in Find and, after the search, opens the Symbols result; Alt+Insert for Devices; M or Ctrl+Insert for macros; Esc clears and leaves the field.
**Acceptance:** Search "relay" with scope devices: only the Devices result folder opens.

### DEV-012 External parts catalog portal in the insert center `[later]`
**Shall:** Seized Schematic shall optionally extend device searches to an online parts catalog portal.
**Details:**
- Only when the user is signed in to the cloud account. A portal icon appears on the home view; clicking opens a separate portal window (titled to show it belongs to the insert center) independent of any portal window opened from the ribbon. The icon has no context menu and no info-area properties.
- Searches with a portal-including scope also query the portal with the raw search text; operators, wildcards and configured properties are ignored there. Portal hit counts appear in the results; a part found only in the portal is shown there, opening the window if needed, where parts can be downloaded.
- Hidden when parts pre-filtering is active, and hideable via the scheme setting (then portal matches are not shown either).
**Acceptance:** With pre-filtering on, the portal icon is absent.

### DEV-013 Macro collection `[core]`
**Shall:** Seized Schematic shall maintain a macro collection (index/cache) of window and symbol macros that feeds the insert center.
**Details:**
- Generated automatically when a page or layout space is opened with the insert center and no collection exists in the current macro directory, and when the user's macro directory is switched to one without a collection.
- Updated automatically on: macro creation, macro generation from macro projects, from DXF/DWG or from 3D files, and macro import (for example from the portal). Manual update command in the master data ribbon (macro group); a status-bar message announces the update. A warning icon in the status bar signals that an update is needed.
- Setting (user, management, macro collection): "Automatically check macro directory for changes", default on. When off, external changes (other users, file system) are not detected; macros created inside the application still update the collection. Recommended for network directories.
- Setting: Database directory - an optional local location for the collection that differs from the macro directory, to speed up searches on shared network macro directories.
- Specifications table (rows with a Directory column): macro directories to include; entries can be chosen via a folder dialog, typed, or built with a path variable chooser; only the default macro root directory or folders below it are allowed. Included directories appear as folders in the insert center.
- Exceptions table: directories to exclude (for example macros that are machine-generated and not meant for manual placement); only folders below the macro root; they do not show in the insert center. A macro in both lists is excluded.
- When project settings restrict by company standard / standard and these change, a message appears and, after confirmation, the collection is updated.
- Recommended setup order: install add-ons, update master data, open a page.
**Acceptance:** Exclude a subfolder in Exceptions; its macros no longer appear in the Window macros folder.

### DEV-014 Insert center auto-refresh `[core]`
**Shall:** Seized Schematic shall refresh the insert center automatically when its sources change.
**Details:**
- Triggers: symbol libraries added or removed; macro collection generated, updated or deleted; parts data changed in the parts database; favorites or tags imported.
- A pending macro collection update is shown by status-bar icon plus a warning entry; opening the system message dialog and closing it clears the icon.
**Acceptance:** Add a symbol library in settings: new library folder appears without restart.

### DEV-015 Import and export of favorites and tags `[core]`
**Shall:** Seized Schematic shall exchange favorites and tags between workstations as XML.
**Details:**
- Favorites via user settings export/import, tags via company settings export/import: choose the corresponding scope, and in the "other settings areas" list tick Insert center favorites or Insert center tags; pick source or target directory; the data is a single XML file.
- Tags can also be exchanged inside the tag management (DEV-008).
- After import the insert center refreshes.
**Acceptance:** Export tags, import on a second profile: identical tag folders and counts appear.

### DEV-016 Insert center schemes and customization `[core]`
**Shall:** Seized Schematic shall let users define named schemes controlling visible object types, search properties and page-type filters.
**Details:**
- Dialog with a scheme drop-down plus toolbar (create, edit, delete, copy, export, import, manage). Three tabs: Symbols, Devices, Window macros / symbol macros.
- Per tab: a show-this-type checkbox (symbols, devices, macros). Unchecked hides the type in all folders including Favorites, Tags, Recent and disables the other settings of the tab; it has no influence on search results.
- Restrict properties checkbox with a button opening a "Configure search" dialog: choose which properties and in which order are searched; unchecked means all properties.
- Page-type filter table (symbols, parts, macros): rows are page types (multi-line schematic, single-line schematic, fluid power schematic, P&I and so on); Filter column opens a filter dialog to define criteria such as symbol library, macro representation type, tags (property Tags for symbols and devices, macro tags for macros), or "macro is referenced by a part" (hides macros already reachable as devices). A filter cell can be copied to another page type.
- Devices tab: checkbox to display the portal node.
**UI:** as above; dialog reachable from the scheme drop-down.
**Acceptance:** Filter symbols to a P&I library on P&I pages: the multi-line search hit for XF2 disappears when a P&I page is opened.

### DEV-017 Symbol libraries and managing symbols `[core]`
**Shall:** Seized Schematic shall store symbols in symbol libraries that are loaded into projects and edited in a dedicated symbol editor.
**Details:**
- A library holds an unlimited number of symbols; editing a symbol opens and saves only that symbol, not the entire library, to limit multi-user conflicts.
- Libraries are loaded into projects through project settings; shared use means function definitions (logic) are uniform across projects.
- Standard libraries cover: general plant electrical, mounting panel drawings, measurement and control, single-line, hydraulics, pneumatics, electronics, process diagrams. Special-symbol libraries (device boxes, PLC boxes, structure boxes, shields etc.) are read-only to users; opening one shows a message and aborts. New projects automatically receive these libraries.
- Symbols are edited only in the symbol editor; the graphical editor only consumes them through the insert center and symbol selection.
- Workflow: load the library into the project, select via insert center, place (autoconnect), then fill the properties dialog (DT, function text ...).
**Acceptance:** Attempt to open a locked special library: message shown, nothing opens.

### DEV-018 Symbol identification properties `[core]`
**Shall:** Seized Schematic shall identify symbols by number and name and describe their connection points.
**Details:**
- See data model: symbol number is unique per library, internal and the stored reference; name begins with the device identifier and is searchable; connection point designation is the consecutive numbering giving each point identity (a change-over contact's points are 1, 2, 3 and the function definition assigns logic per number, the standard symbol defines which one is the root); connection point description is descriptive only and may repeat.
- A symbol contains: graphic, connection points, and text placeholders with formatting and position for device tag, connection point designations/descriptions, cross-references and other properties.
**Acceptance:** Two symbols in one library cannot share a number; two connection points may share a description.

### DEV-019 Symbol macros `[core]`
**Shall:** Seized Schematic shall create and place symbol macros that resolve their symbols across libraries.
**Details:**
- Symbol macros are a macro kind with their own file suffix, created from selected components on a page via the macro creation command.
- Stored data per symbol: list of source libraries, the library's row position in the source project's library list, symbol number, variant number.
- On insertion each symbol's library reference is remapped using the library position in the target project's list. If the target project lacks the library, the setting at the same position in the settings is used. If no library is there, or the symbol/variant number is absent, a red X replaces the symbol and a message lists the library names and positions used at creation.
**Acceptance:** Insert a symbol macro into a project missing its library: red X plus message.

### DEV-020 Exchange symbol libraries in a project `[core]`
**Shall:** Seized Schematic shall replace a project's symbol library with another one when they are compatible.
**Details:**
- Done in the project settings for symbol libraries by choosing a replacement library for an entry (select-library dialog). A message is shown if the library cannot be removed.
- Compatibility: every symbol and variant used in the project must exist in both libraries at the same symbol number. The two libraries are compared; differences that prevent exchange produce a message. If compatible, the user confirms and the project copy is replaced.
**Acceptance:** Exchange with a library missing a used symbol number: refused with message.

### DEV-021 Update symbols from changed libraries `[core]`
**Shall:** Seized Schematic shall update a project's symbol libraries from modified system master data.
**Details:**
- In the project/master-data synchronization dialog, select changed libraries in the system master data side (multi-select) and copy toward the project. Libraries are compared and a result message shown; on confirm the project's libraries are overwritten.
- Only graphics are replaced; the function (logic) is unchanged.
**Acceptance:** Edit a library externally, synchronize: placed symbols show new graphics, functions unchanged.

### DEV-022 Placing symbols and autoconnection `[core]`
**Shall:** Seized Schematic shall place symbols with live autoconnect preview and optional multiple connection.
**Details:**
- A chosen symbol can be placed repeatedly; only one symbol type per placement operation.
- While moving, preview lines show possible automatic connections to symbols or connection elements above/below. A guide line from the first placed symbol to the cursor helps align a row of symbols.
- Placement is refused with an error and cancelled when the insertion point and connection points with the same direction would coincide. Exception: symbols that intentionally have opposing connection points on one spot (T-connector type).
- After the click, the properties dialog appears for device-specific data. Tip: connection point designations can be typed one per line in the first tab to define the assignment sequence.
- Multi-connect: place over a connection element, hold the mouse button and drag left/right; previews show every position where a connection to the symbols above/below exists; on release all symbols are placed and connected without the properties dialog, taking values from defaults and the current numbering mode.
**Acceptance:** Press-drag across three vertical stacks: three symbols placed, no dialog, connected.

### DEV-023 Prevent new placement of a symbol `[core]`
**Shall:** Seized Schematic shall let a symbol be locked against new placement while it is being edited.
**Details:**
- Set via the "Prevent new placement" property of the symbol in the library properties (property may need to be added to the property table). Takes effect after the symbol is closed and the master-data synchronization is confirmed.
- A locked symbol cannot be chosen in the insert center or the symbol selection dialog (neither for placing nor for exchange) and cannot be inserted by other users; it remains editable in the symbol editor; symbols already in projects keep working.
- The owner clears the flag afterwards.
**Acceptance:** Locked symbol is absent from the insert center and the exchange dialog.

### DEV-024 Exchanging symbols and components `[core]`
**Shall:** Seized Schematic shall swap the symbol of a placed component, optionally keeping or replacing its function.
**Details:**
- Swap symbol: only graphics change, function definition remains. Swap component: the function is replaced too. Both use the symbol selection dialog opened from the Number / name field on the symbol/function data tab.
- Only symbols with the same or fewer connection points than the current one are offered; for function definitions with a variable connection point count all symbols are offered.
- Check boxes: only symbols of the same function category; only exchange symbol (then offers only symbols that do not have more connection points than the current function definition, function retained).
**Acceptance:** A 4-point contact can be swapped to a 2-point symbol but never to a 6-point one.

### DEV-025 Selecting symbol variants `[core]`
**Shall:** Seized Schematic shall let users choose the variant of a symbol while placing it.
**Details:**
- Up to 8 variants A to H plus a contact-image variant; same function, same number of connection points.
- Starting variant is the symbol/library default variant. While the symbol hangs on the cursor Ctrl plus mouse movement cycles through variants and Tab rotates the connection direction counter-clockwise.
- Repeated insertion continues until cancelled.
**Acceptance:** Press Tab while placing: orientation turns 90 degrees counter-clockwise.

### DEV-026 Symbol selection dialog `[core]`
**Shall:** Seized Schematic shall provide a symbol selection dialog for opening, exchanging, and master-data operations.
**Details:**
- Called from: symbol editor open commands, symbol/function data tab (single selection), master-data operations such as copy/delete/export, and the part management when assigning a symbol to a function template. Symbol editor allows multi-select; graphical editor and part management only one.
- Filter drop-down with saved filters, "not activated" entry, a button to manage filters; context items Deactivate / Activate last filter for quick toggling.
- Tree with two modes via context menu: library-oriented (libraries at top, function definitions below) and function-oriented (function categories such as coils and contacts, signal devices). Selection shows description in an info area and status bar.
- List view: configurable and sortable columns (click header, direction icon); optional first column "name with preceding sign" showing library preceding sign plus name (example prefix and name); direct-entry field jumps to the first match in the first column as each character is typed.
- Settings shortcut opens the symbol-libraries settings: tick libraries to show, add/remove libraries, set preceding sign.
- Preview: single symbol shows all variants; several selected show only one variant each. Variant drop-down enabled only for multi-selection (includes "Default variant"). Also shown in the graphical preview window if open.
- Only when opened from the symbol/function data tab: checkboxes display only symbols suitable for the function's representation type, only same function category, only exchange symbol.
**Acceptance:** Type "M" in direct entry: first symbol whose first column starts with M is selected.

### DEV-030 Device classes and general-device behavior `[core]`
**Shall:** Seized Schematic shall distinguish general devices from special devices and give general devices a common behavior set.
**Details:**
- General devices: motors, fuses, valves, contacts and so on. Special devices: terminals, cables, PLC connection points, device boxes and similar, with their own editing and report options (specified in other areas).
- General devices are placed through symbol selection; receive a proposed DT that can be changed any time; can be labelled with individually formattable text; produce automatic connections; appear in reports; may have the logic of their function altered (for example to change cross-reference display); have cross-references detected and shown automatically; may receive device protection on functions, connections and devices (relevant especially to assigned parts).
- Placing a component creates a new device and attaches the function definition (for example "switch"); some connection-point logic properties can be overridden at function level.
**Acceptance:** Place a contact symbol: a device with proposed DT and cross-reference capability exists.

### DEV-031 Device and function properties, identifying vs descriptive `[core]`
**Shall:** Seized Schematic shall model per-function properties split into identifying and descriptive groups.
**Details:**
- Identifying: device tag, connection point designation, function definition, representation type.
- Descriptive (editable in the properties dialog): technical characteristics, function text, engraving text, mounting site (descriptive), supplementary fields, remark, manual cross-reference.
- The properties dialog groups every property of the selected devices under thematic tabs. Any property can be placed as text, including multi-line; placed properties can be docked into one block so moving moves the block and prevents overlap.
- Position, order and display attributes (layers etc.) of the placed properties are preset in the symbol; the Display tab overrides them (DEV-040, DEV-053).
**Acceptance:** Edit the remark of one function: the identifying properties are unaffected.

### DEV-032 Structure of the device tag `[core]`
**Shall:** Seized Schematic shall represent a device tag as a hierarchy of structure identifiers plus a device identifier block.
**Details:**
- Levels (outer to inner): user-defined free hierarchy; functional assignment (prefix ==); function designation (=); installation site (++); location designation (+); DT (-) consisting of prefix digits, identifier letters, counter, separator and subcounter. Example: `=AP+ST1-M1` is motor M1 at location ST1 under function AP.
- The project property "page structure" decides which identifiers uniquely identify a device (for example function+location, or functional assignment+installation site). The Full DT dialog decides display form (prefix digits, subcounter ...) independent of the project structure.
- Per-device-type defaults (including separator characters, giving forms like `=A1.A1` or `=A1=A1`) are set in the project structure settings.
- Project settings exist for DT case/preceding-sign handling (DEV-059) and for the DT syntax check (DEV-068).
**Acceptance:** A device on a page with function AP and location ST1 shows full DT `=AP+ST1-M1` while the schematic shows `-M1`.

### DEV-033 DT adoption (inheriting a displayed DT) `[core]`
**Shall:** Seized Schematic shall let a function without its own displayed DT adopt it from a neighbouring function in a search direction.
**Details:**
- Benefits: easier reading, renaming by graphical operations (delete, move, copy, macro insert), composing devices from several symbols.
- Search proceeds to the next function in the search direction; the criterion is insertion-point alignment: for column-wise adoption, same Y height; for line-wise adoption, same X position. If the found function itself shows no DT and has a search direction, search continues from it until a DT is found. If none is found, or the function cannot adopt, an empty DT is entered and a warning issued.
- Search direction is a property of the function: "according to plot frame orientation", "alternative to plot frame orientation" or "only from boxes" (take DT only from the surrounding device box or PLC box; no box = nothing adopted). The "only from boxes" behavior can also be set for a whole page via the plot frame property.
- Direction table (reporting direction of plot frame decides): IEC/vertical: left, alternative up. NFPA/horizontal: up, alternative left. GOST (plot-frame property for GOST-conform search direction on): vertical: right, alternative down; horizontal: down, alternative right.
- Adoption also works from graphical and external functions.
- Moving a component with Shift held keeps its original full DT and the full DTs of affected components on the page; their displayed DTs may change; function relationships of a device remain. Plug designation and channel designation are adapted so their automatic variants stay unchanged (normal moves leave plug/channel designation unchanged).
- Prevent adoption globally by switching off online numbering, per page by the plot-frame option, per function by choosing "only from boxes". Requires online numbering of devices and macros on insertion to be active to set the direction.
**Acceptance:** In an IEC project a contact without DT to the right of a coil row adopts the coil's DT; with Shift-move the contact keeps its old full DT.

### DEV-034 Specifics of DT adoption by function kind `[core]`
**Shall:** Seized Schematic shall apply adoption rules by function kind and box context.
**Details:**
- General function, terminal, pin, device box and device connection point may all adopt from each other kinds (general, terminal, pin, box, device connection point); cable definitions/shields neither adopt from nor give to these.
- Ignored for DT adoption and connection point designation adoption: structure boxes, terminal strip definitions, plug definitions, cable connections, connection definition points, interruption points, connection symbols (corners, T-nodes ...).
- Device box: contained functions adopt from the box, not from outside; outside functions can adopt from inside ones. Terminals and pins can adopt from boxes and from symbols within boxes. A symbol without DT inside a box adopts from the item lying in the search direction, else from the box. Two boxes at the same height: symbols of the second are not connected to symbols of the first.
- Structure box: same containment rule.
- PLC connection points: the search direction also governs adoption of the pin designation. On overview pages the search always goes upward regardless of plot frame; leftward can be forced on the connection point.
**Acceptance:** Symbol in a device box with no neighbour at its height shows the box's DT.

### DEV-035 Setting the DT adoption search direction `[core]`
**Shall:** Seized Schematic shall allow the search direction to be edited per function.
**Details:**
- In the function tab's properties table set "DT adoption: search direction" to one of the three values; semantic per standard: standard direction is left (IEC), above (NFPA), right (GOST); alternative is above (IEC), left (NFPA), below (GOST).
**Acceptance:** Set alternative on an IEC function: DT comes from above.

### DEV-036 Adoption of connection point designations `[core]`
**Shall:** Seized Schematic shall assign and propagate connection point designations to components along the adoption chain.
**Details:**
- Sources, in order of relevance: default from the function definition (list of allowed designation sets; first entry is preset; user may pick or overwrite; Ctrl+Enter inserts a separator in the editor); designations from a previously defined device with the same part; designations in the schematic are overwritten by device/part selection unless the "connection point designation" option of the device-selection settings is on; adoption from the function in the search direction when the project compatibility option "adopt connection point designation" is on (online numbering required).
- Chain entry: in the first component's field one can enter designations for itself and all following components that adopt its DT (to the right or below). Only surplus designations influence followers. The field lists current designations first, then offered combinations covering followers; empty slots are displayed as separators so the expected count is visible.
- Worked example: three power contacts with sets "1;2", "3;4", "5;6". The first contact offers the sets 1;2, 3;4, 5;6 and the combined set of all six; picking the combined set hands 3;4 and 5;6 to the followers, and the second contact then offers 3;4, 5;6 and the combined 3;4;5;6.
- Entry behaviors for the first contact: full six values: all three updated; "1;2": only first; "1;2;3;4": first two; "1;2;;;;;": first set 1;2 and the others cleared; empty: first cleared, others untouched; "1": first point 1, second cleared, others untouched; ";2": first cleared, second 2; ";": first cleared; extra values beyond the total (1..6 then A..D) update all three and the surplus is dropped.
- Not available for cables, cable connections, device boxes, terminals, pins.
- The followers must have empty displayed DT.
**Acceptance:** Enter 1;2;3;4;5;6 at the first of three contacts: contacts show 1;2 / 3;4 / 5;6.

### DEV-037 Graphical and external components and connections `[core]`
**Shall:** Seized Schematic shall support graphical and external representation types that exclude objects from logic and reporting.
**Details:**
- Any placed function can be switched to graphical or external; it then does not appear in message management, reports, cross-references or assigned item data (but still counts as a target). Switching back to a functional representation restores reporting.
- They are absent from the device navigator and cannot have only their placement removed.
- Graphical component creation: place on a graphics page, or switch a logical-page function to Graphical (identical behavior). External component: switch representation to External. Each is drawn in its own color from user 2D display settings.
- Connections can be graphical or external, configured either at the connection definition point or directly at the connection. With the default "not defined" type (or no definition point) the connection follows its targets: any graphical target makes it graphical; else any external target makes it external; only logical targets give a logical (single-line or multi-line) connection. A definition point with single-line/multi-line type between two graphical targets creates a logical connection visible in the connection navigator.
- Non-placed connections are always logical. Placed connection types: not defined (auto, default), multi-line, single-line, P&I diagram, function overview (fluid), external, graphic.
- Potentials and PLC target tracking continue through graphical connections. Graphic and external connections receive no connection numbers.
**Acceptance:** A wire between a graphical and an external target is graphical.

### DEV-038 Behavior of graphical and external objects `[core]`
**Shall:** Seized Schematic shall exclude graphical/external objects from navigators, cross-references, checks and reports as specified.
**Details:**
- For functions, connections and cables of these types: not in navigators; placement cannot be removed separately; no cross-references (neither with logical objects nor each other); excluded from check runs, automatic cable generation and connection numbering.
- Reports: targets are evaluated only via logical and external connections; a target behind a graphical connection is not reported, behind an external connection it is not evaluated and reported. External connections appear in terminal plans but not connection lists. Direct evaluation: such functions, connections, cables and their parts are not output (except as targets).
- DT adoption and connection-point-designation adoption work on them as on logical ones (designation adoption is described for graphical components).
- Structure identifiers existing only on graphical functions are not visible in structure identifier management nor stored in its database; if a logical component adopts the DT of one, the identifiers are added. Changing identifiers in the management also changes them on graphical/external components.
**Acceptance:** A part on a graphical component is missing from the parts list.

### DEV-039 Editing device properties dialog `[core]`
**Shall:** Seized Schematic shall provide a properties dialog for functions/devices with a configurable properties table.
**Details:**
- One tab per function category (named after the function definition's category, such as motor, NO contact, safety fuse); key fields on top (displayed or full DT, connection point designations, function text ...) and a properties table below.
- Opening: context action Properties (multi-select allowed), double-click on a component, or double-click a function in a navigator.
- Table context action "Paste properties / values": inserts copied properties and values; existing properties only receive values, missing ones are added to the table.
- Configure action opens a configure-properties dialog listing shown properties by category (predefined categories such as data, settings; or user-defined). New adds from a property selection dialog; arrow buttons order them. Configuration is stored per user and applies to all functions of the same type (general devices, terminals, PLC connection points ...) and analogously for other object kinds.
- Properties that can be edited by hand and currently hold a value cannot be removed from the table; they are forced in and sorted to the end. A user-defined configuration is a saved scheme showing only its own properties (filled editable ones then excluded). Predefined configurations travel through user-settings export/import ("property configuration" area); user-defined ones are exported via the scheme export button.
**Acceptance:** Add a property in the configure dialog: it shows on all functions of that type.

### DEV-040 Property arrangements `[core]`
**Shall:** Seized Schematic shall store reusable arrangements describing which properties are placed and how they are displayed.
**Details:**
- An arrangement covers: placed property texts and display settings, connection point placements, and contact-image settings. Predefined arrangements are stored on the symbol; "Default setting" always exists; user-defined ones are project-specific and bound to the symbol variant they were created for (so only offered for functions with that variant). For 3D part placements the binding is to the function definition.
- Creation at a component or 3D placement (Display tab, choose "User defined", edit, save with a name or overwrite an existing name, optional "Use as default" making it the default for that variant/function definition when inserted); or in the configuration dialog (DEV-041).
- Editing list: new/delete properties; cut/copy properties with their display settings to another component and paste below a selected one (unusable properties are ignored; target becomes "user defined"). An edit button replaces a property by another (for example displayed DT by full DT). Defaults for new fields come from the "Default setting".
- Export/import of a variant's arrangements between projects (extension for the file: arrangement container). Overwriting an arrangement, also on import, updates all functions using it.
- Reset: command (ribbon text group, move drop-down, reset property arrangement) on selected functions or 3D placements, or choosing "Default setting" in the dropdown; returns to the default or to the arrangement flagged default.
- Copy/paste/macro insert across projects: if the same-named arrangement is identical or missing, its name is kept; if a differing one exists, the project option "apply property arrangements from the project" settles which one wins.
- Alternative assignment: a Property arrangement column in function tables; a format element in external-editing schemes; the property arrangement property of placeholder objects (values by variable); a custom toolbar button that sets the property.
**Acceptance:** Save arrangement "Compact" as default for a variant; inserting that symbol uses it.

### DEV-041 Property arrangement configuration dialogs `[core]`
**Shall:** Seized Schematic shall provide a project-wide dialog to manage property arrangements, plus save and export dialogs.
**Details:**
- Configuration dialog (tools ribbon, management group): tree and list of arrangements; Find filters by identifying and displayed name; tree modes library-oriented or function-oriented under the component node; actions New (opens function-definition or symbol selection filtered by the marked node, then a New dialog), Copy/Cut/Paste (cannot cross between 3D placement and component areas; pasted copy gets identifying name suffixed with a counter starting at 1, editable before applying), "Insert into list of search results" (finds objects using it so they can be located graphically).
- New dialog: unique identifying name (immutable, unique per project), displayed name (multilingual), Default check box, "Default for cable connections" (only for connection definition points; used when such points are placed for cable/shield drawing or drag from navigators).
- Property setup tabs: 3D functions for 3D placements; Component, Connection points, Contact image for components; same options as the Display tab.
- Multi-select: shared displayed name can be assigned; identical configurations edited together; differing ones require clearing all properties first, after which all get one new configuration.
- Extras: Check usage fills a usage count column (0 if unused); Remove unused deletes unused user-defined arrangements (built-in ones such as "Default setting" and fixed box arrangements are kept).
- Save dialog: name (new or choose existing to overwrite); Use as default; Use as default for connections and for cable connections (these three only when the symbol has no connection definition points; "default for connections" also applies to definition points created by connection numbering when its option to use the default is on; using a default ignores earlier saved ones for that variant).
- Export dialog: check list of the variant's saved arrangements; target file path (extension arrangement container), path-variable insert; default location is the company data XML folder; use distinct file names.
**Acceptance:** Run Remove unused: arrangements with usage 0 disappear, "Default setting" stays.

### DEV-042 Defining and formatting device tags; Full DT dialog `[core]`
**Shall:** Seized Schematic shall let the user edit a DT through a displayed-DT field and a Full DT dialog.
**Details:**
- Displayed DT field (what the schematic shows) with automatic update of the Full DT field when changed; Full DT read-only with an edit button. Context action "Find new DT" (Ctrl+N) generates the next free counter.
- If online numbering is active a DT is proposed automatically on insertion.
- Dialog fields: Displayed DT; Full DT (read-only). Editing the displayed DT with a different structure prefix (example: `+PT1-H1`) updates location designation and full DT. Example: lamp H1 under function A1, location O1: displayed `-H1`, full `=A1+O1-H1`.
- Structure identifier table (per project device structure; when it equals the page structure it shows the page's identifiers): columns structure and prefix; Value (plain) or Visible (extended reference identification); Complete (extended only, including superior identifiers); entry by typing or by choosing an identifier from the project's identifier-block dialog. Preceding signs and separators come from extended project structure settings and are not editable here.
- DT edit fields: without extended reference identification group boxes DT and Subordinate DT; with it, a table with one row per product aspect (hidden when product aspect is used for structuring and shown in the identifier table). Fields: prefix, identifier, counter, subcounter (separator not editable).
- Fluid mode (setting: use trade identifier as identifier): table headings follow the fluid DT standard: prefix must be empty; identifier = media code, counter = circuit number, subcounter = item number.
- Formatting the display: Display tab, select the DT property, change display/docking; arrangement switches to user-defined.
**Acceptance:** Change displayed DT to `+PT1-H1`: location becomes PT1, full DT `=A1+PT1-H1`.

### DEV-043 Identifier subclass selection `[ext]`
**Shall:** Seized Schematic shall let users generate a DT from a catalog of identifier subclasses.
**Details:**
- Called from a context action on the displayed DT field of a function or on the product aspect field of a planning object. Subclasses come from the numbering (online) project settings.
- Dialog: filter field (typing jumps to first subclass starting with the typed text; otherwise falls back to the remaining columns (task of the subclass, purpose of the object, product examples, comments) and selects the first entry containing the text); table with Subclass column; picking and OK writes the characters to the displayed DT, generating a new DT and discarding existing identifiers.
- Option "transfer subclass task to function text": writes the task text to the function text of a main function (not for planning objects, not auxiliary functions), overwriting existing text, all languages.
**Acceptance:** Select subclass "K" with the option on: main function gets DT letter K and the task text as function text.

### DEV-044 Assigning a part to a device `[core]`
**Shall:** Seized Schematic shall assign parts from the parts master data to a device's main function.
**Details:**
- Only main functions carry parts; the Parts tab is hidden for auxiliary functions.
- Parts tab: choose part number via the part selection dialog (multi-select); data fills the tab and quantity defaults to 1; fields editable on the right.
- Alternatively enter an ERP/PDM number (1-10) into a column configured to show it; the matching part is filled in automatically.
**Acceptance:** Select two parts: two rows with quantity 1.

### DEV-045 Exchanging devices (swap DTs) `[core]`
**Shall:** Seized Schematic shall swap the identities of two devices in one action.
**Details:**
- Select a function of each of two devices (on a page or in a navigator) and run the exchange-DT command (devices ribbon, extras): every function of each device receives the DT of the other.
**Acceptance:** Swap M1 and M2: all functions formerly -M1 become -M2 and vice versa.

### DEV-046 Synchronizing function texts `[core]`
**Shall:** Seized Schematic shall harmonize function texts across the functions of one device.
**Details:**
- On a selected component, context action opens a dialog listing the device's functions (placed and unplaced) with their function texts. The user edits texts in the Function text column and picks via a context action which row to transfer. OK copies that text (with formatting and translations) into function text and automatic function text of all other functions of the device, overwriting existing text.
- Dialog columns: function definition (all placed and unplaced functions of the DT; function templates excluded), representation type, connection point designation, position (function designation, location designation, column, row), function text (editable). Context action "Transfer function text" spreads the row's text onto every remaining function of the device, placed or not. Also reachable from the devices ribbon (extras).
**Acceptance:** Transfer from contact K1:13: all K1 functions show that text.

### DEV-047 Changing the DT globally or per function `[core]`
**Shall:** Seized Schematic shall change a DT at three scopes depending on a global editing mode.
**Details:**
- Global mode on (edit ribbon, options): the device tab edits all functions and representations of the device; a warning "save change to DT" appears if non-selected functions would change; confirm Yes. The function tab in global mode changes all representations of that one function. Global mode off: only the selected function changes.
- Shortcuts: Properties (global) context action without toggling the mode; Rename on a device in the device navigator changes all representations.
**Acceptance:** In global mode rename -K1 to -K5: contacts, coil and single-line representation all show -K5.

### DEV-048 Cross-referencing by unified DT `[core]`
**Shall:** Seized Schematic shall merge components into one cross-referenced device by assigning a common DT.
**Details:**
- Select two or more components, open the property overview, set the "name (full)" property value through the Full DT dialog (a suitable scheme must be chosen if the property is not shown). The DT is assigned to all and device cross-references appear automatically.
**Acceptance:** Assign -K9 to a coil and a contact: both show cross-references to each other.

### DEV-049 Part properties as QR codes or images on a device `[ext]`
**Shall:** Seized Schematic shall display an assigned part's image or document hyperlink as an image or QR code at a component.
**Details:**
- Add the part's image-file property and its twenty external-document link properties to a property arrangement; in the Display tab, enable the alignment box and set Display to "QR code" or "Image file". If the representation is impossible for a property, nothing is drawn. Alignment box size sets the on-sheet size. The Text value cannot be changed for normal, function, special and placeholder texts.
- The arrangement turns user-defined; save it to reuse. Replacing the part changes the image/QR.
- Project setting for QR code text encoding: UTF-8 (default) or Shift JIS (needed for Japanese).
- Interaction: Ctrl turns the cursor into a hand to open a linked QR hyperlink; image/QR can be moved like property text (must not be docked to other properties to move independently).
**Acceptance:** Set the QR display on the document link property: a QR image appears; swap part and it changes.

### DEV-050 Function category tab fields `[core]`
**Shall:** Seized Schematic shall provide the function and device tabs with defined key fields.
**Details:**
- Function tab (for the selected function) and device tab (suffix "(device)", in global mode for the main function and all its representations; for an auxiliary function both tabs appear). In global mode all representations of a function edit at once, otherwise distributed functions are independent. Not every property is editable on the device tab.
- Fields: Displayed DT (auto-suggested if online numbering; menu or button for create/select); Full DT (button opens the Full DT dialog); Connection point designation (current function's designations; with the compatibility option on, also those of followers; drop-down; multiple separated by paragraph marks; typing a value at a position edits just that one; overwriting with one value sets the first point only; deleting all clears all; shown not via a single property - an "all connection point designations" property can be placed for display and excludes followers' ones); Connection point description (text or list); Technical characteristics; Function text; Engraving text (history list of values used for the same function type); Mounting site (descriptive, same history list); Main function check box.
- Function text variants in the table: automatic (manual text, else the path function text; edits in global mode flow back to the originating function; line breaks removed when shown on a page) and common (automatic text of the function or, if empty, of its main function).
- Main function: general functions are cross-reference capable and can be main or auxiliary; main function can hold parts, auxiliary cannot (Parts tab hidden). When a DT already has a main function, or when placing/using a placed main function, the check box is switched off on the target. Synchronized with the same check box on the symbol/function data tab.
- Property "suppress in device tag list" excludes the function from the device list.
**Acceptance:** Place a second function with a DT that already has a main function: Main function is off.

### DEV-051 Symbol / function data tab `[core]`
**Shall:** Seized Schematic shall let users change a function's symbol and its logic-related attributes in one tab.
**Details:**
- Symbol group: symbol number/name with a button opening the symbol selection (see DEV-024, DEV-026) and a preview.
- Function group: function definition (chosen from the function definitions dialog; not changeable on topology routing paths and points); number of connection points (read-only); representation type; main function; safety function; intrinsically safe; with signal isolation; net-connecting; a button opening the connection point logic dialog (specified in another area).
- Representation types: multi-line; overview (overview function shown via device); pair cross-reference (counterpart of a wired multi-line function; its presence alters cross-reference behavior of main and auxiliary functions); single-line; P&I diagram (process containers etc.); topology (functions, routing paths and points, interruption points, routing connections; fixed, field greyed, logic settings unavailable); functional (operational sequence sheets); function overview (fluid power); external; graphic.
- Unplaced functions may only be multi-line or single-line; other types become available after placement. A function can exist in several representation types at once but each type only once per function; exception: functions without own connection points (device boxes, PLC boxes, cable definition lines) may repeat per type, only the first placement counting for cross-references of other types.
- Changing the type changes reporting behavior. If representation types hold differing common property data, a defined type sequence decides which is used in global editing and reports. Graphical/external are not shown in navigators or reports. Targets are evaluated via external and logical connections only (see DEV-038).
- Main function: as in DEV-050; for terminals it is off and greyed because a separate "main terminal" property provides the behavior; a project compatibility setting "allow terminals as main functions" re-enables the legacy behavior (use of the main-terminal property recommended).
- Safety function: marks safety-relevant signal functions (for example safety inputs, safety device contacts), indicated by an icon in navigators; matching flag exists on function templates of parts so configured devices can be checked for having a part with a safety-flagged template.
- Intrinsically safe: all connection points flagged intrinsically safe in the logic dialog are intrinsically safe.
- With signal isolation: signals are not routed onward; when off, the connection points to which the signal passes must be defined by "transfer potential to" in the logic dialog (preset for terminals and fuses, to be set by hand for lamps, motors). Implies net isolation; net-connecting is then greyed.
- Net-connecting: nets pass through instead of ending (default off: most functions isolate nets). A net always ends at a function with potential, signal or net isolation. No effect on net extension for connection numbering or PLC-data numbering.
**Acceptance:** Switch a placed function to Graphic: it disappears from the device navigator; with signal isolation on, Net-connecting is greyed.

### DEV-052 Format tab for graphical elements `[core]`
**Shall:** Seized Schematic shall allow display properties of a symbol's formattable graphic elements to be edited.
**Details:**
- Applies to symbols with formattable graphics (device boxes, PLC boxes, shields, cable definition lines) and to auxiliary lines in the layout space. Connections use a "connection graphic" tab instead.
- Table groups: element-specific (line, polyline, rectangle, shield: coordinates, lengths) and Format: Layer (assigns the layer's line thickness, color, invisibility ...); Invisible (yes/no; still present; user settings decide whether invisible elements are shown and/or printed in another color); Fill (boxes only: single-color fill using the line color).
**Acceptance:** Set Invisible=yes on a device box: it disappears from the sheet unless the user setting shows invisible elements.

### DEV-053 Display tab for devices `[core]`
**Shall:** Seized Schematic shall provide a Display tab to control placement and formatting of every property text of a function.
**Details:**
- Available for functions and placeholder objects. Property arrangement drop-down: predefined arrangements stored with the symbol, "user-defined" for custom ones; toolbar buttons Save, Delete, Export, Import (see DEV-040/041).
- Tabs: 3D functions (for 3D part placements) or Components (properties placed with a component), plus Connection points (editing placement of connection point designations/descriptions; default shows all) and Contact image (not shown for symbols without connection points such as device boxes, PLC boxes, cable definition lines). Property settings influence placement of DT and everything docked to it.
- Contact image tab: New offers alignment "in path" (below or beside the component in its schematic path according to plot frame) or "on component" (next to it); settings stored in the arrangement.
- Property / Assignment table, edited per selected property, with sections Format, Value / unit, Position, and for components/connection points also Text box, Alignment box, Date / time.
**Acceptance:** Select DT in the Display tab and change docking: arrangement switches to user-defined.

### DEV-054 Placed property: format, text box and alignment box `[core]`
**Shall:** Seized Schematic shall offer the following display attributes for each placed property.
**Details:**
- Format: Alignment (12 anchor choices: upper/middle/basis/lower for left, center, right; only on main properties; applies to the whole block). Angle (main properties only; applies to block). Row spacing (factor; 1 = single, 2 = double; single = 1.9 times font size measured as height of capital M). Language: all displayed languages arranged vertically or horizontally (languages from project translation display settings), one language (variable, from project translation settings), language-neutral (for numeric or untranslated text; an accidental translation shows empty or the missing-translation text), or an explicit language. When an alignment box is on, it takes priority so vertical/horizontal may look the same. Paragraph spacing between docked properties of one group (added to row spacing).
- Text box: "size from project setting" (else border follows text; oval boxes are a rectangle plus two semicircles, the project size only describes the rectangle); "activate leader line" draws a line from text to function, moving with the text.
- Alignment box: text width fixed (wrap at word boundaries inside border width, extend down/up; over-long words split mid-word); text height fixed (extend right/left, user line breaks become blanks, blanks before the break removed, after kept); remove breaks (replace manual breaks by blanks with the same blank rule); never hyphenate (long words overflow instead); text fitting permitted (needs the alignment box plus width and height fixed; applied by a fit-texts command, automatically for placeholder texts in forms when reports are generated). Alignment and angle also rotate the alignment box and any graphic placeholder in it, any angle. Display: text (default), QR code or image file (alignment box required; QR for hyperlink properties, image for image-file property; size from the box; nothing if impossible).
**Acceptance:** Width fixed with a long word in a narrow box: word splits in the middle; with "never hyphenate" it overflows.

### DEV-055 Placed property: value, unit and zero display `[core]`
**Shall:** Seized Schematic shall convert and format physical quantities in displayed property values.
**Details:**
- Displayed measuring unit default "unchanged" (other value options greyed). Otherwise chosen from a hierarchical tree of physical dimensions (pressure, length, frame, power ...) with units; base units highlighted; the list is fixed (not user-extendable); for length and frame the project or user setting can be applied. Units outside the international system (mile, foot, ounce ...) follow the US system.
- Decimal places and a "variable decimal places" option (no zero padding, rounding still to the given count).
- If a text holds values of two unit groups only one can be influenced; a value with no unit is taken as the base unit of the chosen display unit; if the display unit group differs from the entered unit, all values are assumed entered in the display unit's base unit. Example: "Power A: 750 W, power B: 500 W" with kW and 3 decimals shows 0.750 kW and 0.500 kW; choosing mV treats the numbers as V: 750000 mV and 500000 mV. The stored text is unchanged.
- Zero as blank (numeric properties only): "0" displays as empty, useful in tables and function lists.
**Acceptance:** Display unit kW, 3 decimals on "750 W" shows "0.750 kW".

### DEV-056 Placed property: position, docking and path coordinates `[core]`
**Shall:** Seized Schematic shall position property blocks using base point, offsets, docking, centering and path automation.
**Details:**
- Docking default for sub-properties of a main property (bottom, top, right, left, as far as possible), applied to the whole block, shown as an icon on the main property.
- Centered: no centering; all property texts; first one; first two; first three visible texts centered on the base point. Hidden/empty texts are ignored; paragraph spacing counts except the one after the last text. Example: five texts, docking bottom, upper-right alignment, base point = insertion point shifted 8 mm in X.
- Base point: default the insertion point; for device/PLC boxes and cable definition lines any element point or center; for connection point properties the connection point itself; not selectable in the symbol editor.
- X/Y offsets relative to base point; if automatic path coordinates are on they refer to the base point already shifted by the automatic value.
- Y coordinate automatic (path): property sits path-wise below the drawing, only the X from the base point matters; the Y value comes from a plot-frame/page property for automatic Y (page value overrides plot frame). X coordinate automatic (path): line-wise beside the drawing (NFPA style), analogous with the automatic X value. Using different Y offsets on several automatic-Y properties makes a list; different X and Y offsets make a table.
**Acceptance:** Two properties with automatic Y and offsets 0 and -5 mm appear stacked in the path.

### DEV-057 Contact image display settings `[core]`
**Shall:** Seized Schematic shall let each device override project-wide contact image display settings.
**Details:**
- Position: "align automatically" or explicit X/Y relative to the insertion point; rotation by chosen angle (default: in the component's own path).
- Setting section: "user-defined" (when off the project cross-reference/contact image settings apply and the other inputs are greyed; component settings win otherwise). Options: display own cross-reference; display as symbol image (shows all components, main function suppressed by default); default (enables the subsequent group); arrange vertically; display cross-references vertically; underline cross-references of NC and change-over contacts; reduce size of cross-references and connection point designations; show symbols; cross-references on the left; hide left/right connection point designation; show in tabular form (page and path areas as a table; headings for NO/NC come from the project labeling setting; layout affected by vertical option); table cross with variable length (ignores project width/height); display of 1st/2nd part number and part type (positions follow the contact image alignment, centered multi-line); embedded form (form-based contact image; disables the settings between it and the default option) with form selection.
**Acceptance:** Turn on "show in tabular form": page/path areas render as a table with the NO/NC headings.

### DEV-058 3D part placement format and mounting panel dimension `[ext]`
**Shall:** Seized Schematic shall expose format and size information for 3D placements.
**Details:**
- Format (3D): Transparency from 0 to 100 percent (100 = fully transparent). Color cannot be changed where a surface or object color already exists (created for example when importing a STEP file that defines colors); an individual surface color cannot change when a layer governs the whole object (for example a 3D enclosure). Copy/assign format commands obey these limits.
- Dimension tab of a placed mounting panel: width, height, depth shown in mm or inch, read-only except for a free mounting panel.
**Acceptance:** Transparency 100 percent makes the enclosure invisible; panel size is read-only for a standard panel.

### DEV-059 Project settings: device tag handling `[core]`
**Shall:** Seized Schematic shall provide per-project settings for DT case, brackets, preceding signs and fluid identifiers.
**Details:**
- Conversion to upper case: when on, these are upper-cased: displayed DT, full DT, connection designation and color/number (connections and connection definition points), terminal designation, plug/channel designation and address (PLC connection points), structure identifiers. Terminal connection point designations are not converted. Existing values are not converted automatically; a check run reports lower-case characters found.
- Hide brackets in DT: removes the structuring brackets from graphical editor display, block properties, reports and manufacturing data export (cable `W(X1/X2)` shows `WX1/X2`); with several pairs only the outermost pair is removed (`W((X1)/(X2))` becomes `W(X1)/(X2)`). Direct editing, properties dialog and dialog titles always show brackets. Also affects the automatic and determined symbolic address properties.
- Set preceding sign: per device group, whether the displayed DT carries its preceding sign (`-M1`) or not (`M1`).
- Fluid power, use trade identifier as identifier (media code): supports the fluid DT standard structure; the trade property of a fluid function feeds the DT identifier (last-used trade for symbols, trade stored on functions for macros). Effects: the syntax-check prefix setting is forced to "prohibit" and greyed; Full DT dialog shows the table with the standard's headings (prefix empty); the insertion mode dialog shows "number circuit number if existing" instead of "number prefix if existing".
- Fluid power, hide media code in the graphic: media code omitted from the placed displayed-DT text but still shown in the properties dialog displayed and full DT.
**Acceptance:** With upper-case conversion on, entering "k1" stores "K1".

### DEV-060 Project settings: device synchronization and insertion `[core]`
**Shall:** Seized Schematic shall provide per-project device settings controlling synchronization, macro-generated functions, accessories and part output.
**Details:**
- Empty properties overwrite filled properties: when synchronizing functions of one device, empty source values clear the target's entries if on; kept if off.
- Filled properties overwrite empty properties: filled source values populate empty targets if on; targets stay empty if off. (Four-way behavior is the product of both options; for two non-empty values the source wins in the described copy.)
- Consider macro when generating devices (default off): affects generation of unplaced functions when a new device is created in navigators (new device, new terminals) or inserted via the insert center. On, navigators: all macro functions belonging to the device become unplaced functions; if a function occurs twice in a macro variant, that variant and all later ones are ignored; independent of function templates. Off, navigators: the first main function listed in the function templates yields one unplaced function and the other templates stay free; with no templates only the first main function of the macro. Graphical editor with templates plus macro spread over variants: only the first variant matching the page type is inserted; on, the functions of other variants become unplaced functions (same duplicate rule); off, templates without a match in the first variant remain free.
- Add required accessories automatically: inserting or generating a device also adds accessory parts flagged required (lists only if "insert complete accessory list" is set on the list). Insert center offers their functions for placement; navigator-created devices get accessory function templates on the unplaced main function; accessory part numbers are written into the Parts tab of the main function. Off: no accessories; add later via device selection and place from the navigator.
- Start device selection for selectable accessories (depends on the previous): selectable = at least one non-required individual accessory or an accessory list. On: the device selection dialog opens on insertion with the main part preselected and an Accessories list for choosing parts; required lists with "insert complete accessory list" are added directly. Off: only required accessories inserted.
- Output parts according to position: when on, parts and part reference data are output by position even across empty lines; does not affect assignment source/target parts or terminal accessories. Off: regardless of position.
**Acceptance:** Empty-overwrites on: synchronizing a device clears the target's remark when the source remark is empty.

### DEV-061 User settings for devices `[core]`
**Shall:** Seized Schematic shall provide per-user device settings.
**Details:**
- Take connection point designations into account during device assignment: only effective if the macro project box was prepared with "from user settings". When on, the best-match function search also requires identical connection point designations when assigning functions or placing complex devices from a stored macro; also applied during macro update (designations transferred from macro file to inserted macros).
- Retain symbol / macro variant when placing device: while placing, variants can be cycled with Tab. When on, the chosen variant is kept: placing from the device navigator keeps a function's variant for following functions of the same function category; repeated insertion reuses the variant of the device's first symbol from the last insert; during insertion likewise until the function category changes. Only for devices defined by function templates; for macro-defined devices only the first symbol's variant is kept.
- Delete manual saddle jumpers during copying: when on, copy/paste of terminals in the graphical editor clears the internal and external manual saddle jumper properties; no effect on copying in the page navigator or macro insertion (jumper data always kept).
**Acceptance:** Option on: pasting a copied terminal yields empty manual jumper fields.

### DEV-062 Change protection `[core]`
**Shall:** Seized Schematic shall let objects be locked against any modification and deletion.
**Details:**
- Objects: pages, functions, pre-planning segments, layout spaces, structure identifiers and similar. Protected objects cannot be edited or deleted; all fields in their property dialogs are greyed.
- Two read-only indicator properties: change protection (on the object itself) and change protection (hierarchical; the only one set on subordinate objects such as functions of a protected page). They cannot be edited manually.
- Protection sources are additive: several can apply at once and each is removed independently (example: a page protected by pre-planning and again by filing off a subproject keeps the pre-planning protection when the subproject is filed back on).
- Automatic protection happens: on import of 3D models from other CAD (imported objects protected; required components can still be added to the 3D layout); when pre-planning creates pages from macros, if the project setting "change protection when creating pages" is on; when subprojects are filed off (originals protected in the source project, optionally also the filed-off subproject); when a defined working section revised under change tracking is completed (its pages/layout spaces protected).
- Structure identifiers (and their descriptive texts) are also protected automatically by such functions; protection can be set manually or temporarily lifted via the configure-protection action in the structure identifier management (tree and list).
**Acceptance:** File off a subproject: the original pages cannot be edited.

### DEV-063 Device protection `[core]`
**Shall:** Seized Schematic shall protect devices so graphical actions cannot alter or remove their predefined data.
**Details:**
- Protects the functions/planning objects of a device, mainly the assigned parts; individual functions, connections or planning objects can be protected alone. Usable to preplan and to mark completed plant sections.
- Indicator: a read-only "device protection" property, plus an extra icon on protected functions in navigators (distinct icons for placed/unplaced main/auxiliary superimposed functions).
- Effects: functions cannot be removed from the project by graphical deletion (for example deleting pages): they stay as unplaced functions and remain in navigators and reports (parts list); the assigned part cannot be changed (device selection, part selection, exchange part, edit part, add part blocked), so all properties derived from the part and the function templates are fixed, while other properties (function text etc.) stay editable - allowing predefined devices to be finished in the schematic; DT of protected functions and the device association are not changed by graphical actions (move, insert) that could cause DT adoption.
- Device groups are not protected as a unit; each device separately.
- Macros and copies: the protection property is stored with the main function. With "manage unplaced auxiliary functions at the main function" (DEV-065) on at the main function, all functions including unplaced auxiliary ones are stored and reinstated as unplaced functions on paste/insert. This lets data beyond function templates be copied like a template, and enables working in single-line mode while holding multi-line data in the background (connection definition point on the single-line connection).
**Acceptance:** Delete a protected placed contact: it remains as unplaced in the navigator and in the parts list.

### DEV-064 Using protected devices `[core]`
**Shall:** Seized Schematic shall enforce protection rules during delete, use and assign operations.
**Details:**
- All functions of a device must carry the protection for the device to be fully protected; a check run can reveal a device mixing protected and unprotected functions.
- Deleting: removing a placed protected function in the graphical editor removes only the placement (it stays unplaced and in the bill of materials); in navigators, Delete is disabled for protected functions (placed or unplaced).
- Use/assign: "use existing" in the DT selection is not possible on a protected function; assigning a DT/function onto a protected function in the editor is refused (target must be unprotected). If the source is protected, its writable properties and the protection are transferred fully to the target and the source is then deleted.
- Graphical actions that could adopt a DT leave protected full DTs unchanged; if a protected device is affected, the identifying DTs of all components of that page are protected from DT change.
**Acceptance:** Drag a protected function onto a protected target: refused.

### DEV-065 Managing unplaced auxiliary functions at the main function `[core]`
**Shall:** Seized Schematic shall allow a main function to carry its unplaced auxiliary functions through copy, delete, and assignment.
**Details:**
- Property on main functions (auxiliary functions display the main function's value). When on: copy/paste of the main function also copies the unplaced auxiliary functions, automatically renamed as with function templates; deleting the main function deletes them; macros/copies capture the entire device even if only the main function is placed. Usable alone or with device protection.
- Using/assigning behavior: both source and target on - source brings its unplaced auxiliaries, target's unplaced auxiliaries are deleted with its main function; source only - source brings its auxiliaries, target keeps its own; target only - source brings none, target's unplaced auxiliaries are deleted.
**Acceptance:** Copy a placed main function with the property on: pasted result has the same number of unplaced auxiliaries, renamed.

### DEV-066 Applying and removing device protection `[core]`
**Shall:** Seized Schematic shall provide commands to activate and deactivate device protection.
**Details:**
- Whole device: select any function, devices ribbon (extras) activate device protection - assigns the protection to all functions of the device. Deactivate command likewise. If a hierarchy level in the device navigator is selected, applies to all devices below.
- Individual function/connection/planning object: use the protection configuration dialog and tick Device protection; the object can then not be deleted and its part not changed, but properties on the first tab remain editable.
- Extension: a check run of type "prevent errors" for specific checks stops over-allocation of a protected device, adding functions, or changing data passed from parts.
**Acceptance:** Activate on a folder in the device navigator: all devices below are protected.

### DEV-067 Manual change protection and the protection dialog `[core]`
**Shall:** Seized Schematic shall provide a dialog for manual change protection, temporary lifting of automatic protection and device protection.
**Details:**
- Opened from the edit ribbon (protection group) for selected functions, pages, segments, connections or planning objects; selecting a hierarchy level applies to everything below.
- Change protection box: "Deactivate automatic protection temporarily" (only for objects with automatic protection; protection type information is kept, user must re-enable after corrections; warn that edits can break dependent features such as storing subprojects); "Currently activated for" (read-only list of automatic protection kinds); "Manual protection" (only for objects without automatic protection; sets/clears the two change-protection properties; protected objects cannot be changed or deleted).
- Device protection check box: only for objects without change protection; sets/clears the device-protection property.
**Acceptance:** Tick Manual protection on a page: its functions show hierarchical protection and become read-only.

### DEV-068 DT syntax check: configuration and checking `[core]`
**Shall:** Seized Schematic shall validate the characters and length of identifiers in device tags and structure identifiers according to project rules.
**Details:**
- Purpose: check length and valid characters of DT parts (function designation, location designation, identifier ...). A check also runs when typing identifiers into the structure identifier management. By default characters are disallowed unless defined as permitted special text characters. The check can be disabled, configured separately for identifier blocks, device tags and counters, and individual violations can be ignored.
- Settings tabs: Structure identifier, Electrical engineering, Fluid power.
- Structure identifier tab: Enable check (identifier blocks of pages/DTs; only needed if structure identifiers other than electrical/fluid DTs, such as pages, should be checked; not applied to electrical/fluid identifier blocks when only those tabs are enabled - but see below). Identifier blocks group: character set (numbers only; upper-case letters and numbers; upper- and lower-case letters and numbers), valid special characters (listed set), special text characters (user-entered extra characters such as umlauts), only numbers for higher-level function numbers.
- Electrical engineering / Fluid tab (apply to DT components such as identifier and counter, not to identifier blocks): Enable check; device tag group: character set (upper-case+numbers; upper+lower+numbers), valid special characters, special text characters, prefix digits (permitted / forbidden / compulsory); count number group: same options as identifier blocks except special text characters not allowed.
- When either of the electrical or fluid checks is on, the whole full DT string is checked, with the identifier blocks using the Structure identifier tab settings even if that tab's check is off.
- After editing device data in the properties dialog the DT is checked; failing input opens the error dialog (DEV-069). Fluid trade-identifier mode forces prefix to forbidden.
**Acceptance:** With upper-case only and prefix forbidden, entering "3k1" raises the syntax error.

### DEV-069 DT syntax error dialog `[core]`
**Shall:** Seized Schematic shall present syntax violations and let the user correct, accept or settings-adjust.
**Details:**
- Shows the offending identifier with invalid parts highlighted (read-only message), a description of the error, and buttons: Settings (opens syntax-check settings; also reachable from there), previous/next violation navigators (greyed if only one invalid character), Ignore (accept all errors and store the rejected identifier), Cancel (return to the properties dialog to correct).
**Acceptance:** Press Ignore: the identifier is stored despite the violation.

