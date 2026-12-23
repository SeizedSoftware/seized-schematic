# Structure Identifiers, Layers, Bills of Materials and Revision Control

## Overview
This area covers four project-wide data-management facilities. Structure identifier management maintains, in one place, the ordered database of identifiers that structure pages and devices (function designation, location designation and so on). Layer management controls how every drawing element is displayed, printed and edited. The bill of materials navigator is the central, project-specific view and editor of part references. Revision control freezes project states, tracks or compares changes, marks them graphically and records revision data for documentation. All four operate on the open project and write directly into the project database.

## Concepts and data model

### Identifier blocks
| Identifier block | Preceding sign | Used for pages | Used for devices |
|---|---|---|---|
| Functional assignment | `==`, `#` or a not-equal style sign | yes | yes |
| Function designation | `=` | yes | yes |
| Installation site | `++` | yes | yes |
| Location designation | `+` | yes | yes |
| Document type | `&` or blank | yes | no |
| User-defined | none (arbitrary) | yes | yes |

- Which blocks form the project hierarchy is chosen when the project is created (page structure and device structure are configured separately). Blocks may be combined arbitrarily; the only coupling is the document type block and the free (user-defined) hierarchy.
- A structure identifier is one block value or a combination of several block values. It may be identifying (part of the project structure) or purely informational.
- A block may stay empty even if configured; the database then holds an "empty identifier" for it.

### Structure identifier record
| Attribute | Type | Notes |
|---|---|---|
| Identifier block | enum | owner block |
| Designation | text | unique within a block; case conversion follows the project setting for upper-casing device tags |
| Structure description | multilingual multi-line text | line break allowed; usable in lists/reports |
| Row (order) | integer | position in the block's table; defines page-navigator order |
| Original designation | text | pre-rename value, shown while pending |
| Usage | integer / "No" / "*" / "?" | computed, not stored |
| Status | icon + message | validity check result |
| Change protection / hierarchical change protection | flags | optional columns |

- Order is explicit and persistent; unlike other lists it is not auto-sorted alphanumerically. Page order, connection order and cross-reference order derive from it.
- Main/sub identifiers: a dotted designation (e.g. `A1` and `A1.UA1`) forms a hierarchy for function and location designations.
- Changes are staged in the editor and only committed to the project on apply/OK after a confirmation; the commit cannot be undone.

### Layer
| Attribute | Type | Notes |
|---|---|---|
| Name | text, up to 255 chars | unique per project; forbidden characters: `< > ^ " ? : * | ' \` . = /` |
| Description | text (translatable for user layers) | dots split it into tree levels; may be duplicated |
| Line type, pattern length, line thickness, colour | various | graphic look |
| Transparency | percent | 3D layers; 100% fully transparent |
| Font size, alignment, angle, row spacing, paragraph spacing | numbers/enums | text look; row spacing 1 = single (1.9 x font height of capital M), 2 = double |
| Text box | enum: none, rectangle, ellipse, oval | border around text/device tags |
| Visible, Print, Locked, Background, Scalable, 3D layer | booleans | see requirements |
| Internal ID | integer | standard layers below 1000, user layers from 1000 upwards |

Top-level tree nodes: Graphic, Symbol graphic, Property placement, Special texts, 3D graphic.

### Bill of materials entities
- Part reference: link from a device (function), a part placement, a connection definition point, or the project itself to a part number, with quantity and part-reference data (variant, record type, function group, part group, allocation, assembly, item number, supplementary text, supplementary yes/no field, external-placement flag, bill-of-materials group, reference position).
- Project part: part reference without a device tag (items shipped with the plant).
- Part placement: placed representation of a part on a 3D/panel layout page; one per unit.

### Revision entities
- Project states: standard project, revision project (change tracking active), completed project (write protected), reference project (write protected snapshot), temporary reference project (write protected, deletable with weaker rights).
- Revision: name, comment, user, date, defined working section; owns revision markers and per-page revision data.
- Revision data per page/layout space: index, description, reason for change, user, date, user contact data, approved-by, approved-date, defined working section.
- Revision marker: marker text + graphical marker on an object; kinds are added, changed, new in report, deleted.
- Deletion marker: placeholder object at the position of a deleted object, carrying its stored properties.
- Revision results list: persisted comparison results in the current project database.
- Draft flag: set on pages/layout spaces modified in a revision project.

## Requirements

### PDAT-001 Identifier blocks and page/device hierarchy `[core]`
**Shall:** Seized Schematic shall support the six identifier blocks (functional assignment, function designation, installation site, location designation, document type, user-defined) as components of page names and device tags.
**Details:**
- Each block has a fixed preceding sign as in the data-model table; document type is available only for pages.
- The set of blocks used for pages and for devices is chosen at project creation; any combination is allowed.
- Blocks need not be filled; empty values are valid and recorded as an empty identifier in the database.
- Global operations (find, replace, sort, rename) work on whole blocks at once.
**Acceptance:** Create a project using function and location designation for pages; add a page with an empty location value and confirm the editor lists an empty identifier for that block.

### PDAT-002 Structure identifier database and ordering `[core]`
**Shall:** Seized Schematic shall store structure identifiers per block in an explicit, user-controlled order that is independent of alphanumeric order.
**Details:**
- The row order determines order of pages in the page navigator and affects connection and cross-reference ordering.
- New identifiers created implicitly (by new/renamed/moved pages, devices, cables, or inserted pages and macros) are placed either alphabetically or at the end of the block's table, according to a user setting (two mutually exclusive options; default behaviour should be configurable, either is acceptable as default).
- Existing identifiers cannot be modified from the page, device or macro dialogs; those only add new values.
- Deleting a page or device never removes an identifier from the database; only the management editor (or its bulk clean-up) removes entries.
- Upper-case conversion setting of the project applies to all newly entered identifiers.
**UI:** User setting "Identifier" with the two options "Enter new identifiers in alphabetical order" and "Add new identifiers to the end".
**Acceptance:** With "add to end", create a page with a brand-new location value and confirm it appears as the last row; switch the option and confirm alphabetical insertion.

