# Master Data, Symbol Editor, Forms, Plot Frames and Outline Editor

## Overview
This area covers the "master data" of Seized Schematic: the reusable assets created outside a project (symbol libraries, forms, plot frames, macros, outlines, parts data, function definitions and more), how they are stored in a pool, copied into projects, synchronized and optionally shared through a cloud service. It also specifies the dedicated editors that create these assets: the symbol editor, the form and plot frame editor and the outline editor. Forms define report layouts, plot frames define page frames and the row/column grid of schematic pages, symbols supply the graphics and logic of schematic functions, and outlines describe user-defined rails and NC-machinable shapes. These assets feed the schematic editor, report generation, parts management and 3D panel layout.

## Concepts and data model

| Entity | Key attributes | Notes |
|---|---|---|
| Master data pool | Directories per data type, grouped in named schemes; path variables | User-specific; editing of master data happens only here |
| Project master data | Project-local copies of symbol libraries, forms, plot frames, stored parts | Referenced by project objects; synchronized on demand or on open/save/restore |
| Scheme | Name, set of directories, optional cloud flag | Cloud schemes are read-only mirrors |
| Symbol library | File, grid, description, version, creator, symbol count, creation date, company code, workstation, employee short name | Holds unlimited symbols; protected libraries cannot be edited |
| Symbol | Library-unique number 0..32000, name, function definition, optional symbol-specific connection point logic, description, version, up to 10 variants | Properties shared by all variants; insertion point mandatory |
| Symbol variant | Letter A to H, contact image, connection-point representation | Same connection point count in all variants |
| Property arrangement | Named set of placed properties with display attributes | Stored per symbol and per variant; also used for outline definition points |
| Form | Form type, form handling (static or dynamic), orientation, rows, columns, column width, row height, many further properties | Individual XML file; type determines available placeholders and report types |
| Dynamic area | header, data header, data, data footer, footer, conditional | Each kind at most once, only height used |
| Plot frame | Graphics, special texts, grid, start values, numbering formats, orientation/paper | Defines page structure |
| Outline | Type (extrusion or NC record generation), geometry, definition points, NC records | Type fixed at creation |

Shared rules:
- Master data are compared by file name case-insensitively; status values in comparison lists are newer, older, identical, only in source.
- Project copies are never edited directly; editors modify pool files and the project is refreshed by Complete/Update/Synchronize actions.
- Editors operate on a temporary page in the open project and require a project to be open because some properties come from project settings.
- Editing master data is governed by rights management.
- Placeholder and special text objects are evaluated only during report evaluation, never live.
- Only symbol libraries stored in the project can be selected in graphic assignments; a form used in a project without the needed library produces reports lacking those graphics.

## Requirements

### MD-001 Master data categories and storage model `[core]`
**Shall:** Seized Schematic shall treat all auxiliary data created outside a project but used inside it as "master data", kept in a user-configurable master data pool and copied into each project.
**Details:**
- Master data categories: symbols (in symbol libraries), plot frames, reporting forms, macros, basic projects (templates), foreign-language (translation) database, parts data including device definitions, function definitions, image files, DXF/DWG files, and the rights (permissions) database.
- Master data may be grouped per end customer / company (via directory schemes, see MD-004) to ease supplier relationships and data exchange.
- Each category lives in its own configurable directory.
- A project never links live to the pool. It stores its own copy (for example the symbol libraries inside the project database, plot frames inside the project directory). Inside the project, items reference that project copy, so a symbol used many times exists once in the project's library copy.
- Exceptions to the copy-and-reference rule: macros are broken up on insertion (see MD-010) and foreign-language texts are stored word by word in the schematic data.
- Master data can only be edited in the pool (symbol editor, form editor, plot frame editor, outline editor, macro and parts tools), never directly as project copies.
- Storage format: macros, forms and plot frames are individual XML text files; a symbol library is a directory-structured set of several binary files; parts data live in a parts database; projects keep an internal project parts database in addition to the general one.
- There is no automatic synchronization between individual master data files and the pool; every transfer is started manually so users can organize files in folders and copy, mail or update them freely.
- Individual master data files can be imported into a "documentation project" for documenting them (see MD-048).
**Acceptance:** Edit a symbol in the pool; the open project keeps using its old project copy until a synchronization is run.

### MD-002 Project master data synchronization settings `[core]`
**Shall:** Seized Schematic shall provide per-project settings controlling when project master data are synchronized with the master data pool.
**Details:**
- "Synchronize project master data when opening": when on, project master data are synchronized with the pool each time the project is opened, saved/backed up or restored; when off, nothing is synchronized automatically, regardless of the per-item flags below.
- Symbol libraries and forms are additionally only synchronized when their own per-item "Synchronize" flag is set (symbol libraries: project symbol library settings, MD-013; forms: output-to-pages settings, MD-011).
- "Synchronize plot frames": plot frames used in the project are synchronized on open/save/restore; requires the master switch above to be on.
- "Synchronize stored parts when opening": parts used in the project are compared with the parts database on open; if project parts are outdated, the user is prompted.
- "Standard plot frame": default plot frame for new pages, chosen from a list or a plot-frame selection dialog (page-management settings).
- File name comparison during all synchronization is case-insensitive (ABC.XYZ equals abc.xyz).
- Synchronization must not run while any master data editor is open.
**UI:** Project settings > Management > General (see MD-012), Management > Pages, Management > Symbol libraries, Reports > Output to pages.
**Acceptance:** With the master switch off and a newer pool symbol library flagged "Synchronize", opening the project leaves the project copy unchanged.

### MD-003 Directory settings and schemes `[core]`
**Shall:** Seized Schematic shall let each user define default directories for projects, parts, translations and each master data type, stored as named, switchable schemes.
**Details:**
- Settings are user-specific so each user manages a personal pool.
- A scheme is a named set of directory assignments; the user selects the active scheme from a list and can create/edit/delete schemes through an adjacent toolbar. Different schemes serve different companies or customers.
- Fields: Projects, Parts, Translation (data directories) and a group of master data directories (templates, symbols, forms, plot frames, macros, etc.). Each is edited with a folder-browse button; the installation default for projects is a program-folder subdirectory per company code.
- Every directory field accepts path variables; a popup action inserts one from a chooser. The chooser offers fewer variables here, since the master data path variables themselves (projects, macros, etc.) are defined by this dialog. Special variables: one for the master data root and one for the downloaded cloud master data root.
- The default directories appear as quick-access entries in the navigation area of every file-open/save dialog for that data type.
- When signed in to the cloud service, the scheme list also shows cloud schemes, marked with a "(Cloud)" name suffix. Cloud schemes are read-only: their directory fields are disabled.
- A local scheme can be uploaded to the cloud with a dedicated toolbar button (see MD-004).
- The dialog is reachable from user settings and from the "Directories" field of both synchronization dialogs.
**UI:** Dialog "Settings: Directories": scheme selector + toolbar, Projects/Parts/Translation path fields, master data path fields, upload button, insert-path-variable popup.
**Acceptance:** Create scheme B with a different symbols directory, switch to it, and the symbol-library open dialog starts in B's directory.

### MD-004 Cloud master data exchange `[later]`
**Shall:** Seized Schematic shall support exchanging master data schemes between users of one organization through an optional cloud service.
**Details:**
- Requires sign-in. Only master data (templates, symbols, forms, plot frames, macros, etc.) is transferred; projects, parts and translations contained in a scheme are excluded. Parts from the cloud can still be used as a parts database source.
- Upload: only a local scheme whose directories all lie under the master data root variable may be uploaded; UNC/network paths are not allowed. The first upload creates a cloud scheme with the same name plus the cloud suffix and creates matching cloud directories; later uploads overwrite those. Uploading a different local scheme never deletes existing cloud content; new directories are added and same-named content overwritten (possible when schemes share directories). Upload is one-directional.
- Download: every signed-in user of the organization sees the organization's cloud schemes. Selecting one, after a confirmation prompt, downloads all of it into a local cloud-data directory mirroring the cloud structure, available offline. Large downloads show progress in the status bar.
- Because the local mirror must stay identical in structure, cloud schemes are write-protected in the directory settings.
- Upload/download run in the background; work can continue, but the symbol libraries being transferred are locked meanwhile.
- Manual synchronization (MD-006) transfers differences in both directions. Files or directories manually copied below the local cloud-data directory are uploaded at the next manual synchronization.
- On program start, the cloud is checked for newer master data; if found, a message offers: download now, or open the synchronization dialog first.
- Typical flow: user 1 uploads local scheme "Test"; user 2 downloads "Test (cloud)", edits locally, synchronizes both ways; user 1's later changes require re-uploading "Test", which overwrites the cloud scheme, and user 2 re-downloads or synchronizes.
**Acceptance:** Upload a scheme containing a UNC path; the upload is refused.

