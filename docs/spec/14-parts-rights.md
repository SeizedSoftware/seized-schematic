# Parts Management, ECLASS Import and Rights Management

## Overview
This area covers the master-data store for purchasable and virtual parts (the parts database), the editor used to maintain it, the import/export and classification-import paths that feed it, and the rights management that controls which users may use which commands, dialogs and API actions. Parts carry commercial data (numbers, prices, suppliers), technical data (function templates, connection points, drilling patterns, macros, safety values) and structural data (accessories, assemblies, modules). Every project keeps a private copy of the parts it uses, so projects remain self-contained while still being synchronizable with the central database. Rights management is a cross-cutting gate: the same permission model that hides parts commands also governs every other area of Seized Schematic.

## Concepts and data model

### Databases
| Concept | Rule |
|---|---|
| Central parts database | One per user/site; holds all parts. Source may be a native single-file database, an SQL Server database, or a database mirrored from a cloud service. |
| Project parts database | Embedded in each project; contains only parts placed in that project. |
| Reference | Project objects refer to parts by part number (and variant); a part used N times is stored once in the project and referenced N times. Changes made centrally are pushed into the project through "parts synchronization". |
| Units | Stored internally in mm / kg regardless of display; import/export may choose the unit system. |
| Currencies | Two currency units (Currency 1, Currency 2) per database. |

### Record types
Part types: component (cables and housings are components), assembly, module, supplemental part. Cross-part record types: customer, manufacturer/supplier, connection point pattern, drilling pattern, accessory placement, accessory list. Parts are grouped in a three-level product grouping: generic product group (electrical engineering, fluid power, mechanics, process engineering) > product group > product subgroup. Each generic group offers the record-type nodes component/assembly/module/supplemental part.

### Part identity
- Part number: unlimited length input, but only the first 96 characters (UTF-8) identify. Unique per database.
- Variant: designation of up to 3 characters; every part has at least one variant, the first is "1" by default. (Part number, variant) is unique. Per-variant data: most technical/commercial data. Per-part (shared by variants): part number, ERP/PDM numbers.
- Customers and manufacturers/suppliers are identified by a unique short name; they have long name and further address fields.

### Schemes
A "scheme" is a named, per-user (not per-database) configuration (column lists, property lists, filters, tree layouts, field assignments, user-defined-property sets). Schemes can be exported/imported as files so they can be shared; they are not auto-synchronized between users of a shared database.

### Rights model
Users (or teams / directory groups, handled like users) belong to permission groups; a permission group holds a tree of rights (commands, dialogs, API actions). Effective rights of a user are the union of all rights of all groups the user is in.

## Requirements

### PART-001 Two-level parts database with project-local copy `[core]`
**Shall:** Seized Schematic shall keep a central parts database and, inside every project, a project-local parts database that holds exactly the parts used in that project.
**Details:**
- Project data referencing a part stores only the part number/variant reference; the part data itself exists once per project.
- A project must be usable independently of the central database (all needed part data is inside the project).
- Central changes reach the project via an explicit parts synchronization; after editing parts and closing the parts editor with unsaved changes, the user is asked whether to synchronize.
- Part data is stored per variant, so different variants may carry different macros, function templates, prices etc.
- Supported stores: a native file database and an SQL Server database; the active store name is shown in the title bar of the parts editor.
**Acceptance:** Place a part 10 times, edit it centrally, synchronize: all 10 placements show the new data while the project stores one copy.

### PART-002 Database source selection and settings dialog `[core]`
**Shall:** Seized Schematic shall let the user choose, create and configure the parts database source and general parts settings.
**Details:**
- Source choices: native database file (select existing or create new), SQL Server database, cloud-hosted parts database (see cloud requirement).
- A Settings dialog is reachable from the parts editor (Extras menu), from the global user settings (management > parts) and from the "data source" field on a device's Parts tab. An "Other" button opens the parts settings sub-dialog.
- Parts settings sub-dialog: measuring unit system used for import/export (internal storage stays mm/kg); Currency 1 and Currency 2 designations for the selected database.
- The same dialog also holds user-level options referenced elsewhere: tree configuration scheme, edit-variants-of-a-node-together, expand tree with linked objects, display parts-catalog-portal node, summarize function templates automatically, break up assembly during part selection, modification allowed during selection.
- Most parts-editor commands are only enabled once a database has been opened through this dialog.
**UI:** Source group (native file / SQL Server / cloud), file or server selector, [Other], tree configuration selector, option check boxes listed above.
**Acceptance:** Switch from a native database to another native database; the title bar and tree reflect the new store.

### PART-003 SQL Server database connection and creation `[ext]`
**Shall:** Seized Schematic shall allow parts data (and dictionary and project-management data) to live in a Microsoft SQL Server database and shall be able to create an empty one.
**Details:**
- Connection dialog fields: Server name; Sign-in type (Windows authentication, no password needed; or SQL Server authentication with User and Password, the password shown masked); Database name (free text or pick from databases found on the server); Connection test button.
- Connection test checks server reachability and the master database and reports in a result list the status, status message and, on success, the SQL driver version and server version.
- Settings are separate per use: connection settings made for the parts editor do not apply to part selection and vice versa.
- A "Generate SQL Server database" dialog (same fields) creates a new empty database.
- Only SQL Server versions declared as supported are allowed.
- Migration path: export from the native database as XML, create the new SQL database, then import.
**Acceptance:** Enter wrong password, run connection test: failure reported; correct it: success with versions shown.

### PART-004 Parts editor main window `[core]`
**Shall:** Seized Schematic shall provide a parts editor window with a navigation pane on the left and a detail pane with record-type-specific tabs on the right.
**Details:**
- Left pane shows data as tree, list, or combination (tree with list of the selected node below). Toolbar buttons switch views; another button toggles between the last used filter scheme and the unfiltered view.
- List view lists all parts but never manufacturers/suppliers/customers; list and combination views do not exist for accessory lists, drilling patterns and other non-part record types; those are only shown in tree.
- Tree main nodes: Part (configurable), then one node each for the cross-part record types (accessory lists and placements, drilling patterns, connection point patterns, customers, manufacturers/suppliers). Within Parts, structure follows the product grouping and the lowest level shows part numbers, with variants beneath a part that has more than one.
- Option "expand tree with linked objects" shows linked objects (e.g. the accessory list or drilling pattern a part uses) beneath a part/variant, marked with a link icon; popup "Go to" jumps to the real node.
- Editing a part node edits only its first variant unless "edit variants of a node together" is on.
- Right pane: selecting a main node shows the Info tab; other nodes show Properties plus type-specific tabs (Overview, User-defined properties, Function templates, Accessories, Manufacturing, Safety-related values, Assembly, Module, Locked areas, Mounting rails, Doors, Mounting panels, Parts (accessory list), Placement, Cut-outs, Connection points, Messages).
- Apply button saves without closing; closing prompts to save, to run parts synchronization.
- A Compare check box (counter "Compare (n/10)") exists on each lowest-level part/variant.
- Optionally a parts-catalog-portal node appears above the part main node when signed in to the cloud and the option is set; it opens the catalog in a browser tab in the right pane (tree/combination views only, not list; not configurable).
**UI:** Toolbar (tree, list, combination, filter toggle), filter drop-down with [...], quick-input rows, Find field with [...], tree/list, tab control, Compare check box, Extras button, Apply/Close.
**Acceptance:** Switch among the three views; list view hides customers; combination view lists the parts of the selected node.