### PDAT-003 Structure identifier management editor `[core]`
**Shall:** Seized Schematic shall provide a central editor listing all identifiers of every block in use, in tree and list views.
**Details:**
- Left area lists the blocks of the project structure; right area shows the selected block's identifiers.
- Tree tab: hierarchical view; list tab: table view whose layout can be pasted to/from spreadsheets.
- List columns include: row, designation, structure description, original designation, usage, status, message description (a detail pane for the selected row); optional columns for change protection and hierarchical change protection. Clicking the row column header selects the entire table.
- Structure description supports a manual line break and is a translatable property.
- Status shows an icon indicating whether the pending state is error-free (for example would create duplicate identifiers or identical page names); the message pane explains the selected row. A duplicate designation yields a warning that it will be merged on next update.
- The empty identifier appears as "<Empty identifier>" at top of the tree or in the designation cell of the list; it is not editable.
- Toolbar: find, new. List find opens a find/replace dialog; tree find opens a project-structure search limited to the currently selected branch (select the empty identifier entry to search the whole tree).
- Context menu: "Insert into list of search results" (checks usage of selected identifiers and lists the objects found), "Paste copied row" (list only; accepts rows copied from a spreadsheet), "Rename" (tree only), "Configure protection" (shows/edits change protection; protected identifiers show a lock in the tree and are greyed and read-only in the list), plus the generic table menu items.
- Extras menu (list only): check usage, clean up all, find, import descriptions from the pre-planning module, sort.
**UI:** Dialog "Structure identifier management" opened from the management group of the Tools tab.
**Acceptance:** Open the editor on a two-block project; verify tree and list show the same identifiers and that the empty-identifier row is read-only.

### PDAT-004 Create identifiers in the editor `[core]`
**Shall:** Seized Schematic shall let users create new structure identifiers in the editor.
**Details:**
- List tab: New inserts an empty row above the cursor row with usage "No"; an existing second empty row produces a yellow warning status with explanatory message.
- Tree tab: New opens a "New identifier" dialog containing the designation field (and the generic field context menu) and creates a child level below the selected identifier.
- Edits are committed with OK or Apply followed by a confirmation to update the project.
- Upper-case conversion setting applies.
**UI:** Dialog "New identifier" with field Designation.
**Acceptance:** In list view add a row above row 3, give it a designation, apply, and confirm it occupies row 3 in the database.

### PDAT-005 Implicit identifier creation during page, device and macro work `[core]`
**Shall:** Seized Schematic shall allow a not-yet-existing identifier value to be typed whenever a full page name, full device tag, or macro structure mapping is edited, and shall register it in the database.
**Details:**
- Applies to new pages, renamed/moved pages, new/renamed/moved devices and cables, and page-macro insertion (structure adaptation dialog with target block fields).
- Each block field has a browse button listing all existing identifiers (complete structure identifier and structure description columns in list tab); cancelling leaves the field untouched.
- Placement in the table obeys PDAT-002.
**UI:** Full page name dialog, full device tag dialog, structure-adaptation dialog, each with per-block browse buttons.
**Acceptance:** Insert a page macro mapping its function designation to a new value and confirm the value is added to the database.

### PDAT-006 Move identifiers `[core]`
**Shall:** Seized Schematic shall allow identifiers to be reordered.
**Details:**
- Via context menu/buttons, or in the list tab by dragging whole selected rows over several rows; a floating rectangle indicates the drag and a red line marks the insertion position between two rows.
- The new order is stored on apply and changes page navigator order.
**Acceptance:** Drag the last row above the first, apply, and confirm the page navigator lists its pages first.

### PDAT-007 Rename identifiers and sub-identifiers `[core]`
**Shall:** Seized Schematic shall rename an identifier in place, keeping its position, and propagate the new value to pages and devices.
**Details:**
- Existing formatting (e.g. line breaks) is preserved.
- Page navigator: double-clicking an identifier node renames it for all pages below, and thereby for functions placed on them (useful to split devices spread across pages).
- Renaming a main identifier that has sub-identifiers asks whether to rename sub-identifiers too. Yes: all dependants change (A1 -> A3 turns A1.1/A1.2 into A3.1/A3.2). No: only the main identifier changes and the subs keep their old prefix (A3, A1.1, A1.2 coexist).
**Acceptance:** Rename A1 with answer "No" and confirm A1.1 is unchanged.

### PDAT-008 Merge identifiers `[core]`
**Shall:** Seized Schematic shall merge identifiers when a rename produces a designation that already exists in the same block.
**Details:**
- The affected row shows a warning status and message before commit.
- On commit the renamed identifier adopts the properties of the existing one; sub-identifiers of function and location designations move to the target.
- If merging would produce two pages with the same name, the whole operation aborts with a message.
**Acceptance:** Rename B2 to existing B1 and confirm both rows collapse into B1 with warning shown beforehand.