### MD-005 Preview images for master data `[ext]`
**Shall:** Seized Schematic shall generate and store preview images for forms, plot frames, macros and symbols.
**Details:**
- Previews are used by the OS file-manager preview pane and by the cloud features.
- Previews are created automatically when: a macro is saved; an edited form, plot frame or symbol library is closed in its editor; a project that was not opened read-only is closed.
- Older or user-created master data without previews can get them by: the "Generate preview images" command (choose a master data directory); a check at program start (if enabled) that prompts and then opens the generate dialog; and a prompt during cloud upload or cloud synchronization when previews are missing.
- Generation runs as a background process.
- To render layers, symbols and user-defined properties correctly, a reference project supplies that information. The default reference project is a user setting; if none is set, the generate dialog pre-fills a sample project found in the installed master data.
- Settings dialog: a checkbox enabling a startup scan for master data lacking previews, and the reference project path (file chooser, path variables allowed).
- Generate dialog: master data directory (editable only when invoked by command; when invoked after startup it is fixed to the master data root or the last used directory), reference project (defaults to the setting, can be overridden). Both accept path variables.
**Acceptance:** Save a macro; a preview image exists next to it afterwards.

### MD-006 Cloud master data synchronization dialog `[later]`
**Shall:** Seized Schematic shall provide a dialog comparing local system master data with the selected cloud scheme and transferring chosen items in either direction.
**Details:**
- Opened from the master data tab or from the startup message "user-defined" choice. Startup message choices: Yes = download newer cloud data automatically (overwriting older local items, adding missing ones); User-defined = open the dialog; No = continue without sync.
- Shows the selected scheme (button to open directory settings to pick another).
- Two lists, local and cloud, each with columns Status (for example newer, identical, only in cloud), Name (file name without extension), Type (symbol library, title-page form, plot frame, ...), Modification date. Default sort by name; clicking a header sorts by that column, for example by type.
- Arrow buttons transfer the selected items (multi-select) downloaded or uploaded.
- Filter list (unfiltered by default, "not activated" turns off): show differences (items on both sides with status older/newer); local older; cloud older; extensions (only in cloud); local older plus extensions.
- Name comparison case-insensitive. Updated local pool data still has to be synchronized into each project afterwards.
**Acceptance:** Select a cloud-only item and transfer it; it appears in the local list with status identical.

### MD-007 System master data synchronization dialog `[core]`
**Shall:** Seized Schematic shall provide a dialog for updating the user's master data directories from the master data shipped with Seized Schematic and add-ons.
**Details:**
- Triggered at first start after installing a new version alongside an old one, at first start after installing an add-on with master data, and via the master data tab command.
- On first start, shipped data is copied automatically when the target does not yet have it. If existing data would be overwritten, a prompt gives: Yes = synchronize automatically (overwrite old, add missing); User-defined = open the dialog; No = skip.
- Elements: Directories selector (schemes, with button to open directory settings and create one); Source selector listing the data of every installed program variant/module; list of the user's system master data and list of shipped master data, each with Status (newer, identical, older, only in shipped data), Name, Type, Modification date, sorted by name by default and re-sortable per column; an arrow button copies selected shipped items (multi-select) into the user's system master data.
- Filter list: show differences; system master data older; shipped master data older; extensions (only in shipped data); system older plus extensions; "not activated" removes the filter.
- Update button menu for global actions: replace all older system items with newer shipped ones; add extensions; both.
- If an update would replace a newer item with an older one (judged by modification date), a message appears and the user may cancel.
- Name comparison case-insensitive. Projects must be synchronized separately to benefit (see MD-009).
**Acceptance:** Run the "extensions" global update; only items absent from the user's pool are copied.

### MD-008 Parts data synchronization `[core]`
**Shall:** Seized Schematic shall synchronize parts stored in a project with the parts database.
**Details:**
- Whenever a part is selected, its data is copied from the parts database into the project's internal parts store, even if the graphical component only holds a part number at that time.
- Precondition: a parts database is configured in the user parts settings.
- "Update current project": scans for outdated parts; where the database has newer data, project data is overwritten by it.
- "Synchronize parts" dialog: lists system parts and stored (project) parts; user multi-selects parts and transfers from database into the project. The reverse transfer is blocked to protect the database: for parts whose project version is newer, the per-part transfer button is disabled.
- "Complete current system" (Extras menu): parts that exist only in the project are created in the parts database.
- Extras also offers deletion of stored part properties from the project, and "Compare stored part" which opens a comparison of the properties of the stored part against the database part, with a "show only differences" toggle.
**Acceptance:** Project part older than database: Update overwrites it; project part newer: its transfer button is disabled.

### MD-009 Project master data synchronization commands `[core]`
**Shall:** Seized Schematic shall provide commands to complete, update and bidirectionally synchronize a project's master data against the pool.
**Details:**
- Preconditions: project open; no master data editor open.
- "Complete project": finds master data referenced in the project but not stored in it (for example after copying pages that reference other forms or plot frames) and copies them from the pool into the project. Result, including missing pool data or errors, goes to the system message log.
- "Update project": copies pool files that are newer over the corresponding project copies; edited forms, plot frames and symbols are not otherwise visible in the project. Results (such as no pool data available) are logged.
- "Synchronize project" dialog titled with the project name: two lists (project master data, system master data) with sortable columns (Type etc.); multi-select and transfer buttons for project-to-system and system-to-project; a global Update menu: project (replace all outdated project items with newer system ones) and system (replace all outdated system items with newer project ones). After each action a message reports how many files were updated, or that they were identical.
- Updating symbol libraries first checks compatibility (for example connection point designations); on incompatibility the process stops with a prompt.
- Missing master data that cannot be found in the pool produces a message.
- File name comparison case-insensitive.
**Acceptance:** Reference a form absent from the project, run Complete project; the form is copied in and a log entry written.

### MD-010 Macro master data handling `[core]`
**Shall:** Seized Schematic shall store macros as stand-alone files and handle their embedded parts, forms and plot frames on request.
**Details:**
- Macros are dissolved into ordinary elements when inserted; afterwards no distinction from manually drawn elements exists.
- All macro data are stored by reference except foreign-language texts.
- A macro remembers the names of the symbol libraries it was drawn with, so its preview uses the right libraries.
- Parts contained in a macro are not stored in the project automatically. The "Update" parts command later synchronizes them; this overwrites all other project parts with database data (warn the user). Selective sync is via the Synchronize parts dialog.
- Plot frames or forms contained in a macro are not stored automatically; the "Complete" command finds and stores them.
- Macro files can be distributed independently (for example to end customers).
**Acceptance:** Insert a macro containing a part; the part is absent from the project parts store until Update is run.

### MD-011 Form settings in output-to-pages `[core]`
**Shall:** Seized Schematic shall let users choose, per report type, the form used for output to pages and store it in the project.
**Details:**
- Project settings > Reports > Output to pages: per report type a Form list with a browse button opening a form chooser whose file-type filter shows only form types valid for that report type.
- Further per-form settings (including the per-form Synchronize flag) are edited there; confirming stores the form in the project with the new settings.
**UI:** Settings: Output to pages dialog.
**Acceptance:** Choose a form for the terminal report; after OK it is present in the project's form store.

### MD-012 Project-level management settings: macros standard `[core]`
**Shall:** Seized Schematic shall let users choose which company standard or standard drives macro selection and macro generation.
**Details:**
- Preferred standards for inserting schematic macros: a "Company standard" text field and a "Standard" list (for example IEC). If a part has a schematic macro stored for the named company standard it is used; otherwise the macro stored for the selected standard; otherwise the part's default schematic macro. When both are set and both macros exist, the company standard wins. Applies to nearly every action that inserts or places devices or macros.
- Standard for generating schematic macros (editable only in a macro project): either a company standard text or a standard, never both; the value is written into the macro box properties "macro company standard" / "macro standard" of every generated schematic macro, enabling filtering in the insert center when inserting into other projects.
**UI:** Project settings > Management > General with the three master-data checkboxes of MD-002 and the two standards groups.
**Acceptance:** Part has IEC and company-standard macros; both settings given; the company-standard macro is inserted.