### PART-005 Popup menu and Extras menu of the parts editor `[core]`
**Shall:** Seized Schematic shall provide context-menu and Extras-menu commands for record management as listed.
**Details:**
- Context menu (besides generic field-type-dependent edit items such as translation of multilingual fields): New (create under the selected node/part); New variant (parts only); Paste data; List with preselection (tree only; opens the list filtered to the current selection); Select in tree (list only); Configure representation (choose properties shown in list and tree); Upload to cloud (only when the source is a native database); Export (selected records; selected nodes include everything beneath); Export data for external editing; Summarize function templates (assemblies/modules with subparts only); Assign function templates (selected records); Run check (tree only); Go to (for linked objects).
- Extras menu: Import; Export; Edit properties externally (submenu: export / re-import); Translation (submenu: settings, import part texts, etc.); Summarize function templates (all); Assign function templates (all); Compare parts (enabled when at least one Compare box is checked); Optimize database; User-defined properties (Configure properties, Configure schemes, Globally assign properties, Migrate free properties); Configure write protection for properties; Settings; Delete check-run messages; Display system messages; Save and synchronize with cloud database and Delete local cloud data (only when a cloud source is active).
- Assign function templates cannot be undone; the software warns to back up data first.
- Optimize database: builds index-like optimization for the properties used in already defined filters and tree configurations; the user is shown which properties will be optimized and confirms. Useful when filters/trees are centrally standardized; benefits later filters using the same properties.
- Display system messages opens a log of system messages produced by parts actions (e.g. macro selection issues).
**Acceptance:** Select two parts, choose Export from the context menu: dialog exports only those; choose Extras > Export: full-database scope options appear.

### PART-006 Tree configuration `[core]`
**Shall:** Seized Schematic shall let users define custom hierarchies for the parts tree.
**Details:**
- A tree configuration scheme consists of "main nodes". Dialog "Tree configuration": scheme selector with toolbar (new/rename/delete etc.), list of main nodes (record type column), New/Edit buttons.
- Main node dialog: Record type (which record type the main node shows, e.g. part, customer, drilling pattern); Name (label in the tree); Filter (defined through the filter dialog; restricts which records appear); Properties list (ordered criteria; any parts-management property may be a structure criterion).
- The tree is built by grouping records by the first property, then the second, etc.; the last level shows the part number (or variant designation when several variants exist).
- Example: main node "Cables", filter product group = electrical cables, properties manufacturer, connection cross-section, number of connections gives manufacturer > cross-section > conductor count > part number.
- Configurations are chosen through the user settings (tree configuration field).
**Acceptance:** Configure main node with two grouping properties; the tree shows two nested levels above part numbers.

### PART-007 Filtering, quick input and search in parts editor `[core]`
**Shall:** Seized Schematic shall offer filter schemes, quick value entry for filter criteria and a text search over parts.
**Details:**
- Filter drop-down lists all filter schemes; selected filter applies to tree and list; entry "not activated" disables it. [...] opens the filter dialog (create, edit, delete, copy, export, import). Context menu on the drop-down: Deactivate (when active) / Activate last filter (when none).
- Filter criteria may include "function template in part": matches parts whose stored function templates have a given function definition or other template data (e.g. technical characteristics).
- Quick input: for the active filter, rows appear (one per criterion) where the user types a value directly; multiple rows allowed.
- Find field: text confirmed with Enter; default searched properties are the most important ones (part number, type number, manufacturer, ...). A Configure search dialog (scheme of properties and their order) lets users change this. Search semantics (operators, wildcards) are identical to the search in the device insert center.
- If nothing is found locally, the search continues in the parts catalog portal when available (operators, wildcards and configured properties are ignored there).
- Parts that have check-run messages show a red exclamation mark; a filter criterion "check run messages available" shows only those.
**Acceptance:** Activate a filter by manufacturer, type a value in the quick input row: tree narrows; enter a missing part number in Find: portal search is attempted.

### PART-008 Creating parts and variants `[core]`
**Shall:** Seized Schematic shall create new parts and part variants from the tree.
**Details:**
- New on a record-type node or product-group node creates a part named New(n) with a running number; New on an existing part creates <original number>(n). If a generic group lacks the record-type node (e.g. fluid power has no component node), use New > Component / Assembly / Module / Supplemental part.
- The part number must be changed on the Properties tab (General level). Product grouping starts as "Undefined" if created from a high node; the user picks the product subgroup via a selector; after applying, the part moves to its proper tree position.
- New variant: asks for a designation of up to 3 characters; (part number, variant) must be unique; on Apply/Close a duplicate raises a warning and the record cannot be saved until fixed.
- New customer/manufacturer/supplier: short name "New_n"; short name must be unique (warning when applying, closing or leaving the field); only available in tree view.
- New accessory list: name New(n) or existing-name(n); creation and modification dates are read-only auto fields.
**Acceptance:** Create a part under "Component", set a subgroup: it is displayed under that subgroup after Apply.

### PART-009 Copy parts and paste data `[core]`
**Shall:** Seized Schematic shall support copying whole parts and pasting selected data portions onto other parts.
**Details:**
- Paste (insert): copying a part node and pasting at a target creates <original>(1) in the target level. Copying the part node copies all its variants; copying only some variants creates a new part containing exactly those. ERP/PDM numbers are not copied (to avoid duplicates). If the target product group differs from the source, properties not normally shown for the target group may also be carried over.
- Paste data: copy a part or variant, select one or more target parts/variants, choose Paste data. A warning appears if the product groups differ (Yes continues, No aborts).
- Paste data dialog check boxes: Technical data; PLC data; Function templates (only if the source has some; with "keep existing function templates" the source templates are appended below existing ones instead of replacing); Safety-related values (only if present); User-defined properties (only if present); Accessories (only if present); Modules (only if source and target are both modules); Assemblies (only if both are assemblies). Unavailable options are grayed out.
- Selected categories are first deleted at the target and then replaced.
**Acceptance:** Paste data with only "Accessories" checked: target accessories equal source; all other target data unchanged.