### PDAT-009 Find and replace in identifiers `[core]`
**Shall:** Seized Schematic shall provide find and replace across the list of identifiers.
**Details:**
- Operates within one selected column, searching downward only; with whole-table selection, only the row column is searched. Only the identifying part is searched, not a full device tag.
- Replacement is possible only in the designation and structure description columns.
- Find-what is prefilled with the content of the selected cell (last selected cell on multi-selection). Option: match case.
- An illegal character found during replacement opens the device-tag syntax check dialog for that identifier.
- Results are committed through apply plus confirmation.
**UI:** Replace dialog with find-what, replace-with, match case, and find/replace buttons.
**Acceptance:** Replace "-" by "_" in a designation column with match case on and verify only exact matches change.

### PDAT-010 Usage check, deletion and clean-up of identifiers `[core]`
**Shall:** Seized Schematic shall report identifier usage and delete only unused identifiers.
**Details:**
- "Check usage" fills the usage column with occurrence counts in the schematic (including graphical pages having identifiers); "No" if unused; "*" if unused itself but having sub-identifiers; "?" until the check has run in the current session because values are not stored.
- Deleting a used identifier is refused with a message; unused ones (usage "No") may be deleted.
- "Clean up all" removes all unused identifiers from the block database, running the usage check first if needed.
**Acceptance:** Run Check usage, delete a "No" row and confirm success; attempt deleting a used one and confirm refusal.

### PDAT-011 Device tag syntax check `[core]`
**Shall:** Seized Schematic shall validate characters in identifiers according to a configurable syntax check.
**Details:**
- Project setting enables the check on entry and defines scope separately for identifier blocks, device tags and count numbers.
- During apply/OK in the editor, offending identifiers open the syntax check dialog with the identifier highlighted; the user decides how to handle it.
**UI:** Settings dialog "DT syntax check" with an enable check box and three scope groups.
**Acceptance:** Enable the check, enter a forbidden character in an identifier, apply, and confirm the dialog appears.

### PDAT-012 Committing identifier changes `[core]`
**Shall:** Seized Schematic shall treat OK/Apply in the editor as a confirmed, non-undoable project update.
**Details:**
- Updating rewrites device tags and page names, and writes new sort order, which may reorder pages and connections.
- Placeholders for device tags in generated report pages (table of contents, terminal diagram and similar) refresh only after those reports are regenerated.
- Sorting via the Extras sort submenu is temporary until applied; a safety warning precedes writing since page order and cross-references change.
- Imported descriptions from the pre-planning module overwrite existing structure descriptions; a non-unique description in pre-planning is rejected for that identifier with a message.
**Acceptance:** Apply a reorder and confirm the prompt appears and the undo stack is not used to revert it.

### PDAT-013 Identifier picker dialog and filters `[core]`
**Shall:** Seized Schematic shall provide a picker dialog to choose an existing identifier for a block or the object identifier.
**Details:**
- Reachable from the full device tag dialog, full page name dialog, and (for the object identifier) page properties when the project page structure uses an object identifier.
- Shows tree and list views with identifier and structure description; the object-identifier variant also lists blocks in the left pane.
- A filter drop-down applies to both views; entry "not activated" disables it; a filter manager dialog allows create, edit, delete, copy, export, import. Context menu: deactivate / reactivate last filter to toggle quickly.
**Acceptance:** Activate a filter in the picker and verify both views are filtered; toggle it off.

### PDAT-014 Layer model and visibility rules `[core]`
**Shall:** Seized Schematic shall assign every drawing element to a layer that controls display, printing, appearance and editability.
**Details:**
- Applies to graphics, symbol graphics, autoconnecting lines, property placements, special texts and other text.
- Per-layer: shown/hidden on screen, printed/not, text border, editable.
- An element can also override its layer through an "invisible" attribute with values from layer / yes / no; the element value wins over the layer value.
- A user option makes invisible elements visible/printable again, with a distinct colour for invisible items.
- Layers are per project; two open editors on different projects can show the same layer differently.
- Components have no layer of their own; a symbol's graphic elements default to one general symbol-graphic layer but may be distributed over several layers (mixed colours, line types, thicknesses). Special single-graphic items (device boxes, structure boxes, shields, cable definition lines, cross-section definitions) have their own layers, and function or special texts are toggled by text layers.
- A layer is identified internally by a numeric ID; standard layers carry it within the name, user layers get IDs from 1000 upwards. The ID is discoverable in an exported configuration.
**Acceptance:** Hide the symbol-graphic layer and confirm symbols vanish while their property placements remain.

### PDAT-015 Layer names, descriptions and tree `[core]`
**Shall:** Seized Schematic shall name layers uniquely and organize them in a tree derived from the description.
**Details:**
- Names are unique, up to 255 characters, with forbidden characters listed in the data model; descriptions may repeat.
- Dots in a description create sub-nodes below the five predefined top nodes (e.g. description `MyLayers.MyGraphic` gives node MyLayers > MyGraphic).
- Standard layers (names begin with the product prefix, always present) cannot be renamed, redescribed or deleted; their other properties are customizable per project.
- Changing a description re-sorts the layer into the matching node.
**Acceptance:** Create a layer with description `A.B` and confirm nodes A > B appear.