### MD-013 Project symbol library settings `[core]`
**Shall:** Seized Schematic shall let users add symbol libraries to a project and configure their naming prefix and default variant.
**Details:**
- Only symbols from libraries stored in the project appear in insert-center symbol selection; libraries are identified by name without path.
- Libraries are referenced by: the project settings list; libraries opened or created in the symbol editor; libraries named in form graphic assignments (index, property/value, function definition to graphic).
- Table columns: Synchronize flag (auto-sync on open if the master switch is on); Preceding sign (prefix letter distinguishing libraries; default suggestion is the first letter of the library name; a list-view option "Name with preceding sign" shows prefix + colon + symbol name, for example I:SL for a library prefixed I); Symbol library (browse to replace with a compatible library or to add a new one in an empty row); Default variant (list; becomes the default standard variant of the library's symbols, overridable per symbol in symbol properties).
- Delete (toolbar) removes an unused library; if its symbols are in use the user is prompted.
- Dialog reachable from project settings and from the symbol editor popup "Settings" after opening a library or symbol.
**Acceptance:** Set prefix I for library IEC_Symbol; the symbol list column shows I:SL for its contact symbol.

### MD-014 Symbol editor concept and prerequisites `[core]`
**Shall:** Seized Schematic shall provide a symbol editor for creating and maintaining the graphical symbols that represent functions in schematics.
**Details:**
- A symbol carries graphics, connection points, symbol group (category) assignment and logic (function definition). Relation symbol/function: a symbol may represent no function (angle, T-node), exactly one function (NO or NC contact), several functions (motor protection breaker, triple fuse) or just a part of a function (device connection point, change-over contact hook).
- A symbol library holds any number of symbols. Only the symbol being edited is opened and saved, never the whole library, to reduce conflicts when several users share a library.
- Differences from the schematic editor: inserted symbols are dissolved (no referencing symbols inside the symbol editor); only the standard layers are usable, so elements arriving on other layers (from macros, DXF/DWG, clipboard) must be adjusted.
- Some symbol and library properties derive from project settings, therefore the symbol editor can only be used while a project is open.
- Editing symbols and libraries is governed by the rights management (permissions) system.
- Line properties (type, width, color) and the display of connection point designation/description come from the layer settings for "symbol graphic" and "property placement".
- The grid is stored in the library properties and applies to all symbols of that library.
- The insertion point of a symbol can be moved but not deleted; it is the anchor held by the cursor during placement and determines the symbol position and cross-reference position.
- Symbols of an open library can be browsed sequentially with next/previous page commands (page keys); the same variant chosen at selection time is shown for each, and if a symbol lacks that variant a blank page with a "variant does not exist" note is shown.
- Each opened symbol appears in its own editor window; clipboard transfers between them.
**Acceptance:** With no project open the symbol editor commands are disabled.

### MD-015 Symbol library lifecycle: create, open, close, reorganize `[core]`
**Shall:** Seized Schematic shall let users create, open, close and compact symbol libraries.
**Details:**
- Create: choose location (default directory shortcut) and a file name (preset "New symbol library"); confirm overwrite if the name exists; then fill the library properties dialog (MD-016). The new library becomes an open library. Company code, workstation number and the employee's short name are read from system/user settings and stored in the library.
- Open: multi-select libraries, then pick symbols from the symbol selection dialog (MD-017); each chosen symbol opens separately. Some libraries (for example the special-purpose symbol library) are protected; opening them gives a message and aborts.
- Close: if several libraries are open, choose which in a selection dialog; with only one open it closes immediately. Unsaved symbol changes prompt for saving; cancelling the save of any symbol aborts closing of that library.
- Reorganize: the user picks a library; it is compacted, permanently removing deleted data from the project database and shrinking it.
- Libraries are assigned to projects via the project symbol library settings (MD-013); assigned libraries are stored in the project.
- A project can hold any number of libraries.
**Acceptance:** Close a library with a modified open symbol and cancel the save prompt; the library remains open.

### MD-016 Symbol library properties, import/export, documentation, scaling `[core]`
**Shall:** Seized Schematic shall provide library-level properties, exchange files, documentation output and a copy-and-scale function.
**Details:**
- Properties dialog (on creation and via a "Properties" command; choose the library if several are open): property name/value list shown per category. Read-only values include creator, number of symbols and creation date; editable ones include library description and version. Value-field popup menus depend on the field type (date, integer, multilingual text).
- Import library: choose an exchange file (one at a time), then a destination folder and file name; the library becomes editable in the current project. Drag-and-drop of the exchange file onto the page navigator of the project also imports.
- Export library: choose one library, then target folder and file name; produces an exchange file.
- Documentation: a "symbol overview" report (index of symbols of a library) can be generated in the original or a separate project; in a separate project plot frames and texts may be edited, but symbols cannot. Preconditions: a project is open, the symbol editor is closed, and a form is chosen for report type "symbol overview" with page settings. Flow in the report dialog: add new report of that type; choose output format and source project; optional "manual selection" opens a library chooser; then sorting/filter/page-break scheme dialog; then page settings. Result appears as a tree entry "Symbol overview" with libraries below; pages go into the target project. A form property "output only used symbols" restricts the overview to symbols used in the project. Generation time grows with library size.
- Copy-and-scale library dialog: source library (read-only, path variables allowed), source grid (read-only, mm), target library (new name or existing library chosen by browsing, path variables allowed), target grid dimension (mm). Group "Free texts and property placements": (a) do not scale (1:1), other fields disabled; (b) scale by an integer factor greater than 0; (c) optional rounding of scaled texts/placements to standard units, unit mm or inch.
**UI:** Dialogs: library properties; import/export file chooser; copy-and-scale library.
**Acceptance:** Scale a library with grid 4 mm to 2 mm and text factor 2; text placements in the target are doubled.

### MD-017 Opening, selecting and filtering symbols `[core]`
**Shall:** Seized Schematic shall provide a symbol selection dialog to find and open symbols from open libraries.
**Details:**
- Multi-select symbols to open; each opens in a separate window on its first available variant.
- Filter: a filter selector with an edit button to choose or create filter criteria; a direct-entry field in the list jumps to and selects the first symbol matching the typed characters after each keystroke.
- Tree view popup "Function-oriented": groups by functional category (for example coils and contacts, signal devices) instead of by library.
- List view popup "Configure representation": choose and order the displayed symbol properties. List view popup "Name with preceding sign" adds the prefix column (see MD-013).
- The preview in the dialog allows picking which variant to show.
**Acceptance:** Typing "NO" in direct entry selects the first symbol whose name begins with it.

### MD-018 Creating symbols and symbol properties `[core]`
**Shall:** Seized Schematic shall support creating new symbols in an open library with a defined number, name, logic and design.
**Details:**
- Flow: choose the target library if several are open; choose the first variant to create; fill the symbol properties dialog; open the empty editor showing a non-deletable but movable circle for the future insertion point; draw lines, rectangles, circles etc.; place connection points (MD-020) in four directions; define default placed properties (MD-021); close the editor and confirm to store the symbol.
- Symbol properties dialog fields: symbol number (position in the library, internal for reports, unique per library; assignable from a list of unused numbers; first number offered in an empty library is 0; range 0 to 32000, negatives and values above the maximum rejected); symbol name (usually starts with device identifier letters, any length, drop-down lists existing names); function definition (browse to the function definition selector); connection point count (enabled only when the chosen function definition is of a "variable" kind); "Logic" button; property list by category with read-only values (creator, last editor, creation date) and editable ones (symbol description, version).
- Logic button opens a connection point logic dialog showing connection point data of the chosen function definition and allowing symbol-specific adaptation. Changing the function definition replaces the symbol-specific data with that of the new definition. When a symbol is placed, symbol-specific connection point data override the function's data if they differ, enabling special logic for particular symbols.
- Symbol properties apply to all variants.
- Properties reachable later via the symbol's "Properties" popup in the page navigator; a "Settings" category lists per-variant "default property arrangement" entries.
- Connection point direction can be toggled while placing (control key with mouse movement) or rotated counter-clockwise through directions with the tab key.
**Acceptance:** Entering symbol number 32001 is rejected.

### MD-019 Symbol variants `[core]`
**Shall:** Seized Schematic shall support up to ten graphical variants per symbol that share data and logic.
**Details:**
- Variants: A through H (eight), plus one contact-image variant and one variant used when the symbol is drawn as a connection point. All variants share properties, behavior and function and must have the same number of connection points; they differ only in graphics and connection point layout.
- New variant: choose the target variant among those not yet existing; choose the source variant among existing ones; rotate by a chosen angle; options "flip graphic across the Y axis (through the origin)", "rotate connection point designation", "rotate placed properties". The variant opens on a new page named library;symbol name:symbol number;variant letter, and the editor toolbar gets a button for it. The command is disabled once all variants exist.
- Delete variant: with the variant's view active, a command in the Edit tab deletes it after confirmation.
- Toggle: variant buttons in the view command group (default variant A); prompt to save if the current page has unsaved changes.
- Paging through symbols keeps the active variant; missing variant displays a blank page with a note. Example: symbol 1 has A,B,C,D; symbol 2 A,B,D; symbol 3 A,C,D; with C active, paging shows C, "not available", C.
- Export of a symbol includes all its variants.
- Default variant per library is set in project symbol library settings (MD-013), overridable per symbol.
**Acceptance:** Create variant B from A rotated 90 degrees with flip; connection point count equals A's.

### MD-020 Symbol connection points `[core]`
**Shall:** Seized Schematic shall let users place, describe and number the connection points of a symbol.
**Details:**
- Insert via the logic insert menu: connection point at top, bottom, right or left (direction). Double-click an existing one to edit.
- Connection point dialog: property placement list for connection point designation and for connection point description; each has a non-rotated and a rotated placement (rotated variant for newer DIN practice), multiple/block selection allowed; connection point number; for a selected property, display attributes are editable at levels Format, Text box, Alignment box, Value/unit, Position (see MD-021 display attributes). Rotated vs non-rotated display toggles from the view menu.
- Numbering dialog: sequence option "horizontal/vertical" meaning top-to-bottom then left-to-right, or "vertical/horizontal" meaning left-to-right then top-to-bottom.
- Connection points must not overlap; overlapping ones are corrected by the system.
- The connection point graphic indicates direction but is not a permanent part of the symbol graphics.
- On closing, connection numbers are renumbered ascending from 1; numbers beyond the count of placed points are overwritten.
- "Properties as numbers" view command shows property placements as numbers for clarity, and printing/PDF export then output the numbers instead of texts.
**Acceptance:** Number a symbol with 4 points top-to-bottom/left-to-right and close; numbers are 1..4 without gaps.

### MD-021 Property placement, arrangements and contact image in symbols `[core]`
**Shall:** Seized Schematic shall let users define which properties are displayed with a symbol, and where, using named property arrangements.
**Details:**
- Property placement dialog (Edit tab, placed properties): select an arrangement from a list of predefined and user-created sets (stored by name on the symbol); tab "Components" selects properties placed and displayed with the symbol (connection point designation, description, device tag, function text, ...) with per-property display attributes in a table at levels Format, Text box, Alignment box, Value/unit, Position; tab "Contact image" decides whether a contact image shows: after creating one, choose alignment "in path" (below/right on page in the component's schematic path, depending on plot frame) or "on component" (next to the component); only the Position level is editable there.
- Arrangement chooser (view command): picks the active arrangement for display in the editor; its name shows in the title bar after the symbol info; each variant may have its own, also settable through the "default property arrangement for variant" symbol property.
- Edit arrangements dialog: create and delete arrangements (field-type-specific popup menus).
- Connection symbols (angles, T-nodes, double junctions) cannot hold property placements; existing ones are removed on save/close, including the automatic connection point description/designation placements.
- Display attributes of placed properties and contact image follow the common placed-property display settings of the application.
**Acceptance:** Place device tag on a coil symbol; add the same on an angle symbol; after closing the angle has none.

### MD-022 Importing, exporting and copying symbols `[core]`
**Shall:** Seized Schematic shall provide symbol-level import, export and copy.
**Details:**
- Import: choose target library if several open; choose one exchange file; symbol properties dialog defaults: number = next free, name = original name or "<name> (copy)" if already used, function definition = original's.
- Export: multi-select symbols, choose target directory; all variants are included; one file per symbol.
- Copy: multi-select symbols; dialog Target: library list; Number (default next free; list of free numbers); Name (default original name, or "<name> (copy)" when the target library already has it); Description; "With variants" checkbox (when off only the first existing variant is copied). Produces an exact copy and allows moving symbols between libraries.
**Acceptance:** Copy a symbol into its own library; default name carries the "(copy)" suffix.

### MD-023 Scaling symbol content `[core]`
**Shall:** Seized Schematic shall let users scale a selected part of a symbol by a factor.
**Details:**
- Pick two corners to define a selection frame (the rubber-band rectangle follows the cursor); the contained elements are highlighted; open the Scale dialog with the context action and enter a "scaling factor".
- Related: placing symbols and preventing renewed placement are covered in the schematic editing area.
**Acceptance:** Scale a selection by 2; its dimensions double relative to the selection base.

### MD-024 Symbol checking `[core]`
**Shall:** Seized Schematic shall check and auto-repair symbols when they are saved and on demand.
**Details:**
- Auto-corrected during editing: duplicate connection point numbers; overlapping connection points.
- Auto-corrected during checking: gaps in connection point numbers removed; referencing symbols dissolved; user-defined layers converted to the standard legacy layer for symbols.
- Reported only as messages: different number of connection points across variants; difference between connection point count of the symbol and of its function definition.
- Manual command "Check symbol" in the Edit tab with a confirmation prompt about quality; symbols are checked automatically when the editor is closed.
**Acceptance:** A symbol with variants of 2 and 3 connection points produces a message after check.

### MD-025 Form and plot frame editor concept `[core]`
**Shall:** Seized Schematic shall provide an editor for forms (report layouts) and plot frames (page frames), edited as master data.
**Details:**
- A form defines which properties a report outputs, in which order and layout: a list of fields positioned on a page plus the number of records per page. Field position and formatting come from predefined placeholders whose IDs are unique and grouped by functional area.
- Form types: function-related output lists (for example terminal diagram, cable diagram); overviews (bill of materials, table of contents); connection diagrams (for example terminal connection diagram).
- A plot frame defines the logical structure of schematic pages: it determines header, page size and the division into rows and columns. Assigning a plot frame to a page applies this.
- Forms and plot frames are individual files; a project must be open to edit them, but editing always changes the master data pool, not the project copy.
- Each opened form or plot frame gets a temporary page in the project, shown in its editor; closing the editor saves the item, closes it and deletes the temporary page.
- Composition: static elements (rectangles, lines, embedded bitmaps, text) edited like schematic objects (fill, move, line type, text direction, double-click for element properties); grouped objects must be ungrouped to edit parts. Macros and symbols can also be inserted: symbols and autoconnect lines turn into plain graphics (symbols without property texts; macros keep their property texts).
- Static elements do not influence evaluated data. Placeholder texts and special texts are filled with data by the program.
- A default template supplies initial properties for new forms and plot frames; no template question is asked, the standard one is always used.
- Clipboard rule: cut/copy/paste between editors of the same type keeps logic; across different editor types the content becomes simple graphics.
- Text dragged from an office application into the open form is inserted as text; existing form files dragged onto the project page navigator are added.
**Acceptance:** Close the form editor; the temporary page disappears and the form file is saved in the pool.

### MD-026 Placeholder texts and special texts: categories `[core]`
**Shall:** Seized Schematic shall offer three families of fillable text objects in forms and plot frames.
**Details:**
- Form-type-specific placeholders (for example saddle/wire jumpers in terminal diagrams, shields and cable definition lines in terminal connection diagrams): replaced during report evaluation by values of the reported objects (devices, pages, symbols).
- Special texts: project and page properties that are filled when inserted.
- Row and column texts for plot frames: show the grid numbers.
- Line break rule: if a placeholder has no alignment box, or has one with the "Remove breaks" border option set, line breaks in the value are filtered out in reports.
- Placeholders are evaluated and multiplied for each reported object at an offset given by column width (X) and row height (Y); they are filled only during report evaluation, not updated live.
**Acceptance:** Value containing a line break in a placeholder without alignment box appears on one line.

### MD-027 Next forms `[core]`
**Shall:** Seized Schematic shall let a form chain a second form so that two forms produce one combined report block.
**Details:**
- Supported for report types such as device tag list, cable assignment diagram, terminal-strip overview. A form may contain an "insertion point of next form" marker (several allowed; sequence follows graphic order). The next form is output at that point, on the same page or a following page. All pages generated for one form name make a report block.
- At the marker the user sets the report type and form of the next form and optional filter and sort criteria for scope and ordering.
- Generated pages take report type/page type from the main form; the next report is merely referenced on the page like a nested report; insertion points inside a next form are ignored.
- Allowed next-form report types per main form type: summarized parts list and parts list for nearly all; same type again for cable diagram, terminal diagram, PLC diagram, plug diagram and pre-planning object/structure plans; additional special: terminal overview for terminal line-up diagram, terminal line-up diagram for terminal diagram; assembly/module overview allows only parts list; pre-planning planning object plan and structure segment plan allow only same type. Main forms with the summarized/parts-list pair: device tag list, cable assignment diagram, cable overview, terminal-strip overview, PLC card overview, plug overview, connection list, routing path list, routed cables/connections, planning object overview.
- Insertion dialog: see MD-040.
**Acceptance:** A cable assignment form with a summarized-parts-list next form outputs the list at the marker.

### MD-028 Dynamic forms and dynamic areas `[core]`
**Shall:** Seized Schematic shall support static and dynamic forms selected by a "form handling" property.
**Details:**
- Static: graphics identical on every page; constant row height. Dynamic: graphics are dynamic, dynamic areas are allowed, row height may adapt (property "adapt row height dynamically"), and reports of several functions may be combined on one page.
- Dynamic areas (inserted in the editor): header; data header area; data area; data footer area; footer. For all areas only the height is used, not the drawn width. Reporting starts at the position of the first area insertion point (deleting a header without moving the data area makes reporting start at the data area position). Each area type may occur only once per form; a duplicate yields a message and is ignored.
- Maximum evaluation range per page: number of rows x row height (mm) gives a hidden break line measured from the end of the header (for example 20 x 10 mm = 200 mm).
- Header: repeated for each reported device; with the "Combine" option in output-to-pages settings several functions share a page and the header repeats at the page start and before the next function. Normally used for function-related reports (terminal diagrams), not for overviews. "Reuse header for new column": repeat in each new column, otherwise only in the first column and later columns show more data rows than the row count.
- Data header area: repeated per reported function by default; "reuse data header area for new column" turns it into a column header. Several are possible; "generate data headers for the first x sorting properties" together with the sort setting of the report template creates a header level per sort property (for example location under which terminal strips sit). "No line feed in data header area": output with the next data row instead of own row. To output per function designation only once, the report must be sorted by function designation.
- Data area: where the data are reported. With several columns and Combine, "use new column for each device" chooses whether each reported function starts a new column or data flow vertically.
- Data footer area: after the data area and before the next function (for example a closing line).
- Footer: once per page, after the last column when multi-column.
- Graphics and placeholders can also stand outside the areas; they print once per page, placeholders filled from the first header object (for example first terminal strip on the page).
- Row frames can be drawn as borders for every generated line.
**Acceptance:** Duplicate data area in a form produces a message and is ignored.

### MD-029 Conditional forms `[ext]`
**Shall:** Seized Schematic shall allow a dynamic main form to have conditional sub-forms chosen by filter conditions.
**Details:**
- Sub-forms must be the same form type as the main form. Available for all function-specific reports with a function filter except: forms documentation, device/cable/terminal/pin connection diagrams, plot frame documentation, revision overview, title page/cover sheet, cable assignment diagram.
- Only one level: sub-forms of sub-forms are ignored.
- For each reported object, the filters decide which sub-forms match; all matching are reported in dialog order, using only their dynamic areas; the main form keeps form properties, graphics outside areas and header areas. No match: the object is reported with the main form.
- Storing the main form in a project also stores its sub-forms; they are also considered in master data synchronization and compression.
- Filters report the selected properties (see conditions UI, MD-042).
**Acceptance:** Object matching two sub-forms gets both sub-form data blocks in dialog order.

### MD-030 Reporting direction of forms `[core]`
**Shall:** Seized Schematic shall let form properties control the direction in which a form is filled.
**Details:**
- "Form orientation" has values by row (all cells of a row, then next row) and by column (all cells of a column, then the next).
- Signs of "column width" and "row height" set the physical direction: positive/negative selects left-to-right vs right-to-left and top-to-bottom vs bottom-to-top. Eight combinations (four per orientation) are possible; by-row: width + / height + = top-to-bottom, left-to-right; width - / height + = top-to-bottom, right-to-left; width + / height - = bottom-to-top, left-to-right; both negative = bottom-to-top, right-to-left. By-column: width + with one sign of height gives left-to-right with top-to-bottom, the opposite height sign left-to-right with bottom-to-top; width negative gives the two right-to-left cases (exact sign pairing to be confirmed when implementing; reproduce by test fixtures).
- Example: terminal diagram, orientation by row, 4 columns, 12 rows, column width 90 mm, row height 8 mm, header reuse off: fill the first column top to bottom, then next column; break after 12 x 8 = 96 mm; with header reuse off the header appears only in the first column.
**Acceptance:** Form with 4 columns, 12 rows: 30 records fill columns 1 to 3 in order.

### MD-031 Cable assignment diagram forms `[core]`
**Shall:** Seized Schematic shall support forms for cable assignment diagrams drawn per standard cable type.
**Details:**
- The form holds a table of cable data and may include a drawn representation of the standard cable with end connections and shields; one form per standard cable; a dynamic form also works and a report per cable type is created.
- All cables using the same form output together as one report block; sorting applies within the block only.
- A summarized parts list can be added via the next-form insertion point, on the same page or later page. If tables do not fit, main form pages are all output first, then all next-form pages.
- Header data come from the graphically first cable. Cables are ordered by schematic sequence, with unplaced cables sorted by device tag at the end. Table columns: everything available in the cable overview (cable DT, source, target, connection count, ...), plus cable parts of product subgroup "source", "target" and all other subgroups.
- Summarized parts list placeholders: all normal summarized-parts-list placeholders plus "total cable length": per cable part, the sum of lengths of all cables in the report block carrying that part (each cable once), in the default cable length unit. A cable part is recognized by product group "Cables" with product subgroup "undefined".
**Acceptance:** Two cables with the same part, 3 m and 5 m: total cable length is 8 m.

### MD-032 Terminal and plug diagram forms: cable charts `[core]`
**Shall:** Seized Schematic shall support cable charts inside terminal and plug diagram forms.
**Details:**
- A cable chart shows which cable connection joins a terminal or pin to its target, sorted by cable. Typically two per form: external connection points on one side, internal on the other. Variants for form position A, B, C or D, or combined positions ("A and C", "B and D"); positions are entered on the terminal/pin connections.
- Structure: header (cable properties) and data area (connection properties). Header normally parallel to the data area; the form property "cable chart: header perpendicular to data area" turns it 90 degrees.
- Spacing is relative to the form orientation (positive = parallel, negative = opposite). Parallel header: only data-area spacing properties are needed and the header copies them. Perpendicular header: separate spacing properties for header and data area, separately per form position and external/internal.
- Placeholders: "cable chart header" (parallel) or header external / internal / via form position (perpendicular); data-area counterparts external / internal / via form position.
- A replacement character (set in project display/output settings) can stand for connection properties when only the fact of connection to a terminal/pin should show.
- Individual (non-cable) connections: shown if the "display all connections" option is set on the data-area placeholders. They fill the data area from the opposite end to cable connections (cables from the right start at the right column; individual ones from the left). When columns run out a new page starts. In the header, individual connections automatically show cross-section/diameter, unit and colour/number instead of cable type, with no extra placeholder; connection colour/number in data area; replacement character (for example "*") when used.
- Only individual connections that differ from the project default connection properties (cross-section, unit, colour/number, remark) are shown. If the data area shows colour/number then header automatically shows cross-section, unit and remark; connections with identical header values are merged into one column. If a replacement character is used, colour/number also appears in the header, and merging requires equal colour too.
- Worked example: defaults 4 mm2, BL, remark A. V1 equals defaults and is hidden; V4 to V6 (0.5, GN/BU, same remark) merge into one column; with replacement character, V5+V6 merge while V4 stays separate because of colour.
**Acceptance:** Individual connection identical to project defaults does not appear in the chart.

### MD-033 Connection diagram forms `[core]`
**Shall:** Seized Schematic shall support connection diagram forms that list the target of each connection point, optionally multi-step.
**Details:**
- Connection point owner examples: a terminal in a strip, a pin in a plug. Targets can be traced through terminals and further devices.
- Terminals/pins: targets via internal and external connection points. Other devices: via the connection point logic property "target tracking (PLC) to". Tracking stops when a device is met again (so PE terminals not jumpered are not repeated).
- Any number of steps; placeholder texts exist only for steps 1 to 3; further steps reuse the first step's placeholders duplicated as needed.
- Form properties: number of steps internal / external with interval between steps internal / external (same spacing for all levels); "display all targets" (all targets to the first step, only first targets afterwards; targets in a row only if same device and adjacent in the graphic; several targets drawn as an oblique line; when off, only the first target); targets in table form internal / external; "output only connected connection points at targets" (applies to targets only; evaluated devices, cables, strips and plugs still listed; for a terminal connection diagram of a motor target, only connected connection points); "target tracking across all devices" (continues through any devices using the tracking property; implies the connected-only option; last target is the first device without transfer connection points; off = tracking only across terminals/pins, ends at normal devices); "output only connected connection points" for device connection diagrams only (only connected points of the reported device).
- Related fixed graphics/forks: see MD-045.
**Acceptance:** With tracking across all devices on, a chain terminal-switch-motor yields the motor as last target.

### MD-034 GOST-compliant path numbering `[ext]`
**Shall:** Seized Schematic shall support plot frames with right-to-left numeric column numbering and bottom-to-top alphanumeric row numbering.
**Details:**
- Plot frame properties "inverse column numbering" (right to left) and "inverse row numbering" (bottom to top); "project by project" numbering across pages numbers only the vertical path numbering continuously, while alphanumeric items restart on each page at the start value.
- Prerequisites: both reporting-direction settings must be vertical; the special DT adoption property "search direction conforming to GOST" must be set; row and column numbering formats must be "numeric" or "alphanumeric".
**Acceptance:** Inverse column numbering shows column 1 at the right edge.

### MD-035 Creating, editing and copying forms `[core]`
**Shall:** Seized Schematic shall let users create, open, edit and copy form files.
**Details:**
- New: choose directory (default form directory per company code or user setting) and file name; file type selects form type (table of contents, cable diagram, etc.); the form properties dialog opens (type can still change); on OK the file is stored with an extension depending on form type.
- Edit: insert graphics (rectangle, line etc.), text, image files (for example a logo in footer); double-click for element properties; insert placeholder texts and special texts (see MD-036/MD-037).
- Form properties: via the page navigator "Properties" popup, with a toolbar button to add further properties from a property selection dialog; most properties are available but should match the form handling mode (dynamic-only properties are meaningless for static forms). See MD-038.
- Copy: pick a form (single selection), then choose target location and name; the copy is opened for editing; all content is copied.
**Acceptance:** Copy a form under a new name; the copy opens and the original is unchanged.

### MD-036 Placeholder texts: inserting, editing and selection `[core]`
**Shall:** Seized Schematic shall let users place placeholder texts in forms and choose, per placeholder, the property that fills it.
**Details:**
- Insert via the forms insert menu "placeholder text": a properties dialog with tabs Placement and Format opens; the Placement tab's property field opens the placeholder selection dialog; after choosing a property and setting format, the object hangs on the cursor and can be placed repeatedly until cancelled. Double-click to revise later; multi-selection through the properties context action.
- Placeholder selection dialog (titled by form type): element list (for function-related reports split into "header object" and "data object" lists; for others such as table of contents, "page properties" etc.), property list on the right, category drop-down to limit sub-properties (for example only revision properties), and a find field filtering by property names and set values (no AND/OR operators, no wildcards; clearing the field resets). Some elements are indexable (for example part source): the index counts parts that are present in order, not the line number (parts on lines 1 and 20 are indexes 1 and 2).
- Placement tab: property currently assigned (browse to replace); "Properties formatted/calculated" (opens the property format dialog to define formatting and calculations per line); "Action" (name of a customer-specific extension action assigned to the placeholder).
- The same Placement tab serves special texts in the schematic, form, plot frame and symbol editors.
- Line break rule as in MD-026.
**UI:** Dialogs: properties (placeholder text), placeholder selection, format property.
**Acceptance:** Filter text "rev" in the find field shows only matching properties.

### MD-037 Special texts in forms and plot frames `[core]`
**Shall:** Seized Schematic shall support special texts bound to project, page, form or plot frame properties and, in plot frames, row and column texts.
**Details:**
- Project/page special text: choose the property in a property selection dialog (optionally narrowed by category); the object hangs on the cursor for repeated placement; the last chosen property and settings are remembered and suggested again; editable by double-click.
- Form/plot-frame property special texts: formattable property placements limited to properties permitted for that form/plot frame type; inserted via the editor's own "special text" command.
- Plot frames additionally: "insert column text" and "insert row text" with format set in the Format tab. A command "place column and row text again" deletes all placed column/row texts and places new ones exactly at the edges of the defined columns and rows using the last formatting.
**Acceptance:** Re-place command on a 3-column, 3-row frame leaves exactly 3 column and 3 row texts on the edges.

### MD-038 Form properties dialog and automatic form behaviours `[core]`
**Shall:** Seized Schematic shall provide a form properties dialog with form type and a property list, including settings for generated headings and automatic page descriptions.
**Details:**
- Opened automatically on creating a form; reachable later via "Properties" on the form in the page navigator.
- Form type list (terminal connection diagram, table of contents, order list, ...). The type determines the set of available placeholder fields and which forms are offered for a given report type in the report dialog (for example only device-tag-list forms for a device tag list).
- Property name/value list with category filter; some values fixed (company code, modification date), others editable (description, version). Add properties with a toolbar button via a property selection dialog. Value-field popups depend on field type. Values may be typed, picked from a drop-down of template values or set via a sub-dialog.
- "Generate data headers for the first x sorting properties": 0 none; 1 first sort property triggers a new heading; 2 first and second; 3 first, second, third; any integer x similarly. Example: sort scheme "function designation + location designation + DT" with value 1 creates a new heading for each function designation while data below stay sorted by location and DT.
- "Format for automatic page description" dialog: lists of available and selected format elements with move right/left and up/down buttons (single selection only); the "separator between header objects" element cannot be moved and is always appended at the end. Elements: page type/form type, form properties (with property and index), name of header object (with length), other properties of header object, name of first data object, name of last data object, separator (with length), separator between header objects. The result, concatenated, is the automatically assigned page description (name, description, function designation ...) when reports are generated. Stored textually as a list of element codes with parameters separated by a bar character; implementations may use their own serialisation.
- Assignment properties (index/function definition/property to graphic) are edited here via sub-dialogs (MD-041).
**Acceptance:** Value 1 for data headers with function designation sort yields one heading per function designation.

### MD-039 Placing dynamic areas and assigning objects `[core]`
**Shall:** Seized Schematic shall let users draw dynamic area rectangles in a dynamic form and bind placeholders to them.
**Details:**
- Insert-menu commands: header, data header area, data area, data footer area, footer. The rectangle hangs on the cursor; click start and end point; a label of the area type appears at its upper left.
- Add placeholder texts to an area through the placeholder dialog, or double-click the area graphic to open a dynamic-area dialog listing all assigned placeholders in a table in a "placeholder texts" tab.
- Composition order follows form orientation: by row, areas are composed from lower left to upper left; by column, from lower right to lower left (header, data area, footer in that order).
- Placeholders outside an area can be assigned to it: select the placeholders, then the area, context action "assign objects to area"; "select associated objects" displays the assignment.
- Mark commands (Edit tab, form group) highlight all elements belonging to header, footer, data area, data footer or data header area as an ordinary selection (can then be deleted, copied, moved).
- If several areas of one kind exist only one is used.
- Dynamic forms are identified by the value "dynamic" of the form handling property.
**Acceptance:** Select "assign objects to area" then "select associated objects"; the same placeholders highlight.

### MD-041 Graphic assignments and inserting form graphics `[core]`
**Shall:** Seized Schematic shall allow placeholders in forms and plot frames to be replaced by symbol graphics chosen by index, function definition or property value.
**Details:**
- Three assignment form properties, each an editable table where only symbols of libraries stored in the project are selectable; each row selects a symbol and one of its existing variants (variant shown as a list); library and description fill automatically.
- Index to graphic (indexes 1 to 100): row fields index (default next highest), symbol name (from symbol selection), library, description, variant. Used for example to show a fixed graphic in the data area of a terminal diagram.
- Property/value to graphic (property slots 1 to 10; also in plot frames): fields category/property (property selection dialog), value, symbol, library, description, variant. A graphic is shown when the property equals the value (wildcards such as "A*" occur in practice).
- Function definition to graphic: fields function definition (function definition selector fills category, group, description), symbol, library, description, variant; for example terminal symbols depending on terminal type.
- Using them: place the matching "assignment ... to graphic [n]" placeholder from the placeholder dialog; in the report, the placeholder is replaced by the assigned symbol (by index n, by the function definition of the reported function, or by the value of the chosen property, for example the two "graphical display in reports" properties of terminals).
- Report types such as terminal diagram, terminal line-up and terminal connection diagram additionally have dedicated graphic properties for jumper graphics (saddle, insertable and wire jumpers, internal wire jumpers, ...) used by their placeholders.
- Libraries referenced by these assignments count as referenced libraries of the project (MD-013).
- Serialised as lists of tuples (index/key, library, symbol number, variant); implementation-defined.
**Acceptance:** Index 2 mapped to a symbol; a placeholder for index 2 renders that symbol.

### MD-043 Summarized parts lists in forms `[core]`
**Shall:** Seized Schematic shall provide a summarized parts list form type that consolidates all parts and supports packaging-unit calculation.
**Details:**
- Covers every part referenced anywhere in the project, parts sitting at part definition points, and all part placements lacking a part. Identical parts are merged. Parts with quantity 0 are normally also output; use a filter to avoid that.
- Multilingual properties: without a format they are never merged; with a format they are merged when output in a single language (default) but not when the language setting is "all displayed languages".
- Packaging-unit count: requires a valid quantity/packaging value in the parts data. Build a calculated placeholder: total amount (number of units) of the part reference divided by quantity/packaging, plus the number 0.4999, with 0 decimal places and variable decimals off, so that results round up (7 lamps, packs of 5: 7/5+0.4999 = 1.8999 rounds to 2).
- Formula is built in the property format dialog from format elements: placeholder text, operators, number.
**Acceptance:** 7 items, pack size 5 yields 2 packages.

### MD-044 Checking forms and editor display aids `[core]`
**Shall:** Seized Schematic shall let users validate a form at any time and shall offer view aids for forms and plot frames.
**Details:**
- Check form (Edit tab, form group, "other"): after confirming, resulting system messages are shown and can be saved to a log file (choose folder and name) for printing. Checking also runs automatically during editing, for example for correct use of dynamic areas.
- Hide placeholders toggle: temporarily hides placeholder texts for easier graphic editing.
- "Properties as numbers": shows property texts as internal numbers; also applies to print and PDF export while on; toggled again to return to text.
- Schematic paths toggle: draws the path (row/column) division as lines.
**Acceptance:** Enable "properties as numbers" and export to PDF; numbers appear.

### MD-046 Plot frames: create, edit, properties, copy `[core]`
**Shall:** Seized Schematic shall let users create, edit, configure and copy plot frame files.
**Details:**
- New: choose location (default is a plot-frames directory per company code or the user setting) and name; the plot frame properties dialog opens with a category selector (list properties by category), values typed or chosen from presets; OK stores it and opens the plot frame editor. The origin is shown as a red circle, considered when zooming, not movable (same convention as outline and symbol editors).
- Edit: static elements (rectangles, lines, text, image files for e.g. a logo) like on schematic pages; "schematic paths" toggle shows the path division; text dragged from office applications is accepted; special texts including project/page properties and row/column texts (see MD-037).
- Properties: via navigator "Properties"; add further properties with a toolbar button and property selection dialog; result is visible immediately.
- Copy: pick a plot frame (single), choose destination and name; the copy opens for editing.
**Acceptance:** New plot frame shows an unmovable origin marker.

### MD-047 Plot frame path numbering and designations `[core]`
**Shall:** Seized Schematic shall number the columns and rows of plot frames according to configurable formats and allow updating them.
**Details:**
- Project setting (Management > Pages) "path numbering": page-specific, project-specific, or by structure identifier. Page-specific restarts at the start value on every page; project-specific counts continuously through all pages (all pages, unless the plot frame property "show column designation on non-logical pages" is on).
- Plot frame properties (settings category): start value (column), default left to right, from 0; start value (row), default top to bottom, from 0; column numbering format and row numbering format (no format hides the numbers); page orientation / paper format (landscape or portrait) determines how the page is divided.
- Alphanumeric formats require a number in the start value, converted to letters: 0 and 1 show A, 2 shows B, 3 shows C, ...
- "Update path designations" command (placed by the user into a custom command group) refreshes designations of a page that has a plot frame per the settings.
- GOST variant: see MD-034.
**Acceptance:** Alphanumeric row format, start value 2: first row labelled B.

### MD-048 Documenting forms and plot frames `[ext]`
**Shall:** Seized Schematic shall provide reports "forms documentation" and "plot frame documentation" listing all forms or plot frames of a project, usable in documentation projects.
**Details:**
- Preconditions: project open; a form chosen for the report type in output-to-pages settings together with page settings.
- Flow: reports generate command; add the report if absent; choose the report type and the source project; settings dialog for the pages; generation (can take time); pages go to the target project; the report tree gets a level for the documentation with its pages.
- The documentation includes a table of contents and can carry change information.
**Acceptance:** Generate plot frame documentation; a page for each used plot frame appears in the target project.

### MD-040 Insertion point of next form dialog `[core]`
**Shall:** Seized Schematic shall provide a dialog to configure a next-form insertion marker.
**Details:**
- Reached by placing the marker from the forms insert menu in an opened or newly created form.
- Fields in a property/value table: Report type (list limited by the main form type, see MD-027; changing it clears Form, Filter, Sorting and New page settings); Form (pick from list or browse; for example cable data in the main form and the parts in the next form); Filter and Sorting (each opens the same filter/sorting dialogs and schemes as ordinary report generation of that type; for function-related types they apply to functions); New page.
- New page on: main report is produced first, then the next form's report starts on a new page. Off: the second report is inserted directly at the marker on the first page.
**Acceptance:** Switching the report type from parts list to summarized parts list resets the chosen form.

### MD-042 Conditional areas and conditional forms: dialogs `[ext]`
**Shall:** Seized Schematic shall support conditional areas in dynamic forms and a dialog assigning conditional sub-forms to filter criteria.
**Details:**
- Conditional area (a rectangle with graphics and placeholders): Conditions tab fields: "if property is changed" (opens the change-of-property dialog; for example draw a thick line before the next device tag whenever the displayed DT changes; connection-list forms also offer block properties here to output a blank line when a block property changes); "when switching objects" (area reported at each object change, for example a grey bar before every terminal); "at first start of column / at every start of column / at every end of column / at last end of column" (in combined reports first start and last end refer to the reported object, e.g. a terminal strip); "after every n-th line" (line interval); "adjust height" (scale the area to the height of the previous data row).
- Change-of-property dialog: a list of properties (added through a property selection dialog) whose change triggers the conditional area or the data header; the same dialog backs the form property "regenerate header after change".
- Conditional forms dialog (opened from the placed conditional-form symbol): list grouped by filter criteria (forms sharing identical criteria form a group separated by lines); "new" adds a form via the form chooser limited to the main form's file type; filter table rows are AND-combined; the value column accepts wildcards (* and ?), semicolon-separated alternatives mean OR, selection dialogs for some properties (for example structure identifier values present in the project), and in directory-type fields a * wildcard includes subdirectories.
**Acceptance:** Two filter rows (AND) and a semicolon list in one cell (OR) select the expected objects.

### MD-045 Form graphics functions: generated graphics, text and alignment boxes, forks, cable lines `[core]`
**Shall:** Seized Schematic shall support graphics in report tables beyond plain text: generated jumper graphics, symbol graphics, text boxes, alignment boxes, connection forks, cable lines and fixed graphics.
**Details:**
- Generated graphics (only in terminal diagram, terminal line-up diagram, terminal connection diagram): jumper graphics. Specific placeholders are placed where the base of the jumper "legs" is to sit (terminal element, properties for saddle jumper graphics incl. external/internal and saddle slot 3 to 5 variants; slot 1 uses the internal and slot 2 the external property). In a first pass these placeholders carry jumper data; a second pass replaces them by the matching graphic, whose look is controlled by placeholder properties and some form properties.
- Symbol graphics: usable in any diagram; a placeholder is replaced by the graphical symbol or item reference via the "symbol graphic" property, always taking exactly the graphic of the indirectly referenced item.
- Possible graphics in terminal connection diagrams: any fixed graphic (for example screw symbols); variable graphics per record (PE/PEN terminal types); generated graphics for cable lines, device boxes and connection forks; symbol graphics. Scaling, size limits and orientation are set on the alignment box level of the Format tab; two more text alignment settings are on the text box level.
- Dynamic text boxes: text wraps in a box of defined width; breaks occur only at spaces and after hyphens (and at manual line breaks); words are split inside only if a hyphen was inserted; if wrapping at separators is disabled, a different break rule is used. Multi-line text in forms uses the alignment-box options on the Format tab.
- Fixed graphics in connection diagrams: insert the "assignment: index to graphic" placeholder for the element (terminal, cable connection...), then define index-to-symbol assignments (MD-041); the symbol of index n always appears.
- Connection forks: the connection graphic property as placeholder for internal/external cables; placeholder index = connection diagram level; the fork spans the alignment box, prong height follows font size, orientation follows form orientation; adjacent connections of neighbouring items are summarized into a double-ended fork with equal prong counts at both ends.
- Cable lines: the cable graphic property; placeholder index = level; extent from the alignment box; height 0 draws perpendicular to the connection, non-zero draws at an angle; adjacent connections of the same cable are summarized without changing the line length.
- Fork and cable line properties cannot be used in forms having both several columns and several rows.
**Acceptance:** Two adjacent connections of one cable are drawn as one cable line.

### MD-049 Placeholder summation, combination and repetition options `[core]`
**Shall:** Seized Schematic shall offer summation, row-combining and duplicate-suppression options for placeholder texts.
**Details:**
- Summation modes: none ("do not add up"), subtotal, subtotal + carry over, carry over, total. Availability by area: header: carry over (previous page) and total; data header area: carry over (from the previous data footer area); data area: none of the modes; data footer area: subtotal (from data header to data footer), subtotal + carry over, carry over, total; footer, freely positioned and in static forms: subtotal (current page), subtotal + carry over (current page plus previous page's carry), carry over, total. Placing a summation in an area where it is not allowed produces a message on closing the form and the setting resets to none.
- Examples: put total amount (units) with carry over in the data header: each page starts with the carried count; with total in the footer: the grand total appears on the last page. For a per-page current sum at each page end use "subtotal + carry over" in the footer; "total" yields a final total only.
- "Add up property in one row": when objects are combined in a line (via the "combine in a line by" form property), values of combined objects are summed; the data-area placeholders must also have it on for correct subtotals.
- "Replace identical text": identical consecutive texts are replaced by a configurable string from the project display/output settings (default "="); not available for tables of contents; for function texts the project compatibility setting "replace identical function texts" takes precedence.
- "Display all connections": only for cable chart data placeholders in terminal or plug diagrams; shows individual connections (defined via connection or potential definition points) in addition to the cable connections of the cables in the header; off = only cable connections.
- Data source of a placeholder is shown (header object vs data object); in function-related reports both are available, in overview reports only the data object.
**Acceptance:** Subtotal in the data area is rejected on form close and reset to none.

### MD-050 Dynamic area placeholder tab: distribution modes `[core]`
**Shall:** Seized Schematic shall let users control how placeholders are distributed within a dynamic area.
**Details:**
- Position option: "retain position" (all positions kept); "fit placeholder texts" (fitted into the area; the width cell of the lowest placeholder with an alignment box is disabled and computed as area width minus the other boxes' widths); "space placeholder texts evenly" (width cells of boxes disabled; widths derived to fit the form grid). Placeholders without alignment box always keep their position.
- Table with per-placeholder: activate alignment box, draw alignment box, alignment box width.
**Acceptance:** In fit mode the last box width equals area width minus the other widths.

### MD-051 Combine properties in a line `[core]`
**Shall:** Seized Schematic shall allow forms to combine rows with identical values of chosen properties into one line.
**Details:**
- The "combine in a line by" form property lists properties (edited in a list dialog). Combined values are joined with a default separator ";" for multiple values and "..." for a range of combined consecutive values; both replaceable via the form properties "separator for multiple values" and "separator for combined values".
- Example: table of contents with page type combined yields entries like pages 1; 1...3; 5...8 style ranges per type.
- With data headers by sort property, combination is evaluated only within a header.
- In parts lists the combination is governed by this property even if the project setting for combining parts of a device is on (so it need not be the part number). Fully identical multilingual texts are combined, digits in them ignored.
**Acceptance:** Pages EB3/1, /2, /3 combine into a range string.

### MD-052 Connections property for cable diagram forms `[ext]`
**Shall:** Seized Schematic shall let cable diagram forms define the assignment of conductors to connection points.
**Details:**
- Table columns: source designation, target designation, connection (color or number). Each assignment is a triple; several assignments are separated in the stored value.
- Example: red conductor joins connection point 1 and 2, second conductor 2 to 3, blue conductor 3 to 4.
**UI:** Dialog "Connections", for form type cable assignment diagram.
**Acceptance:** Three triples are stored and read back in order.

### MD-053 Property formatting dialog and format elements `[core]`
**Shall:** Seized Schematic shall provide a property format editor for placeholder texts and for DXF/DWG file name generation.
**Details:**
- Two lists, available and selected format elements, with move buttons; available elements depend on the form type. Elements include property, block property, separator, comment and calculation, each with its own sub-dialog; calculations combine placeholders, operators and numbers (see MD-043).
- Also used in the DXF/DWG export setting "generate file names from properties".
**Acceptance:** A selected element list of property + separator + property renders joined text in the report.

### MD-054 Outline editor concept and outline types `[ext]`
**Shall:** Seized Schematic shall provide an outline editor for 2D outlines used for extruded 3D objects and for NC record generation.
**Details:**
- Opened from the master data tab like the plot frame and form editors. Two outline types, fixed at creation and unchangeable later: "extrusion" (2D outline later extruded into a 3D object, for example a user-defined mounting rail; file type fc2) and "NC record generation" (2D outline from which machine records are generated; file type fc1).
- Stored as independent files in the macros master data directory by default (company-code subfolder or user directory setting).
- Extrusion drawings may contain several non-intersecting outlines; an NC drawing must contain exactly one closed outline. Additional data (machine-based NC information, logic) is stored with the drawing.
- Drawing rules: scale 1:1; elements line, polyline, rectangle, circle, arc; elements closed at all transitions.
- Extrusion outlines use outline definition points for logic; NC outlines use the NC outline record dialog.
**Acceptance:** Changing the outline type of an existing outline is not possible.

### MD-055 Outline origin and outline definition points `[ext]`
**Shall:** Seized Schematic shall support logic elements (outline definition points) and an origin in extrusion outlines.
**Details:**
- Origin: the handle point when the rail is placed; together with the outline location it defines the notional placement area corresponding to the mounting surfaces of the component placed on the rail. The origin is highlighted by a red circle and may be moved in outlines. Rails can be placed vertically or horizontally on a mounting panel.
- Insert commands in the logic group: guide rail (any number), guide rail with alignment (any number), mounting surface (pairs, clockwise for outer outline, counter-clockwise for inner outline, on a straight segment), mounting surface NC (same placement rules), field size (pairs clockwise, relating to the outer outline), wiring comb front, wiring comb rear. Orthogonal mode during placement: horizontal key, vertical key, and toggle keys.
- Guide rail: a text point named "guide rail"; in 3D it is extruded to a thin logical rail that can be activated and equipped with items like a mounting rail. A rail may have several.
- Guide rail with alignment: after the insertion point, a rotatable arrow is placed with a second click to set the placement direction; both point and direction can be changed later. Allows placing items from all sides of a rectangular rail or profile perpendicular to the surfaces.
- Mounting surface: two text points "mounting surface a.b" define a line extruded depth-wise into a surface that can be equipped; entered clockwise; first number groups the pair, second number (1 or 2) identifies the two points.
- Mounting surface NC: two text points for an NC-machinable surface. Field size: the physical area of the item as inserted into the NC machine (with attachments), telling the machine the size and location of the surface to machine; to adjust, add "field size 1.2" to the "mounting surface NC 1.2" point, which projects the adjusted size onto the line.
- Numbering: each point gets a type-based counter (default start 1, editable); paired types also get a subcounter 1 or 2 (greyed when only one element of the type exists; increments across several elements).
- Editing: double-click or properties action opens the definition point dialog with tabs Data (counter, subcounter) and Display (property arrangement list with predefined sets or "user-defined"; per-property display attributes at levels Format, Text box, Alignment box, Value/unit, Position; individually placed properties may be docked into one block that moves together).
**Acceptance:** Mounting surface placed counter-clockwise on an outer outline is rejected or warned.

### MD-056 Creating, copying and transforming outlines `[ext]`
**Shall:** Seized Schematic shall create, copy, rotate and flip outlines.
**Details:**
- Create: choose outline type via the menu entry, location and name (file type preset), then properties dialog (category selector; templates; sub-dialogs); the new outline opens with the origin shown. Same pattern for bent copper rail forms ("form (copper)") whose properties dialog is shared. Existing outline files can be dragged into the page navigator.
- Copy: pick one outline file, choose destination and name; copy opens.
- Rotate: select objects with a rectangle, choose a rotation point (on or off the outline, e.g. on an auxiliary line), enter an angle; with copy, a preview is shown and a modifier plus confirm key (or modifier plus second click for the angle) keeps the original.
- Flip: select objects, choose two points of the flip axis (points must lie on existing geometry; use a temporary auxiliary line), with a modifier on the second point the original is kept.
**Acceptance:** Flip with copy leaves both original and mirror image.

### MD-057 Wiring comb cut-outs `[ext]`
**Shall:** Seized Schematic shall auto-place wiring cut-outs when a wiring comb with a prepared extrusion outline is inserted.
**Details:**
- Prepare the comb outline: place "wiring comb front 1.1" and "1.2" for the front mounting surface, then "wiring comb rear" points for the rear, clockwise on the outline. Store the outline in the part's schematic macro field. Place the comb as a user-defined rail in the layout space and drag to length; the cut-out defined in the outline is placed together with it and enables routing of connections in a wiring system.
**Acceptance:** Dragging a comb to length yields a matching cut-out.

### MD-058 NC outline records `[ext]`
**Shall:** Seized Schematic shall generate machine-specific NC milling records from NC outlines.
**Details:**
- Preconditions: NC-type outline with a single closed, non-self-intersecting outline.
- Generate command lists supported machine/control families (some panel-machining machine makers); choose one. NC outline record dialog fields: machine; description; milling cutter (only for some machines); approach process group: tangential arc approach or vertical straight approach with a distance field.
- Then pick the start point on the outline, preferably on a straight segment and not in a corner. Points too close to arcs, roundings or rectangle corners are ignored with a status-bar notice asking for another point.
- Result: milling path drawn as parallel lines/arcs/circle segments with circles at the end points of program steps. Several machine configurations per outline are possible, but only one NC record per machine.
- Edit commands: generate drill hole (dialog with a diameter list of the machine's defined diameters; no free input) and generate fin. Navigation commands next/previous record in the view tab.
- Safety guidance: inspect the record visually before closing; watch milling cutter diameters versus roundings and corners; prefer default outlines (circle, rectangle chamfered/rounded, slot, hexagon, octagon).
**Acceptance:** Second NC record for the same machine is refused.

### MD-059 Outline checking and cleanup `[ext]`
**Shall:** Seized Schematic shall validate and clean outlines.
**Details:**
- Check (Edit tab outline group) with a confirmation, results in system messages (savable/printable). Extrusion type: no illegal elements; at least one closed outline; all outlines closed with no duplicate elements; no nested inner outlines. NC type: no illegal elements; exactly one closed outline without duplicates; no nested inner outlines.
- Clean up: removes unacceptable elements (ellipses, splines, 3D elements) and dissolves blocks, after a confirmation prompt.
**Acceptance:** Outline containing a spline: Clean up removes it.