### PART-010 Properties tab and property views `[core]`
**Shall:** Seized Schematic shall present and edit all properties of the selected record on a Properties tab with several view modes.
**Details:**
- Views: tree (grouped by hierarchy level) or list; and content filter: all properties, only filled properties, or properties from a named scheme. With scheme mode a scheme selector and a configure button (scheme defines which properties and their order) appear. Schemes exist separately per record type; Properties-tab schemes are shared with the Compare dialog but not with the Overview tab.
- Find field filters by property name or value; clearing restores the view.
- Value column editors depend on field type (text, number, date, multilingual, selection). Context item "Go to" for properties that reference another part (e.g. busbar support part).
- A user-defined property shown through a scheme is synchronized with the same property on the User-defined properties tab.
**Acceptance:** Switch to "filled only": empty properties disappear; type a search term: only matching rows remain.

### PART-011 Part properties: General level `[core]`
**Shall:** Seized Schematic shall provide the identifying and commercial-reference properties of a part.
**Details:**
- Designation 1-3 and description: free text, multilingual, output in the bill of materials, no special processing.
- Part number (see identity above; recommend consistent structure, e.g. group.manufacturer.info.serial). Check for duplicate number/variant at save.
- Variant (<=3 chars) and Part variant description (longer text to tell variants apart).
- Discontinued part: flag used to hide/filter such parts in lists and navigators.
- Record type: shown for all records; changeable for parts (component/assembly/module) and addresses (customer, manufacturer/supplier).
- Manufacturer, Supplier: pick short/long name via selector or type the short name; long name read-only.
- Product grouping: selection of subgroup; repositions the tree entry on save.
- Type number: not unique, mirrors manufacturer catalog (notably cables).
- ERP/PDM numbers: see next requirement.
**Acceptance:** Enter an existing part number+variant: saving is refused with a warning.

### PART-012 ERP/PDM numbers `[core]`
**Shall:** Seized Schematic shall store up to ten external ERP/PDM numbers with descriptions per part and keep them unique.
**Details:**
- Properties: ERP/PDM number 1-10 and a description for each; can be edited individually or in a combined dialog (both stay synchronized). Combined display in a single cell separated by line breaks. Configure the property list or choose "all properties" to see them.
- Uniqueness: a given number must not appear for different parts within each individual number property; the same value in number 1..10 of the same part is allowed. Verified on saving a part/variant; duplicates raise a message. On import, duplicates are listed as system messages and not imported. Copy does not duplicate them.
- All variants of a part share the same ERP/PDM numbers: a value entered on one variant is propagated to the others on apply/save.
- Checks exist to find duplicates created outside the UI (API) and variants whose values differ.
- Device-property Parts tab: entering an existing ERP/PDM number in a configured column resolves and fills the part number and its data.
**Acceptance:** Enter an ERP number already used by another part: message shown; saving blocked.

### PART-013 Part properties: data, attributes, documents, trades `[core]`
**Shall:** Seized Schematic shall provide the "Data", "Data for reports", "Documents" and "Trades" property groups on parts.
**Details:**
- Data: connection point pattern (selection from existing patterns) plus X and Y offsets so one pattern can serve differing sizes; Attributes (indexed, not multilingual, usable in filters, e.g. classification according to ETIM); Function group (informational, usable in selection filters); Group number; Part group (free label to bundle similar parts, e.g. "HS" heat-sensitive).
- Data for reports: Identifier for reports (single-language; chosen from existing or typed; drives which subform ("conditional form") is chosen in a main form); Symbol for reports 1-20 (pick one symbol from the symbol libraries per entry; stored as <library>;<library assignment in project>;<symbol number>;<variant>; only symbols of installed libraries are offered; no multiple selection).
- Documents: up to 20 external documents, each with file path or hyperlink (also e-mail address, paste from clipboard) and designation; context "Open document".
- Trades: check box per trade and indexable Subtrade list per trade (e.g. several subtrades under electrical). If a part has more than one fluid-power trade and is placed as a device, the user must choose one (see trade-selection requirement).
**Acceptance:** Assign 21 documents: the 21st is rejected.

### PART-014 Part properties: macros `[core]`
**Shall:** Seized Schematic shall let parts reference schematic and graphical macros with preset variants.
**Details:**
- Macro properties: Graphical macro (3D macro for the 3D mounting layout; if missing, a cuboid is built from width/height/depth), Schematic macro, plus standard-specific schematic macros (one property per supported standard region, e.g. Chinese standard, NFPA metric) and Schematic macros for company standard.
- Each macro property has a companion "preset variant" property. The macro variant can be picked while choosing the file; later chosen from a drop-down. "Undefined" means none selected, file not chosen, or the selection predates variant support. When inserting/placing, the preset variant is used automatically; Tab cycles through variants of a representation type anyway. A user option "retain symbol/macro variant when placing device" overrides the part's preset.
- Outline extrusion outlines may be stored as graphical or schematic macro; they can place user-defined rails; parts with such stored macros can be dragged from the device list into the schematic.
- Company standard schematic macros: up to ten rows of (company standard name [not translatable, selectable from existing], macro, preset variant). A row is used only if its name equals the project's company-standard setting in "preferred standards for inserting schematic macros"; with duplicate names the topmost wins. Project settings determine whether company standard, other standard or the plain schematic macro is used.
- Path variables can be inserted into file paths.
- A message is shown when a module is saved without a schematic macro.
**Acceptance:** Two rows with the same company standard name: the first macro is used on insertion.

### PART-015 Part properties: mounting data `[core]`
**Shall:** Seized Schematic shall store the mounting dimensions and layout behavior of parts.
**Details:**
- Dimensions width, height, depth (mm); for wiring systems these refer to the punched rail / wiring duct / perforated strip. Qualified 3D macros may replace them.
- Clip-on height (3D layout only, cuboids only): offset such that a part placed on a mounting rail sits at the right height relative to the rail top; follows when the rail is exchanged.
- Image file (preview in insert center etc.); path variables allowed.
- Mounting clearances (width, height, mm); space requirement = (w + wc) * (h + hc) when clearances are given; otherwise w * h when width and height exist; can also be typed.
- Mounting depth (mm; used only without 3D macro): how far the item projects into the carrier along -Z from the mounting surface.
- External placement flag: excluded from panel layout evaluation (motors, generators).
- Center mismatch (3D, cuboids only): lateral offset from rail center in the front view.
- Texture: image mapped onto the front face of the 3D body when dimensions exist.
**Acceptance:** Set width 50, height 100, clearances 10/20: space requirement displays 7200.