### PDAT-016 Layer properties table `[core]`
**Shall:** Seized Schematic shall expose all layer properties in a configurable table.
**Details:**
- Columns (selectable via configure representation): project name, layer, description, line type (drop-down), pattern length, line thickness, colour (colour picker), transparency (3D), font size, alignment, angle, row spacing, paragraph spacing (added to row spacing for docked texts), text box (none/rectangle/ellipse/oval; size follows text), visible, print, locked, background, scalable, 3D layer.
- Locked is meaningful only for DXF/DWG: imported locked layers set it (still editable in Seized Schematic); on export it decides whether the layer is locked in the target CAD.
- Background puts layer elements behind everything including autoconnecting lines; editable only when background editing is on; a wallpaper-type standard layer has it on by default.
- Scalable makes line thickness, pattern length, font size of lines, texts and dimensioning scale with page scale changes or macro insertion across scales.
- 3D layer marks the layer for use in layout spaces; on by default for the 3D graphic node.
- Numeric fields accept a choice from a list or a typed decimal. Column headers sort on double-click. Multi-selection allowed in tree and table; selecting tree nodes filters the table. Edits save immediately.
- Description of user layers can be translated when the layer-description property is enabled in project translation settings.
**UI:** Dockable "Layer management" navigator with tree, table, toolbar (new, delete, find, change layer assignment, import, export) and generic table context menu.
**Acceptance:** Toggle Print off on a layer and confirm its elements are absent from print output but visible on screen.

### PDAT-017 Create, delete and rename layers `[core]`
**Shall:** Seized Schematic shall create, delete and rename user layers.
**Details:**
- New layer: default names NEW_LAYER_1, _2, ...; properties copied from the selected layer (first layer under a selected node); description copied likewise and determines tree placement.
- Delete: not allowed for layers in use in the project or for standard layers.
- Rename: any user layer; duplicates rejected; object properties referencing the layer are updated.
- Recommended practice: export a configuration before bulk changes.
**Acceptance:** Create two layers consecutively and confirm names NEW_LAYER_1 and NEW_LAYER_2.

### PDAT-018 Change layer assignment `[core]`
**Shall:** Seized Schematic shall reassign objects from a source layer to a target layer in bulk.
**Details:**
- Scope choices: objects in the search results list, entire project, entire page, selected objects on a page, entire layout space, selected objects in a layout space.
- User selects source layer and target layer; may repeat for other pairs.
- Emptied user layers can then be deleted.
**Acceptance:** Reassign layer X to Y for one page and confirm only that page's objects changed.

### PDAT-019 Find objects by layer `[core]`
**Shall:** Seized Schematic shall list all objects using a selected layer.
**Details:**
- Single layer only; search range is the project selected in the page navigator or a narrower selection (page, layout space, objects). Works only when the same project is active in both layer management and page navigator.
- Results go to the search results dialog from which properties can be opened and the layer changed manually or by bulk reassignment.
**Acceptance:** Find a user layer and confirm results list its objects only.

### PDAT-020 Layer configuration export and import `[core]`
**Shall:** Seized Schematic shall export and import the layer configuration as a file.
**Details:**
- Export defaults file name to the project name, user chooses directory.
- Import creates user layers absent in the project and reconfigures user layers present in both per the file; this restores previously saved defaults for standard layers too.
**Acceptance:** Export, change a layer colour, import and confirm the colour is restored.

### PDAT-021 Layer selection dialog for objects `[core]`
**Shall:** Seized Schematic shall let users pick a layer for an object from format tabs and display-property dialogs.
**Details:**
- Opened from the layer property in devices, 3D part placements, graphical elements, texts, comments, and placed-property display settings.
- Has a find field (filters tree by name or description on Enter), tree and table; current layer preselected; layer properties are read-only here.
- Column configuration is shared with the layer management dialog.
**Acceptance:** Type part of a layer name, press Enter and confirm only matching tree entries remain.

### PDAT-022 Layer mapping for DXF and DWG `[core]`
**Shall:** Seized Schematic shall map layers when exporting and importing DXF/DWG.
**Details:**
- Export writes layer names only, not descriptions.
- Import matches incoming layer names to standard layers (restoring their descriptions); unknown layers are created in the project.
- A layers tab in DXF/DWG settings maps standard and user layers to external CAD names for both directions.
**Acceptance:** Map a standard layer to an external name, export, and confirm the external name is used.

### PDAT-023 Bill of materials navigator `[core]`
**Shall:** Seized Schematic shall provide a navigator that reads current parts data of the open project and allows central editing.
**Details:**
- The bill of materials belongs to the project, not to the parts master data; data is reread on opening.
- Content: devices with parts, devices without parts, parts at part definition points, project parts.
- List view is device-oriented with configurable columns; tree view is part-oriented (only devices having parts). Both can have an optional graphical preview showing product photo.
- Filter drop-down with filter manager (as in PDAT-013) plus quick-input rows letting users alter criterion values of the active filter, one row per criterion, multiple allowed.
- Part number, quantity and selection can be edited; device selection is available here.
- Tree view menu: Part number (part number, identifier, full tag), Part number/structure identifier (with short tag), Manufacturer, Supplier, and Bill of materials grouping hierarchies.
- "List with preselection" (tree) shows list view auto-filtered to the current tree selection; "Select in tree" (list) jumps to the object.
**UI:** Navigator with list/tree tabs, filter combo, quick input, context menu.
**Acceptance:** Switch tree view to Manufacturer and confirm top level nodes are manufacturers.

### PDAT-024 Bill of materials groups `[core]`
**Shall:** Seized Schematic shall group part data by a user-assigned bill-of-materials group.
**Details:**
- The group is a text property in the part-reference data of a device's parts tab.
- Grouping tree view combines devices whose parts share a group; group nodes have their own icon.
- Property is usable as column and filter criterion in the bill of materials and 3D mounting layout navigators.
**Acceptance:** Give two devices the same group and confirm one node in grouping view.