### PART-016 Part properties: prices, units, barcodes, technical, busbar, certification `[core]`
**Shall:** Seized Schematic shall store pricing, packaging, technical data, busbar data and certification identifiers on parts.
**Details:**
- Prices (per variant): purchase price per price unit in Currency 1 and purchase price per packaging in Currency 2 (units from the database settings); quantity per packaging; quantity unit (pick from list e.g. piece, m, mm2, or enter new).
- Barcode number (not checked for uniqueness, output verbatim, no barcode graphics generated) and barcode type (e.g. 2D code, EAN/GTIN, ISBN); neither is translatable; both appear in reports and import/export.
- Technical characteristics: if any function template has a technical-characteristics value, the value of the first "main" template (first template whose function definition is main function) is shown read-only here; otherwise a free value may be typed here (not copied to templates).
- Busbar technical data (product grouping mechanics > busbars > rail): rail material (Cu-ETP copper CW004A, aluminum EN AW-1350A, other); conductivity at 20 degC in MS/m; temperature coefficient (relative resistance change vs. 20 degC reference); rail cross-section (from height x width or manufacturer data). Choosing copper or aluminum fills conductivity and coefficient and makes them read-only; other material requires manual values. Used for power-dissipation calculation.
- Certification: ATEX identifier; general certificate/test number (select existing or type); CE (check box); UL category control number and UL file number; VDE identifier.
**Acceptance:** Select rail material copper: conductivity field fills and becomes read-only.

### PART-017 Overview tab `[core]`
**Shall:** Seized Schematic shall show a read-only overview of key properties with a preview of images and macros.
**Details:**
- View selector (scheme) with configure button; Overview schemes are separate from Properties-tab schemes.
- Preview: shows the part image, the 2D schematic macro (all representation types and variants) and the graphical (3D) macro. Without an open project only image and 3D macro are shown; with a project open, three tiles are shown (image, multi-line macro, graphical macro) with a scrollbar when more than three exist. Order: image file, 2D schematic macros, graphical macro. With several parts selected, each part's images follow one another consecutively.
**Acceptance:** Select one part with all three assets: three tiles appear in the stated order.

### PART-018 Info tab and check-run messages tab `[core]`
**Shall:** Seized Schematic shall display database statistics on main nodes and check-run messages on parts.
**Details:**
- Info tab: database name and version, counts of parts, part variants, accessory lists, drilling patterns and so on; per configured tree node the name, type and count; refreshed on opening and by F5.
- Messages tab columns: status icon, category, number (also identifies message class), part number, part variant, message text, Completed check box (so a later check can be limited to corrected items), Generated by (system or custom/API). Context item "Go to" selects the part in the tree.
- Messages for the selected parts are shown; selecting the main node shows all.
**Acceptance:** After a check run, messages show with Go to navigating to the faulty part.

### PART-019 Running checks on part master data `[core]`
**Shall:** Seized Schematic shall run configurable check runs on selected parts and keep the results in the parts database.
**Details:**
- Run check dialog: scheme drop-down of check settings plus [...] to define a new scheme in the messages-and-checks settings.
- Results replace previous results, are stored in the parts database (not the project message list), and a count message is shown before switching to the Messages tab.
- Parts with at least one message get a red exclamation mark in the tree.
- Extras > Delete check-run messages clears them.
- Check set includes: duplicate part detection, parts with faulty properties (e.g. missing variant designation), duplicate ERP/PDM numbers, ERP/PDM numbers differing between variants, user-defined properties lacking a definition.
**Acceptance:** Create two parts with same ERP number via import bypass: check reports duplicates.

### PART-020 User-defined properties on parts `[core]`
**Shall:** Seized Schematic shall support user-defined properties and schemes on parts, and conversion of legacy free properties.
**Details:**
- Tab User-defined properties (per variant): scheme selector with [...] to configure; "Assign scheme" appends the scheme's properties (existing properties and their values untouched); New adds a single property; table shows assigned properties and values. Deleting a scheme does not remove properties already assigned. During part/device selection the properties and values transfer to the device's main function.
- For properties without a definition (e.g. imported from older data): context item "Configure properties" opens the property configuration prefilled.
- Configure schemes dialog: scheme selector/toolbar; configuration table with identifying name, displayed name, value (can still be changed per part later); option "assign automatically for new parts". Schemes are per user; in multi-user setups manage centrally and distribute via export/import. Same for free-property schemes.
- Globally assign properties: assigns a scheme's properties to all parts.
- Free properties (legacy: value + unit): dialog read-only; Migrate free properties dialog: top table (displayed name, position, values, unit, Action: None / Delete / Migrate), right section (identifying name in format name_range.name or choose an existing property by selection dialog; field type; unit group when "value with unit"; display type; the last three only for a new name), usage table (part number, variant, position, values, unit for the selected free property). Migrate creates/reuses the user-defined property, assigns it to parts using the free property, fills the value, and does not remove the free property; Delete removes it from affected parts. Fields beyond Action are grayed for None/Delete.
**Acceptance:** Migrate a free property to a new name: affected parts gain the new property with the old value; the free property remains.

### PART-021 Function templates `[core]`
**Shall:** Seized Schematic shall store function templates per part variant and generate them from macros.
**Details:**
- A function template holds function definition (an exact definition, not generic ones like "terminal, general, 2 connection points"), identifying properties of the function (e.g. connection point designations), technical characteristics, description. Columns shown beyond function definition depend on the definition; column order is fixed.
- Device comparison uses templates: only fields filled in the template are compared; e.g. template "NO contact" with 13/14 flags a schematic NO contact with 23/24 as error; an empty designation permits any.
- Description (multilingual) is not applied to the function; it shows in square brackets after the function definition in navigator trees.
- Mechanics parts have exactly one template (function definition and item); the line cannot be deleted or added to; shown in part-placement properties.
- Connection point information of the first template matters only if variants exist; on placement, template connection points are applied if they all exist in the part's connection point pattern or if the pattern has none. For multi-variant patterns, define all shared points in the pattern and do not create extra points in variants.
- Assign function templates (single, selected, or all records): requires a schematic macro on the part; the macro is scanned for functions starting with the main function (macro must contain exactly one main function); templates are filled from function data. Safety confirmation prompt first; errors (no macro, none/several main functions) go to system messages; parts stored on the main function are ignored. Macros already placed need a subsequent project parts synchronization to receive the new templates.
- Summarize function templates (all or selected assemblies/modules): collects subpart templates into the parent; modules get a device-box template at the top, prefabricated cables get a cable-definition template instead; these grouping elements receive the module part number on insertion. Automatic when the user option "summarize function templates automatically" is on.
**Acceptance:** Run Assign on a part whose macro has one main function: a template appears for the main function and following functions.