### PDAT-025 Part references from panel layout `[core]`
**Shall:** Seized Schematic shall merge part references of main functions and part placements without double counting.
**Details:**
- Part placements define a device even without a main function; devices with only a placement cannot use device selection or gain new part references.
- Resolution table (main function references / placement references -> status / output):
  - main A,B with no placement: ok, A,B;
  - main A,B with placement A: ok, A,B;
  - main A,B with placement B: ok, A,B;
  - main A,B with two placements (first holds A, second holds B): ok, A,B;
  - no main function, placement C: ok, C;
  - main function without parts, placement C: error, C;
  - main A,B with placement C: error, output A,B,C;
  - main A,B with two placements (first holds C, second holds A): error, output A,B,C.
**Acceptance:** Place a part whose number differs from the main function's and confirm an error status.

### PDAT-026 Editing parts in the navigator `[core]`
**Shall:** Seized Schematic shall edit parts for non-placed items, placed items and project parts.
**Details:**
- Non-placed (empty placement column): "Edit part" dialog with part number chooser (single selection; uppermost used if several marked), other properties; multiple devices may be edited together; result transferred to device.
- Placed on panel layout (representation type "panel layout"): double click or Properties opens part-placement dialog with part placement, display and format tabs; multi-select allowed.
- Project parts (no device tag): edited through the same dialog.
- Optional columns: placement, representation type, project part.
- Delete: confirmation; part placed in a layout cannot be deleted; the reference slot in the device becomes empty.
**Acceptance:** Edit a non-placed part's number and verify the device receives it.

### PDAT-027 Add parts and project parts `[core]`
**Shall:** Seized Schematic shall add parts to devices and to the project.
**Details:**
- Add part: assigns one or more selected parts to selected devices, appended to existing parts.
- Add project part: adds parts without a device (delivery items), sorted alphabetically into the tree.
- Both use the parts selection dialog with multi-select and parts presettings.
**Acceptance:** Add two project parts and verify alphabetical order.

### PDAT-028 Place, exchange and update parts `[core]`
**Shall:** Seized Schematic shall place unplaced parts, exchange parts and refresh device data.
**Details:**
- Place device: single unplaced part; before placing, a key press opens the insert-device dialog: use the part macro (needs a graphical macro plus width and height in part data; then no further prompts), or choose symbol, individual function, or macro.
- Exchange part: single replacement part chosen; quantity retained; assemblies not split; mapping applied to every selected device (K1:0815 -> 0915; K1:0815 + K2:0816 -> both 0915). If a discontinued part has a replacement number in master data, it is preselected. A check run flags devices with discontinued parts, findable via a check-run filter.
- Update device data: copies part-derived data to the functions that use the parts, including properties when the project copy is older than master data.
- Synchronize parts data: creates master-data parts for parts used in the project but missing in the parts database.
- Device selection for the marked parts acts on all parts of the device; not for part definition points or project parts.
**Acceptance:** Exchange 0815 by 0915 on two devices and confirm quantities unchanged.

### PDAT-029 Bill of materials settings `[core]`
**Shall:** Seized Schematic shall provide settings controlling which parts appear in the bill of materials and in the part-based reports.
**Details:**
- Part assemblies group (affects parts list, summarized parts list, enclosure legend): break up assemblies; break up modules; each with sub-option to include supplemental parts; break-up depth level (enabled only when one of the two is on); combine parts of a device (terminals combined into strips, cable connections into cables; example: 25 UK5 terminals as one line instead of 25 lines, and conductor sleeves as 10 vs 5 lines because sleeves come in pairs).
- A per-assembly/module setting in master data (yes/no) overrides all others.
- Include parts group: check boxes for categories (devices without part number, terminal strip parts, terminal parts, cable parts, plug parts, pin parts, busbar parts, busbar connection point parts, connection parts, pre-planning parts, others) selecting what the navigator and reports list. Several apply to the device tag list too; devices without part number is not reported in manufacturer/supplier list; pre-planning parts are ignored once a main function or placement exists.
- Reachable from project settings, report generation settings, and the navigator.
**Acceptance:** Enable Combine parts of a device and verify terminals aggregate.

### PDAT-030 Parts on connections `[core]`
**Shall:** Seized Schematic shall optionally include parts stored at connection definition points.
**Details:**
- Include via the connection-part check box.
- A part at a definition point crossed by several connections is written to each; the quantity can only be obtained from a connection list report. A connection crossing several definition points with identical part definitions counts the part once.
**Acceptance:** Enable the option and confirm connection parts appear.

### PDAT-031 Renumbering item numbers `[core]`
**Shall:** Seized Schematic shall renumber item numbers of selected or all bill of materials items.
**Details:**
- Dialog fields: sorting scheme (drop-down or editor, "not activated" allowed), "new numbering at changed property" scheme (restart at start value when a chosen property such as function designation or page name changes; selectable/editable scheme, can be off), start value, increment, field width (digits), same number for identical devices (identical part numbers share a number; otherwise numbers are independent of device; devices without part numbers always get new numbers), preview of result.
- Without preview, numbers are written immediately; with preview a table shows original (device tag, part number, item number, read-only) and target (new item number, editable).
- Item numbers are a purely structural attribute; a derived list property joins the item numbers of all parts of a function with commas for display and reports.
**Acceptance:** Number with start 10 increment 10 and identical-device sharing, confirm identical parts share a number.

### PDAT-032 Bill of materials export and import `[core]`
**Shall:** Seized Schematic shall export all parts data and re-import edited data into the same project.
**Details:**
- Export ignores filters and settings: all parts, all fields; user chooses file name, directory and file format.
- Import accepts selected formats; only the writable fields in PDAT-033 are applied; errors listed in message management. Cannot import into a different project.
- An imported reference to a device tag requires that device to exist; otherwise it becomes a project part.
**Acceptance:** Export, edit a quantity, import and confirm the change.