### PART-022 Accessories, accessory lists and accessory placement `[core]`
**Shall:** Seized Schematic shall manage accessory parts, accessory lists and accessory placements and attach them to main parts.
**Details:**
- "Part is accessory" check box on the Accessories tab (components, assemblies, modules, supplemental parts): selected = accessory (appears in the accessory list in device selection, cannot itself receive accessories, table grayed); cleared = main part (appears in the main parts list).
- Accessory table columns: Required (mandatory vs. optional), Part number/name (pick part, variant of part, or accessory list; no multiple selection), Variant (editable), Record type (read-only: component, assembly, module, accessory list), Accessory placement (pick from existing placements). Context items: Clear contents; Go to (for part and placement columns).
- Device selection: main part list shows suitable parts with accessory flag off; after choosing, the accessory list offers suitable accessories.
- Accessory list = own record type, unique name (required), optional description, auto creation/modification dates. Parts tab: rows with part number (picker lists only parts flagged as accessories, across all generic groups), accessory placement; same part may appear repeatedly. Example: pushbutton with alternative colored caps as a required list.
- Setting "insert complete accessory list": all parts of the list are taken, no choice; required accessories are transferred immediately, optional ones when the selection is opened, into the selected parts list. Also applies at device insertion/placement if the project option "add required accessories automatically" is on and the list is marked required.
- Accessory placement record: name, description, one or more rows of installation variant name, base point (fixed mounting points; auto-generated ones for enclosure body/component, or user-defined in a macro), and "can be moved" (off = fixed accessory attached to its parent item). Defined placements automate accessory positioning in 3D layout.
**Acceptance:** Mark a list "insert completely" and required on a main part; inserting the device adds all list parts.

### PART-023 Assemblies `[core]`
**Shall:** Seized Schematic shall support assemblies of parts with own part numbers and positions.
**Details:**
- An assembly (e.g. pushbutton with contact block and bracket) contains positions, may contain sub-assemblies, and carries variant information for technical data in selection and reports. Created from the Assembly node (or New > Assembly).
- Assembly tab per position: part number (picker, single selection), variant, quantity (default 1), item number, supplementary text (usable in assembly/module overview reports and filters), DT ID, length, read-only/optional columns "contains supplemental parts / assemblies / modules" (through Configure representation), record type. New row copies number and part of the selected row, or is empty with quantity 1.
- DT ID (alphanumeric, unique within the assembly, may repeat inside a macro): assigns subparts to macro elements (device in schematic macro, 3D part placement in 3D macro) on insertion, enabling macros without fixed parts to serve different assemblies. Requires "distributed placement of assembly" off.
- Length: only for length-based parts (cable, wire, conduit, hose; not mechanics); transferred into the function's part-reference "subset/length" property when the assembly is broken up on insertion or selection, but only for function definitions that have their own length field (cable definition lines, connection definition points).
- Break-up controls: see break-up requirement. Part selection group: "Break up assembly" (device receives the component part numbers instead of the assembly number; also on insert-center insertion) and "up to level n". Recommended off to preserve the assembly relationship. If off in the schematic, lengths can still be listed by enabling project report setting to break up assemblies.
- Distributed placement of assembly: on = parts placed separately in the 3D layout (e.g. main switch split between panel and door); off = placed together. No effect on reports or 2D panel layout. Context: Clear contents; Go to.
**Acceptance:** Insert assembly with break-up level 1: the device gets the component part numbers.

### PART-024 Modules `[core]`
**Shall:** Seized Schematic shall support modules: parts with positions bound to devices inside a macro.
**Details:**
- A module has all part properties plus module positions; may contain parts, assemblies, other modules (with variant info). Used for complex devices spanning multiple nested devices.
- Preparation: build a macro (preferably in a macro project) whose elements all lie inside a device box that is part of the macro; devices must be nested in it. Parts need not be assigned in the macro. DT IDs must be unique within macro/module, defined on both main and auxiliary functions so device selection considers modules.
- Module record needs the schematic macro property (Mounting-data group, graphical macro, for mechanics).
- Module tab columns: part number (picker), variant, quantity, DT (subordinate device tag of a device in the macro) or DT ID (alphanumeric, template of a device) - exactly one of the two per row, a message is issued if both are empty - length (as for assemblies; needs project report setting break up modules to be listed), read-only nested-content flags, record type, break-up controls, Distributed placement of module (drop-down controlling whether the module part and/or its elements appear in the 3D layout navigator). Context: Clear contents; Go to.
- Insert: modules appear in the insert center like devices; dropping places the module part on the device box and assigns listed subparts to module devices.
- Mechanical modules (mechanics generic group): a delivered unit (e.g. enclosure plinth with corner pieces, rails); may contain only parts (no assemblies or modules); need a 3D macro containing all elements with DT ID or subordinate DT, stored in Graphical macro; always placed as a unit (distributed placement fixed to "place module part and its elements", not changeable); length of variable-length elements is read from the macro into subset/length; snap points are shown while placing for repeated adjoining.
**Acceptance:** Place a module in the schematic: the device box carries the module part and each device receives its subpart.

### PART-025 Breaking up modules and assemblies `[core]`
**Shall:** Seized Schematic shall let modules and assemblies be expanded into components in parts lists and manufacturing export according to a layered settings hierarchy.
**Details:**
- Applies to parts list and summarized parts list in reports, and to manufacturing data export / labeling output.
- Per module/assembly, separate settings for reports and for manufacturing: break up in parts list, break up in summarized parts list, include supplemental parts for each; values include "from settings" (default), yes (with level n), no.
- "From settings" in reports: use report template setting first, then the project's parts settings (part assemblies). In manufacturing export: the manufacturing/labeling export settings.
- Explicit value on the part overrides the settings.
- Where settings live: per part (tab), per report template, project-wide part settings, user-specific manufacturing export settings (and the PDF device-page generation setting for including supplemental parts).
- "Include supplemental parts" governs whether supplemental parts inside the expanded structure are output.
**Acceptance:** Module set to "no" with project setting "yes": the parts list keeps the module as one line.