### PDAT-033 Export field catalog `[core]`
**Shall:** Seized Schematic shall define the exported field set and the subset written back on import.
**Details:**
- Written back on import: part number, variant, record type, quantity, function group, part group, part allocation, assembly, item number, supplementary text, supplementary yes/no, external placement.
- Exported (read-only unless above): device tag and its parts (full and split into prefix, identifier, counter, subcounter, page, subpage, column, row, section, application, supplementary 1-5, for both superior and subordinate tags); every identifier block (main and full); higher-level function and installation subnumber; object identification; placement; mounting site; engraving text; function definition; technical characteristics; automatic function text; name without structures; cable layout form; representation type; trade and subtrade; flags for each representation type present (multi-line, single-line, pair cross-reference, overview, P&I); quantity, placed quantity, unplaced quantity, mounting panel, module part, suppress-in-list, project-part flag, total quantity, total cable length, total purchase prices 1 and 2; master data (type number, order number, designations 1-3, manufacturer, supplier, graphical macro with and without directory, height, width, depth, product subgroup, image file, cable designation, sales prices 1 and 2, wear/spare/maintenance/service time/stress/procurement, three free properties with description, value, unit); reference position (defines order when several parts populate the parts tab).
**Acceptance:** Export a project and confirm each listed field is present.

### PDAT-034 Further navigator commands `[core]`
**Shall:** Seized Schematic shall provide the remaining navigator actions.
**Details:**
- Go to (graphic): preview of the page with the tag highlighted; double click opens part placement or properties.
- Insert into list of search results; Properties and Properties (global) for device data; Edit/Delete revision marker for changed objects in a revision.
**Acceptance:** Use Go to on a device and verify highlight.

### PDAT-035 Revision control concepts and project states `[core]`
**Shall:** Seized Schematic shall support two change-documentation methods and several project states.
**Details:**
- Change tracking: generating a revision turns the project into a revision project in which all changes are logged. Property comparison: compares configurable properties of the current project against a reference project.
- Change detection: a page or layout space is changed if its printed output differs visibly; the project is changed if data (including hidden data such as device properties or part numbers) changes.
- State icons distinguish completed/reference projects (write protected, not deletable normally) from edited revision projects. Distinct file kinds exist for standard, revision, completed, reference and temporary reference projects.
- Also: complete projects at any time, copy states as reference projects, edit revision data, print revision overviews or insert them as report pages.
**Acceptance:** Generate a revision and confirm state changes from standard to revision project.

### PDAT-036 Draft marking and revision data on pages `[core]`
**Shall:** Seized Schematic shall mark modified pages as drafts and show revision info.
**Details:**
- First change on a page sets the draft property and displays a watermark until the page is completed; deletions also set draft even if deletion markers are off.
- Watermark text is a project setting; position/format follows a special text placed in the plot frame editor; otherwise page centre.
- Hovering a changed object shows a tooltip with revision info.
- Pasted pages or inserted page macros keep or drop revision data and markers according to a user setting; the same setting governs copy/paste of schematic parts, pages, layout spaces and macros.
**Acceptance:** Edit a page in a revision project and confirm watermark and draft property; complete and confirm both vanish.

### PDAT-037 Generate revision `[core]`
**Shall:** Seized Schematic shall create a revision from a standard or revision project.
**Details:**
- All pages of an existing revision project must be completed first.
- Dialog: revision name (suggested from project name and number of revisions; can pick an existing name to edit), comment (optional), user (read-only), defined working section (read-only, active one), date (read-only).
- If project setting is on, generating a revision from a completed project also creates a reference project; otherwise the completed project simply becomes a revision project.
- Defined working section revision: requires non-overlapping active section completed first, project itself must not be revisioned (the reverse is allowed); revision is assigned to the section.
**Acceptance:** Generate revision named "R1" with a comment and see it in the edit revision data list.

### PDAT-038 Complete pages `[core]`
**Shall:** Seized Schematic shall complete changed pages or layout spaces with revision data.
**Details:**
- Dialog fields: revision index (free text with picker of existing indices, auto-suggested from numbering scheme), description (default "page modified"-type suggestion permitted), reason for change, user, defined working section, date (read-only), and "update when completing pages" (refreshes selected report pages, which are completed with same index and lose their draft mark; updates even non-draft ones).
- The same dialog can appear on page changes (generation, deletion, rename including renumbering, import, report generation) when "always prompt for description" is on.
- Unchanged pages can be completed if their page type is in the "always complete" list; types in "never complete" are skipped and show no markers.
- Highest revision index of all pages is available as a project property (placeable as special text); manual indices are found only if they match the numbering format.
**Acceptance:** Complete a changed page with index A and verify the draft mark is gone and index stored.

### PDAT-039 Complete project or defined working section `[core]`
**Shall:** Seized Schematic shall freeze a project or section.
**Details:**
- Standard project: write-protected completed project. Revision project: a dialog with revision index, description (suggested from the revision comment), reason, user, section, date and "generate report when completing project" (regenerates all reports from all templates, updates existing ones, clears drafts, gives report pages the last index).
- Section: only its pages/layout spaces become write-protected (automatic change protection).
- Revision data applies to all modified pages.
- Optional PDF copy on completion per settings.
**Acceptance:** Complete a revision project and confirm every page has the index and write protection.

### PDAT-040 Revisioning defined working sections `[core]`
**Shall:** Seized Schematic shall allow independent revisioning of non-overlapping defined working sections.
**Details:**
- Sections are filter-based on page-level properties (structure identifiers, page name), so a trade must map uniquely to a page structure.
- Completing a section protects its pages; other sections remain editable (e.g. electrical functions linked by pair cross-reference to protected fluid pages) and changes there are tracked in their own revision.
- Revision data is shown in page properties, edit revision data, and revision overviews.
- While a section is active, per-page revision data cannot be deleted; deactivate first.
**Acceptance:** Complete section A and confirm pages in section B remain editable.

### PDAT-041 Reference projects `[core]`
**Shall:** Seized Schematic shall create write-protected snapshots for later comparison.
**Details:**
- Manual creation requires permission; the original project remains editable. Also created automatically per PDAT-037.
- Dialog: project name (suggested from project name plus count; picker with path variables), user and date (read-only), temporary option (a lighter-weight kind deletable without the right to delete reference projects; normal ones only deletable by users with that right).
- Creator and date stored as project properties; an indexed list on the original records path, name and kind of each reference project; a reference counts as "associated" only if still present at that location.
- Completed/reference projects are opened via the open dialog with the corresponding file type.
**Acceptance:** Create a temporary reference and delete it as a user lacking the delete-reference right.

### PDAT-042 Compare properties of projects `[core]`
**Shall:** Seized Schematic shall compare the current project to a reference project and write the differences to a results list.
**Details:**
- Options: show only associated reference projects (otherwise all projects in directory except current); compare-with selection; settings scheme (none selected = default scheme: all properties of all objects, slower); structure-identifier replacement scheme (none = renames are seen as delete + insert); revision marker text; create deletion markers for deleted objects; set revision markers for deleted objects in the reference project (reference must be unprotected; temporary references are protected too); delete all existing markers first (else markers accumulate); apply the page navigator filter (hidden pages and unplaced objects are skipped, otherwise all pages); alternative identification; collect results (append instead of overwrite; reset on every dialog opening, default is overwrite).
- Results persisted in the current project; markers appear in the project; compare can be long on large projects.
- A comparison limited to placeholder texts can detect report changes (example: select text contents only, exclude other types).
**Acceptance:** Compare two projects differing by one function text and see exactly one change row.

### PDAT-043 Comparison settings schemes `[core]`
**Shall:** Seized Schematic shall store named property-comparison schemes.
**Details:**
- Scheme chosen from a drop-down with toolbar for new/delete etc. Settings per object-type category: two lists (not compared / compared) with move buttons; "Include deleted and new objects" per category (counts adds/removes as changes even if no property chosen; deleted objects go to results only, no marker; off speeds things).
- Default is comparing graphical placement.
- Available from compare dialog, company settings and the project verification dialog.
- Notes: with alternative identification only placed connections are compared (definition point properties are inherited by connections); in normal mode only unplaced connections plus placed ones via definition points. Pre-planning segments get a marker on both segment and placement for property changes but not for moves alone.
- Speed tip: exclude unneeded types fully.
**Acceptance:** Select only function text for devices and confirm unrelated edits are ignored.

### PDAT-044 Alternative identification `[core]`
**Shall:** Seized Schematic shall optionally match objects by candidate keys instead of internal object ID.
**Details:**
- Needed for generated projects where IDs change on regeneration.
- Matching order: pages by full page name and type; on the matched page, objects with equal identifying name (connections: source and target both); then required properties; then optional properties; finally graphical position. Unmatched objects count as added.
- Key properties: Functions - representation type, function definition, all connection point designations, additional identifying name element (and the variant for multiple terminals). 3D part placements - representation type, function definition, connection point designations, legend item. Interruption points - representation type (optional page name). Connections - representation type, terminal/pin designation, automatic plug designation, connection point designation of the function (optional source target number, destination target number, page name). Potentials - potential name.
**Acceptance:** Regenerate a project with new IDs and compare with alternative identification; no spurious changes appear.

### PDAT-045 Structure identifier replacement scheme `[core]`
**Shall:** Seized Schematic shall let users declare renamed identifiers so comparison ignores them.
**Details:**
- Scheme table columns: identifier block (chooser), designation (project), designation (reference project) (choosers from respective projects), status (green when a matching reference identifier is assigned, yellow when missing). Toolbar: new, delete (multi-row).
**Acceptance:** Map renamed A1->A3 and confirm no differences reported for it.

### PDAT-046 Comparison results dialog `[core]`
**Shall:** Seized Schematic shall display and act on comparison results.
**Details:**
- Columns: object type, tag/name (connections: source and target; projects and image files with path; hyperlinks by designation), page, kind of change (changed/deleted/new), property, previous value, new value, first part number, potential name. Number of rows shown is capped by a setting; all results are still stored.
- Actions: select all, copy, reset to old value (writable properties only such as function text, engraving text, remark; automatic ones refuse with a note; display and markers are not refreshed - rerun comparison), go to project graphic, go to reference graphic, synchronize selection (mark associated object in navigators, and from marked objects in the editor mark list rows for functions, connections, potentials and loops).
**Acceptance:** Reset a changed remark and confirm the object holds the old value.

### PDAT-047 Revision marker display `[core]`
**Shall:** Seized Schematic shall display revision markers graphically and as text and allow hiding.
**Details:**
- Markers are automatically created in revision projects and after comparisons; the display is activated when the first revision is generated, and a toggle remembers the user's off choice across later revisions. Refresh with the standard key.
- Marker text for property changes: automatic in change tracking (editable), typed in compare dialog for comparisons; both stored in marker-text properties.
- Reports show markers on report pages. Projects from older versions may show spurious changes on report updates.
- With the invisible-elements display on, deletion markers stay visible even when markers are off (they are hidden through an invisible level).
- Finding changes: use the find dialog with the marker text, searching all properties of all components, entire project or current page, logic pages.
**Acceptance:** Toggle markers off and confirm only deletion markers remain when invisible elements are shown.