### PART-026 Supplemental parts `[ext]`
**Shall:** Seized Schematic shall provide supplemental parts as non-orderable, non-listed helper parts.
**Details:**
- Record type "supplemental part", created from its node or New > Supplemental part; name rule New(n) / original(n).
- Used inside assemblies/modules as placeholders, extra information (material, surface, color, dimensions), documentation of mounting aids or manufacturing-relevant properties; may be accessory or in accessory lists (Part is accessory allowed).
- "Suppress in bill of materials" is permanently on and not editable: never appears as an individual part in bill-of-materials navigator, parts lists, summarized lists, or manufacturing interfaces; also not shown individually in insert center, part/device selection or the part master data navigator; cannot be placed or ordered alone.
- Selectable as members of assemblies/modules (Record type column distinguishes them). With DT ID on an assembly position they are assigned to macro elements on insertion (since they cannot be chosen in device selection).
- Output only as part of broken-up assemblies/modules and only when "include supplemental parts" is on in the relevant place (assembly/module tab, report template, project part settings, manufacturing export settings, PDF export part-properties setting).
- Included in exchange-package and XML import/export and in external editing and API; supports transferring technical info (material, thickness) to manufacturing systems.
**Acceptance:** Place an assembly containing a supplemental part: it does not appear in the bill of materials unless break-up with include-supplemental is enabled.

### PART-027 Drilling patterns and manufacturing tab `[ext]`
**Shall:** Seized Schematic shall define drilling patterns (cut-out sets) and assign them to part variants for machining.
**Details:**
- Manufacturing tab (per variant): rows of drilling pattern name (picker; any number per variant), X offset, Y offset (to reuse a pattern for different sizes). Parts with several assembly variants need a pattern per variant; placing the part then asks which to use. Clear contents; Go to. A drilling pattern is not a part.
- Drilling pattern record: Name; Cut-outs tab rows with drill type: drill (diameter), thread (diameter), rectangular with subtypes square (height, width), chamfered (height, width, chamfer width), rounded (height, width, fillet radius), slotted hole (height and width), plus hexagon and octagon (each by edge length), and user-defined outline (with outline name). Subtype column where applicable.
- X/Y position: center of cut-out (or origin of user outline) relative to the item origin (bottom left).
- Repetitive spacing (distance between additional holes), end spacing (minimum distance of last hole to the right edge), drill every n-th hole; these three are evaluated only for variable-length items (not for items with fixed width/height/depth).
- Always make: when on, the machining is output even if the part sits on a rail rather than directly on an NC-relevant surface; the system searches upward to the next surface to be machined. Default off: only made if placed directly on NC-relevant surface.
**Acceptance:** Pattern with n=4 on a duct: only every fourth hole is output.

### PART-028 Connection point patterns `[core]`
**Shall:** Seized Schematic shall define connection point patterns holding geometric and electrical data of a part's connection points.
**Details:**
- Record properties (Data level): Name; Connection category (default), Connection dimension (default), Routing direction (default), Additional length (default). Defaults apply to part placements when the pattern has no explicit points.
- Connection points tab table (columns configurable by user-scoped schemes in a column configuration dialog: checkable columns with order arrows; connection point designation is mandatory/always on; schemes are per user and must be exported to travel with a project): Connection point designation; Bus interface name (bus ports); Plug designation (device tag of plug; supports PLC/device connections); Level (multi-level terminals); Internal/external index; X/Y/Z position (must lie inside device geometry else routing fails); X/Y/Z vector (direction in which the routed connection leaves: components 1 = along axis, 0 = none, fractional blends, negatives allowed, equal components point along the diagonal; examples X=0.5,Z=1 tilts 45 degrees); Routing direction (preferred direction in which routing enters the routing network); Additional length (per-point override); Connection category (should use the ECLASS-aligned list); Connection dimension (bolt diameter such as 3 mm, thread such as M3 or G1/8, for bolt/flat plug/band/rail/internal/external thread categories); Min/Max cross-section; Min/Max AWG; Max number of connections (1 or 2 wires; two rows may exist per point, one for 1 and one for 2, so routing can choose); Dual sleeve prescribed (use twin ferrule if two wires); Socket size (tool tip dimension/standard, e.g. 3 x 0.5, PZ 1, TX 5); Min/Max tightening torque (Nm); Stripping length (mm); Permissible conductor types (single-wire, multi-wire, fine-wire, ...); Wire termination processing (e.g. strip, crimp); Wire termination processing: part number (for crimp; part selected via part selection filtered by suitable properties, possibly several parts or an accessory list, one per cross-section step; must be a dual sleeve when 2 wires and dual sleeve prescribed).
- Routing behavior: the termination processing and part chosen from the pattern are written to the source/target termination properties of the connection and take precedence over legacy company/project settings; the chosen part is stored on the connection with part allocation source/target and appears in connection lists and bills of materials. Legacy settings for connection category/termination remain for a transition period.
- Cross-section range must fit the connection point and conductor type or no termination part is found; use the same conductor type across a pattern (else search is slow) and create part variants with different patterns for other conductor types. The conductor class must be defined on the connection part for matching.
- A pattern can also be defined in the layout space (separate capability).
**Acceptance:** Route a 1.5 mm2 fine-wire connection to a crimp point: the matching sleeve is stored on the connection.

### PART-029 Connection category list `[core]`
**Shall:** Seized Schematic shall maintain a company-level list of connection categories.
**Details:**
- Table: running number (display order in drop-downs), default name. Built-in entries are read-only; user entries can be added/deleted.
- Recommended (ECLASS-aligned) categories: screw, spring cage, push-in, penetration, insulation-displacement, plug-in, push-wire, bolt, flat plug-in, crimp terminal, band, rail, soldering lug, wrap post.
- Legacy categories kept for compatibility and flagged "do not use": screw clamp single/double, cage clamp, ring/U lug screw type, ferrule/cable lug, plug, conductor plate, fluid plug-in, nipple, compression nut, compression fitting.
- Category-based termination defaults here are legacy.
**Acceptance:** Built-in entry cannot be edited; a custom entry can be added and deleted.

### PART-030 Safety-related values and use cases `[ext]`
**Shall:** Seized Schematic shall store functional-safety characteristics on parts per use case and import them from a standard exchange format.
**Details:**
- Per part (several sets allowed): hierarchy of use cases up to five levels (at least one); values live at the lowest level; equal designations at upper levels form a tree (e.g. Drive 1 > without brake > 1-channel / 2-channel).
- Use-case dialog: designation; placement radio options "below the highlighted level" (max five levels) or "at the same level"; both options only after one use case exists.
- Function range flags: input (collect), logic (generate), output (react); at least one per use case.
- Value fields: PL, MTTF, SIL CL, MTBF, PFHD, RDF (percent), TMT1 (mission time/proof-test interval), B10, MTTFD, B10D, Lambda-D.
- Note: legacy; recommended to use import instead of manual entry.
- Import "VDMA 66413" XML: a mapping dialog pairs the file's identifying property (identifier or part number) with a part property (part number, ERP/PDM number 1, order number, ...); unique assignment imports data. With mapping to part number, new parts can be created if import mode is "update and add"; to only enrich existing parts use "update existing only".
**Acceptance:** Import a VDMA file mapped to ERP/PDM number 1: matching parts receive safety values.

### PART-031 Mechanics-specific part tabs `[ext]`
**Shall:** Seized Schematic shall provide additional tabs for mechanics parts of defined product groups.
**Details:**
- All are per-variant, multi-row tables with generic context menu.
- Locked areas tab: enclosure ("housing") parts, housing-specific blocked areas.
- Mounting rails tab: busbar group, adapter subgroup: adapter mounting-rail data.
- Doors tab: enclosure group: door data.
- Mounting panels tab: enclosure group: mounting panels assigned to an enclosure with position; columns part number (picker incl. variant, single selection) and variant (editable).
- (Per-column detail of these tabs is open; the data model needs geometry fields appropriate to each, to be specified with the 3D layout area.)
**Acceptance:** An enclosure part shows Doors and Mounting panels tabs; a plain component does not.

### PART-032 Part comparison `[core]`
**Shall:** Seized Schematic shall compare up to ten parts or variants side by side.
**Details:**
- Available from the parts editor (Compare boxes then Extras > Compare parts) and from part-selection contexts (device properties Parts tab, new device, bill-of-materials add/exchange part, device list add part).
- Table: properties by row, parts by column headed "part number (variant)". Toolbar: all properties; filled only; show only differences; from scheme (shared with Properties-tab schemes; configure button). Find field filters names/values. Cells from the second column on are shaded when different from the first column. Add part (via part selection; max 10), remove marked part (a part is marked when any of its cells is), reorder with arrow buttons. Read-only.
- Buttons: Go to part (closes dialog and navigates; parts editor mode); in selection mode the OK button offers "Select part" (closes comparison and selection and assigns the marked part) and "Go to part".
- Compare checks reset when the parts editor closes.
**Acceptance:** Compare three variants with "only differences": identical rows disappear.

### PART-033 Property write protection `[core]`
**Shall:** Seized Schematic shall allow administrators to mark part properties read-only.
**Details:**
- Dialog lists protected properties (add via property picker, delete, import/export of the configuration as XML). Protected values are grayed with a "configured read-only" tooltip and cannot be changed in the UI or external editing, but can still be changed by exchange-package/XML import and the API.
- User-defined properties use their own "write-protected in user interface" option in property configuration.
**Acceptance:** Protect manufacturer: field is grayed; XML import still changes it.

### PART-034 Parts pre-filtering `[core]`
**Shall:** Seized Schematic shall apply a persistent user filter to every part chooser.
**Details:**
- User setting: filter scheme selector with edit; option "also apply in parts management" (off = parts editor shows everything while selection, device selection, part master data navigator and insert center are filtered).
- When active, "(Pre-filtering)" appears before the database name in titles and behind the "Devices" folder in the insert center.
- Criteria from part properties (discontinued, ERP/PDM number etc.). Can restrict insert-center devices to a manufacturer. Does not filter the parts catalog portal search, so an imported part can be hidden.
- Portal icon in part selection requires the cloud sign-in, the display option and "modification allowed during selection".
**Acceptance:** Pre-filter discontinued parts: absent in device selection but present in parts editor if the option is off.

### PART-035 Multilingual part data and translation `[core]`
**Shall:** Seized Schematic shall support multilingual part texts with dictionary-based translation.
**Details:**
- Multilingual properties (e.g. designations 1-3, description) show an icon distinguishing language-dependent from language-neutral values; list of translatable properties configured in the parts translation settings.
- Translation settings (project-independent): target languages list (add/remove), source language (dialog language or a chosen translation language).
- Translate (context): looks up the entered source text in the dictionary; matching entries open a "found words" list (double click applies); none opens a translate dialog to type a new translation. Multilingual input: manual entry of translations. Remove translations: language-neutral again. Import part texts: select languages, imports part texts into the dictionary.
**Acceptance:** Translate "Tacho": candidate entries starting with it are listed; choosing one fills all target languages.

### PART-036 Export and import of parts data `[core]`
**Shall:** Seized Schematic shall export and import parts and related records in exchange formats with controlled merge behavior.
**Details:**
- Export dialog: file type (parts archive or XML; for the parts archive an option "export referenced data completely" to include sub-assemblies/sub-modules); Entire file (one file with name; extension auto) or Individual files (target directory; names derived from part number/pattern name/manufacturer; non-part records get a record-type suffix to avoid clashes, e.g. connection points, construction); Record type check boxes and Trade check boxes (full or subset export only; includes user-defined properties as a record type; fluid scope adjustable); path variables allowed. Export of selected records: nodes include children.
- Import dialog: file type (parts archive, XML, VDMA 66413, ECLASS versions; some open a sub-settings dialog); one or several files; Field assignment scheme (+ editor); import behavior: add new only; update existing only; update existing and add new; replace existing and add new. On update, most properties and function templates are overwritten; attributes, free properties and user-defined properties are only added.
- Field assignment scheme: maps source field numbers to target field numbers for structure fields, with Free properties and Attributes tabs (portal import shows these only if the scheme has them); Protect fields tabs list properties / user-defined properties that import must not overwrite; options protect function templates (never import them) and protect accessories.
- External editing: export selected records' data for external spreadsheet editing and re-import (parts, addresses, drilling patterns, etc.).
**Acceptance:** Import with "update existing only" and a price column: prices change, no new parts appear.

### PART-037 Select trade on placing fluid parts `[ext]`
**Shall:** Seized Schematic shall ask which trade applies when a part with several fluid-power trades is placed.
**Details:**
- Dialog lists the part's fluid trades plus "Fluid (undefined)"; the selection is applied to the device's functions. Shown from the insert center when placing.
**Acceptance:** Part with two fluid trades: dialog lists both plus undefined.