### PDAT-048 Revision marker appearance settings `[core]`
**Shall:** Seized Schematic shall configure how markers look.
**Details:**
- Separate tabs for added, changed, new in report (change tracking only, not master-data reports) and deleted.
- Size: adjust to object (with minimum size) or fixed size.
- Individually mark modified elements in groups: on marks the elements; off marks whole group (a newly inserted page counts as a group in comparison). Not applicable to deletion markers (always per object). Multiple dimensions behave as groups.
- Do not highlight marker text: text outside the graphical marker if on, included if off; not effective for groups unless individual marking is on.
**Acceptance:** Switch to fixed size and confirm markers stop scaling with objects.

### PDAT-049 Deletion markers and deleted pages `[core]`
**Shall:** Seized Schematic shall record deletions with markers and a deleted-pages list.
**Details:**
- When the setting is on, a deleted object is replaced by a marker object at the same place on a default deleted-objects layer, coloured as deleted, with properties stored (name, type, user, delete date; further objects deleted at the same point accessible by index with the first-deleted having the highest index).
- Moving a marker gives it a changed revision marker and refreshes text. Marker text editable. "Delete permanently" erases the stored information; ordinary deletion of both markers recreates identical objects.
- In comparison, deletion markers come from the compare option; ordinary delete removes them permanently until the next comparison.
- Deleted pages dialog: row, page, section, index, description (default "page deleted"), reason, project revision at deletion, user, date; displayed read-only except index/description/reason; revision overview can include deleted pages via form properties.
**Acceptance:** Delete a function in a revision project and see a marker with its tag and user.

### PDAT-050 Delete revisions and restore markers `[core]`
**Shall:** Seized Schematic shall delete revision markers/data and restore comparison markers.
**Details:**
- Change tracking: dialog with revision markers and/or revision data (completion info, revision change formats). Applies to selected pages/layout spaces/project; draft flags are cleared. Full-project deletion of data ends tracking. Deleted pages count as data.
- Per-object deletion of marker texts and graphics from editor and navigators.
- Property comparison: dialog with revision markers (including deletion markers and deleted pages) and/or comparison revision data (e.g. associated references). Per-object: clear marker properties.
- Add revision markers rewrites markers from the stored results list after deletion.
**Acceptance:** Delete markers, run add markers, confirm they reappear.

### PDAT-051 Write protection removal `[core]`
**Shall:** Seized Schematic shall allow removing write protection after confirmation.
**Details:**
- Applies to completed, reference and temporary projects, or to an activated completed section; re-completing restores protection.
- Configure-protection dialog can temporarily disable automatic change protection for chosen pages for corrections.
**Acceptance:** Remove protection, edit a page, and confirm editing succeeds.

### PDAT-052 Change tracking project settings `[core]`
**Shall:** Seized Schematic shall provide project settings for change tracking.
**Details:**
- Watermark text; template for automatic marker text (property format dialog); always prompt for page-modification description; output project as PDF on completion; always prompt for marker text (otherwise silent); create reference on new revision of completed project; create deletion markers and list deleted pages; always-complete and never-complete page type lists (add/remove via page type selection; selected pages must still be chosen or the project completed; numbering needs a scheme); consider objects when toggling options (log option toggles; options are ignored in comparison; useful off in master projects).
- Examples: title page in always-complete list receives the new index; report page types in never-complete list stay out of revision overviews.
**Acceptance:** Put parts list in never-complete, complete with report generation, confirm absent from overview.

### PDAT-053 Property comparison project settings `[core]`
**Shall:** Seized Schematic shall provide settings for comparison output.
**Details:**
- Place revision markers on every page where a changed connection appears (otherwise only first page).
- Maximum displayed results (display only).
**Acceptance:** Disable the first option and confirm only one page is marked.

### PDAT-054 Revision index numbering scheme `[core]`
**Shall:** Seized Schematic shall propose revision indices from a company-level numbering scheme.
**Details:**
- Scheme selected/edited with toolbar; format built from separators and counters in order, with live preview; warning option when entered index differs from proposal (accepting restarts numbering at next completion).
- Counter: minimum digits (0 = variable; positive only), filler character (not for variable width), numeric or alphanumeric counter with allowed character set counting like spreadsheet columns (set A,K,S: A, K, S, AA, AK, AS, KA...).
- Separator: blank (with count) or other characters (digits, letters, symbols except hash, less-than, greater-than unless escaped with a backslash; count shown).
**Acceptance:** Scheme "A, K, S" yields AA after S.

### PDAT-055 Edit revision data and merge revisions `[core]`
**Shall:** Seized Schematic shall let users edit stored revision data after the fact.
**Details:**
- Table lists revisions then their modified pages. Columns: row, revision name (editable, revisions only), working section, comment (editable, revisions only), index, description, reason (editable per page), page/layout space (layout space as name plus space and bracketed number), user, date, code/name/phone/e-mail (from user settings, read-only), approved by (not translated), approved date (date picker).
- Delete latest revision: erases revision info from page properties but keeps changes and markers.
- Merge revisions: select several; generate-revision dialog asks for new or existing name and comment; markers updated; merged date is oldest.
- Edit revision marker dialog: shows marker text format (format dialog) and generated text, free overwrite.
**Acceptance:** Merge two revisions and confirm the date equals the older.

### PDAT-056 Revision overview output `[core]`
**Shall:** Seized Schematic shall output revision states in revision overviews.
**Details:**
- Overview lists revision data of completed pages; printable or inserted as report pages; may include deleted pages when a form property is on and output type is pages.
**Acceptance:** Generate overview and confirm indices appear.