### PART-038 Cloud-hosted parts database `[later]`
**Shall:** Seized Schematic shall optionally use and synchronize a shared parts database hosted by a cloud service.
**Details:**
- Requires sign-in. Uploads: selected records (new or existing cloud database, with searchable name list; dialog "Upload parts data") and whole local databases (file picker; new/existing; the uploaded database becomes the active source).
- Using a cloud database creates a local copy at first selection; local and online edits are possible. Synchronization checks occur at program start, parts editor open and close; prompts appear when newer cloud data or local changes exist. Also a command in the master-data ribbon area for synchronizing outside the editor, and Extras > Save and synchronize.
- Errors abort the action; faulty parts are not uploaded. Checks: duplicates, faulty properties, duplicate ERP/PDM numbers; listed in Messages with Go to; other record types and severe errors yield system messages. After an upload error the source database is preset in settings for correction.
- Files (macros, images, documents) are not downloaded with a cloud database; set up the master-data scheme in the directory settings. "Delete local cloud data" removes downloaded data.
**Acceptance:** Edit local copy, close editor: sync prompt appears.

### PART-039 ECLASS (BMEcat) import `[ext]`
**Shall:** Seized Schematic shall import manufacturer catalogs classified per ECLASS in BMEcat format through configurable schemes.
**Details:**
- Format: BMEcat 2005.1 (XML, multilingual); one file-type entry per supported ECLASS version in the import dialog. The sub-dialog selects a scheme (selector + toolbar) with tabs: Class structure assignment, BMEcat data field assignment, Property assignment, Settings.
- Class structure tab: four fields (segment, main group, group, subgroup) each assigned a part property by picker (attributes 1-4 preassigned). Toolbar: New (application-class selection; classes from segments 19, 23, 27, 37), Import (add classes from an XML), Delete (removes class and its characteristics). Table: Class ID (8 characters), class name (xml default language, fallback source language), generic product group (default electrical engineering), product group (default general), product subgroup (default undefined).
- BMEcat data field tab: fixed BMEcat fields (read-only names) mapped to part properties by picker; user-defined properties not offered.
- Property assignment tab (requires classes first): New opens property selection with ECLASS type "Advanced" (tree, default) or "Basic" (flat), filter field searching names and descriptions; Delete. Table: map to a part property or a user-defined property (mutually exclusive per row); Condition column with filter on other ECLASS properties (e.g. map "path" to external document 1 only where document type = 2D graphic).
- Cardinality: an ECLASS property that may repeat can be mapped to several target properties assigned in order; indexed targets (attributes) selected explicitly e.g. 10 to 20; ordering editable in a two-list dialog; excess values ignored.
- Rules: mapping is independent of class; several ECLASS properties onto one part property: on collision a system message is issued and the first imported wins; multilingual fields take the catalog's languages; units are attached and converted for fixed-unit fields; part number must be filled or the item is skipped.
- Settings tab: manufacturer short name prefix (three characters recommended for portal compatibility; "ABC" turns 4711 into ABC.4711; also used in pattern names and directories); generate connection point patterns / drilling patterns automatically (names prefixed with the manufacturer name).
**Acceptance:** Import a catalog with prefix ABC: part 4711 is created as ABC.4711 under mapped groups.

### PART-040 Rights management operating modes `[core]`
**Shall:** Seized Schematic shall support three operating modes for access control.
**Details:**
- Without rights management (default): sign-in via OS user name without password; every user has administrator rights.
- Sign in with cloud account: each user logs in with e-mail and password; users imported from Windows cannot sign in this way.
- Sign in with Windows user name: automatic sign-in if the OS user is registered; the only mode supporting imported directory users/groups.
- With rights management active, the administrator can hide commands, lock dialogs and block API actions per group; settings can change at any time.
- Network rights (file shares) override Seized Schematic rights (e.g. read-only on the parts database share means no master-data edits).
- Current sign-in name is visible in user display settings.
**Acceptance:** Switch to Windows mode with a registered user: starts without a prompt.

### PART-041 Rights database storage and availability `[core]`
**Shall:** Seized Schematic shall store users, group memberships and rights in a central obscured rights database.
**Details:**
- Content is obscured (not human readable); location set at installation per workstation (UNC recommended for networks), only the administrator may change it. If missing/inaccessible Seized Schematic will not start, even without rights management.
- Protect it at OS level; if write-protected the dialog title says so and edits are discarded with a system message.
- Local copy: works offline, administrator synchronizes files via share. Server copy: central; if the server disappears mid-session, editing continues until exit.
- Import of rights database files from previous version (from a defined minimum version onward) via Import button.
- Administration is single-administrator: concurrent edits lose all but the last saver's changes.
**Acceptance:** Remove the rights database: program refuses to start.

### PART-042 User and team management `[core]`
**Shall:** Seized Schematic shall let administrators register users, cloud teams, OS users and directory groups and assign permission groups.
**Details:**
- Users folder with toolbar: import from cloud (dialog lists users not in any team first, then teams expandable to members; Find filters all columns and expands matching teams; multi-select), import from Windows (selection dialog for users/groups; multi-select), edit (description of a Windows user), delete (confirmation). Cloud users, teams, OS users and directory groups use different icons; teams and directory groups behave like users: members inherit assigned groups.
- New imports have no rights until assigned. Selecting a user shows permission groups with check boxes; stored when OK closes the dialog. Rights = union of groups; a person in multiple directory groups gets all.
- Directory strategies: manage groups in the directory and import groups (membership changes only in the directory); or import individual users and maintain both places.
**Acceptance:** User in two groups with different rights gets both sets.

### PART-043 Permission groups and rights tree `[core]`
**Shall:** Seized Schematic shall manage permission groups and their rights.
**Details:**
- Predefined: Administrators (all rights, not editable/deletable), Guests (restricted, not editable/deletable), Master data editors and Schematic editors (editable examples). Names of predefined groups are translated with the dialog language; renaming loses this permanently.
- Operations: create (name, description; names are case-sensitive), copy (inherits rights), edit name/description, delete (only if no user is assigned; confirmation).
- Rights tree grouped by topic, split into commands/menus, dialogs ("[dialog]") and API actions ("[interface]"). Tri-state topic check boxes (all/partial/none; read-only groups use distinct icons). Toggling a topic sets all children.
- Find with live match list, case-insensitive; selecting a result shows just that right; clearing restores the tree.
- Assigned users list shows user name and description.
- Effects: revoked command rights hide the commands, except commands also used elsewhere (copy, delete), which remain but report that editing is blocked by rights settings. Locked dialogs open but allow no data/document edits; locked settings dialogs are hidden. Without an API right, the command-line equivalent is unavailable.
- Example: page management rights revoked, page navigator dialog right revoked: user can browse the pages but cannot number or delete them.
**Acceptance:** Delete a group assigned to a user: refused.
