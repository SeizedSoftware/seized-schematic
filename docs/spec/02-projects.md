# Projects and Project Management

## Overview
A project is the unit of work in Seized Schematic: a self-contained database of pages (schematics, lists, overviews) together with the settings and master data they use. This area covers creating projects from templates, opening them in different editing modes, a project management module with a database and filters, project and page/device identifier structures, maintenance (reorganize, compress, clean up, synchronize), backup, restore and archive, multi-user locking, external editing through spreadsheets, project verification, review comments, and splitting large projects into working sections and subprojects. Other areas (pages, devices, reports, master data editors, numbering) build on the structures defined here.

## Concepts and data model
- **Project**: project file plus same-stem data directory containing the database and project-local copies of master data (symbols, plot frames, forms, parts, macros). Attributes include name (no `" \ / < > | : * ?`), storage location, creator, creation date, template of origin, description, job number, supplementary fields, customer/creator/end-customer property groups, and many user-selectable properties.
- **Project state** (by file type): standard, exclusive/read-only (runtime modes), packed, filed-off, archived, completed, reference, revision (see PRJ-002).
- **Basic project**: single-file template holding settings, data, pages, master data and embedded referenced files.
- **Scheme**: a named, described, saved set of options with import/export, copy and delete (used for filters, structures, compression, clean-up, external editing, verification, working sections).
- **Identifier block**: a part of a page or device identifier with preceding sign, main identifier and sub-identifiers; each block is identifying, describing or not available. Project structure = page scheme + device schemes + extended settings.
- **Project management database**: embedded file database or SQL server database storing the list of loaded directories/projects, their properties, statistics, structure and check-run status.
- **Master data**: project-local copy versus system pool; synchronized in either direction by explicit action.
- **Comment**: review item (text, rectangle, polygon, or unplaced text) with author, dates, status, replies and history.
- **Defined working section / subproject**: filter-scheme-defined slice of a project; a subproject is a filed-off copy of a section.
- Shared rules: destructive file operations go to the system trash; schemes are always saved explicitly; path fields accept path variables; multi-select in project management processes items one after another.

## Requirements

### PRJ-001 Project as a database plus project file `[core]`
**Shall:** Seized Schematic shall represent a project as a project file that points to a project data directory holding a database of pages and all master data used by the project.
**Details:**
- A project holds schematics and attached documents (lists, overviews) as pages, plus the master data they use: symbols, plot frames, forms, parts data and similar libraries. Master data is stored inside the project so a project is self-contained.
- The project file is the handle for a project: it is what the user selects to open, unpack or restore a project, and it stores a reference to the sibling project data directory (file `X.ssch` references directory `X.sschdata`; the data directory contains the database and project-related master data). Seized Schematic uses its own extensions for these (see PRJ-002); the naming relationship file-stem = directory-stem is mandatory.
- From the main window the user can create, rename, delete, open and close projects. Deleting moves the project file and directory to the operating system's trash/recycle facility so that it can be restored; it is never an irreversible removal.
- New projects are always created from a template (basic project, PRJ-003).
**Acceptance:** Create a project named "Demo" in a folder; verify a project file and a same-named data directory exist, and that deleting the project places both in the system trash.

### PRJ-002 Project file types, states and icons `[core]`
**Shall:** Seized Schematic shall distinguish project file types and states by file extension and icon, and enforce the permitted operations for each.
**Details:**
- Icons and extensions are shown in the page navigator and in project management tree views. Some states are shown only in project management (packed, filed-off-packed, archived).
- Types (Seized Schematic will use its own extension names; the table gives the functional role):
  | Role | Extension role | Behavior |
  |---|---|---|
  | Standard project | primary project file | Open and edit; in multi-user mode several users may edit concurrently |
  | Exclusively opened | primary file, different icon | Only the opener can edit; other users cannot open it |
  | Read-only opened | primary file, different icon | View only; in multi-user mode others may edit |
  | Packed project | zipped project file | Icon shown in project management only; must be unpacked before use |
  | Filed-off project | external-editing project file | Created by backup method "file off for external editing": primary file is converted into this type in place, and a backup file is written to the chosen backup directory. May be opened read-only; cannot be modified or deleted from within the application |
  | Backup file | backup archive | Backup of a filed-off project, of an archived project, or an additional copy made with method "save additionally" (primary project stays in place; backup file written to the backup directory) |
  | Filed-off packed project | legacy packed form | Must be unpacked before it can be opened write-protected; icon only in project management |
  | Archived project | archive project file | Created by method "archive": primary file converted in place and a backup file written. Cannot be opened at all; icon only in project management |
  | Completed project | completed project file | Created by revision-control "complete project/section": primary file converted. May be opened read-only; cannot be changed or deleted |
  | Reference project | completed-type file with a reference prefix in its name | Created by revision-control "generate reference project" (property comparison): the original stays and a completed copy is produced. Read-only open; cannot be changed or deleted |
  | Revision project | revision project file | Created by revision-control "generate revision" (change tracking): primary file converted. Can be opened and edited, with change tracking active |
- The Open-project dialog shows editable projects with the application icon rather than the state icons above.
**UI:** Tree icons in the page navigator and project management reflect the state; recent-project lists show the last-used mode.
**Acceptance:** Archive a project: its file becomes the archive type, a backup file appears in the backup directory, and opening it is refused.

### PRJ-003 Basic projects (templates) `[core]`
**Shall:** Seized Schematic shall support basic projects, files from which new projects are created and into which any project can be saved.
**Details:**
- Creating a project from a basic project copies all of its data into the new project. A basic project is a single file (extension for basic project) and can also be produced from an existing project, in which case the whole project is stored.
- Contents that a basic project may carry: all project settings (everything under the project's settings tree, including page and device structure schemes); all project data (unplaced devices and devices placed on pages); all pages; master data stored in the project (forms, symbols, ...); stored external documents and images (data linked directly into the project or copied in with a "store documents" command); referenced data.
- Referenced data: when a basic project is created, every file referenced by the project (hyperlinked external documents, attached documents, images) is embedded, provided the file is on a local drive or an accessible network drive. Data linked via HTTP is not embedded.
- A backed-up project file (backup archive) may be used in place of a basic project when creating a project (see PRJ-006).
**Acceptance:** Create a basic project from a project with a hyperlinked local PDF; create a new project from it and confirm the PDF is present inside the new project and that settings and pages match.

### PRJ-004 Shipped sample templates and legacy template conversion `[later]`
**Shall:** Seized Schematic shall ship example basic projects and provide a batch conversion for templates from older versions.
**Details:**
- Shipped templates are placed in a global template directory and a company-specific template directory. Examples: one with an IEC-style identifier structure predefined; one with sequential numbering predefined; one for GOST-conforming projects. Each includes master data such as symbol libraries, forms and a plot frame.
- A conversion action turns old-format project templates into basic projects. It is callable from the command line, a script or the API; parameters select individual templates, directories or file types to convert.
**Acceptance:** Run the conversion action on a directory of legacy templates; each yields a basic project file.

### PRJ-005 Editing modes when opening a project `[core]`
**Shall:** Seized Schematic shall open projects in one of three editing modes: default, exclusive or read-only.
**Details:**
- Default: editable; in multi-user mode several users may edit simultaneously. Exclusive: only the opener may edit, others cannot open it. Read-only: view only; other users can edit it.
- Read-only projects are marked by a gray text background in tree and list representations of the navigators. Separate color settings exist for opened write-protected pages and write-protected layout spaces.
- The recent-projects list stores the editing mode with each entry; choosing an entry reopens the project in its last-used mode.
- If the project setting "synchronize project master data when opening" is on and the project's master data is older than the system master data, opening shows a prompt with three outcomes: yes (update project master data automatically), no (leave unchanged; can be synchronized later), and user-defined (open the master-data synchronization dialog to accept individual items).
- Dragging a project file from the file manager onto the page navigator opens it. This also works for revision-controlled project types (revision, completed, and the further revision file type).
**UI:** The Open-project dialog has a drop-down to choose Default / Exclusive / Read-only.
**Acceptance:** Open a project exclusively in one session; a second session attempting to open it is refused or offered read-only only.

### PRJ-006 Creating a project `[core]`
**Shall:** Seized Schematic shall create a project from a template through a Create-project dialog available from the File menu and from project management.
**Details:**
- Entry points: File > New; project management > Organize > New (requires a project management database with directories loaded).
- Fields:
  - Project name: no file extension; may contain special characters and non-ASCII letters but not any of `" \ / < > | : * ?`.
  - Storage location: a directory on any logical drive, chosen via a folder picker.
  - Basic project: the template. Pre-filled with the most recently used template (empty if none). A drop-down offers the last eight chosen templates, most recent first. A picker opens a file dialog accepting basic projects or backup files from any directory.
  - Specify creation date (checkbox): if on, an editable date field (default today) sets the creation date; if off, the template's creation date is used.
  - Specify creator (checkbox): if on, a field is filled with the sign-in name or user code (depending on the user display setting for user code/address) and may be overwritten; if off, the template's creator is kept (blank if the template had none).
- Result: a project file and data directory are created in the target location. When created via project management, the project is automatically added to project management, and its Project properties dialog should then be reviewed.
- The project property "template" records which template (or, for copies, which source project) the project came from, shown with file extension to disambiguate; it can be added to the properties list.
**Acceptance:** Create project "A" from a template with "specify creator" off and confirm the creator equals the template's creator; repeat with it on and a custom name.

### PRJ-007 Default plot frame and numbering formats per project `[core]`
**Shall:** Seized Schematic shall let users override, per project, the standard plot frame plus the numbering settings for paths, devices and PLCs inherited from the basic project.
**Details:**
- All of these are adopted from the template on creation and may be changed in project settings.
- Standard plot frame: chosen in the pages settings from a drop-down (including "browse" to pick a plot-frame file from the plot-frame library). It does not affect path numbering.
- Path numbering: options in a group in the pages settings. A changed option does not retroactively renumber; the user must run an "update path designations" command (available by adding it to a custom ribbon group) afterward.
- Device numbering format: chosen from a drop-down in the online numbering settings; a [...] button opens a numbering-formats dialog to create or customize formats.
- PLC numbering: a scheme chosen from the PLC-specific settings drop-down in the PLC settings; [...] opens a PLC-specific settings dialog to create/edit schemes.
**Acceptance:** Change the path-numbering option, confirm existing page paths stay unchanged until "update path designations" is run.

### PRJ-008 Creating a basic project from a project `[core]`
**Shall:** Seized Schematic shall create a basic project from a selected project via a dedicated dialog.
**Details:**
- Entry points: menu path File > Extras > Organize > Project > Back up, command Create basic project; or the Extras button in project management with the same command name. A project must be selected.
- The dialog is the backup dialog with the method fixed to "generate basic project" (not changeable). User sets backup file name (the basic project name) and backup directory; the default directory is the template directory from the user's directory settings.
**Acceptance:** Run the command; a basic-project file with the chosen name appears in the template directory.

### PRJ-009 Opening projects from the File view, recent and pinned lists `[core]`
**Shall:** Seized Schematic shall open projects from an Open view that offers a recent list, pinned projects and a file browser.
**Details:**
- Open projects are indicated in the title bar and shown in bold in the quick-access bar.
- The count of recent entries shown and whether the application reopens the last project at startup are user interface settings.
- The Last-used list shows per project: its directory, date and time last opened and closed, and the processing mode (if exclusive or write-protected). A property preview for the highlighted entry shows project description, company name, last editor and similar properties (same as a file manager's preview pane).
- Double-clicking an entry opens it. "Browse" opens the Open-project dialog for any project. After opening, the view closes and the project appears in the page navigator.
- Pinning: a pin icon pins a project into a separate list above the recent list; clicking again unpins. A maximum number of pinned projects is a user interface setting; once reached, no more can be pinned.
**Acceptance:** Pin three projects with max 2; the third pin is refused.

### PRJ-010 Export project to XML `[ext]`
**Shall:** Seized Schematic shall export a project to an XML-based project exchange file editable in external tools.
**Details:**
- Entry: File > Export > Project data > Project; project management > Organize > Export. A project must be selected (from File view a selected or opened page suffices).
- User picks a target directory (can create a folder); progress bar shown; output is one XML project exchange file (extension for exported project) in the target directory.
- The file can be edited by text editors and re-imported.
**Acceptance:** Export, modify a project description in the XML, re-import, see the change.

### PRJ-011 Import project from XML `[ext]`
**Shall:** Seized Schematic shall import a project exchange file into a new or named target project.
**Details:**
- Entry: File > Import > Project data > Project; project management > Organize > Import. User selects the exchange file and an import settings dialog opens.
- Fields: XML file (path; picker; an "insert path variable" context action opens a dialog listing application path variables); Synchronize parts (checkbox: run automatic parts synchronization after import, with progress bar); Target project (path and name of the project to import into; picker; also supports path variables).
- Progress is shown for import and, if chosen, for synchronization.
**Acceptance:** Import with target name "B" and the checkbox on; project B exists and parts data was synchronized.

### PRJ-012 Reorganizing a project database `[core]`
**Shall:** Seized Schematic shall reorganize a project database to purge deleted data and optionally repair structural problems.
**Details:**
- Reorganizing permanently removes deleted data and shrinks the database. A backup before the operation is recommended since it affects the whole database.
- Run through File > Extras > Organize > Project > Optimize > Compress project: open Settings (compression scheme), tick "reorganize project", and leave "advanced mode" off for plain reorganization.
- Advanced mode additionally: corrects field-length overruns, checks and corrects the sorting IDs of the project structure, removes duplicate parts, deletes and regenerates optimized connections.
- Field-length overruns arise because most database fields have a length limit and long identifiers/numbers/designations can be truncated. Advanced mode scans for overruns; when found, the field length is enlarged to the length of the actual data plus a 10 percent reserve and stored in the project.
- An action usable from automation can reorganize a project that no longer opens (parameter selecting reorganize type) which often repairs database errors; available to add to the ribbon.
**Acceptance:** Delete many pages, reorganize, and confirm database file size decreases.

### PRJ-013 Project data synchronization (settings, layers, schemes) `[core]`
**Shall:** Seized Schematic shall transfer project data (not pages) between projects through a synchronization dialog.
**Details:**
- Project data includes layers, user-defined properties, property arrangements, project settings, check-run schemes and report templates. Entry: File > Extras > Organize > Project > Optimize > Synchronize project data; the active project in the navigator is the target.
- Dialog: left list = target project data; right list = source project data; source chosen with a [...] picker, remembered as pre-selection next time.
- Columns of the target list: Status (e.g. newer, identical), Name, Type (layer, property, property arrangement ...), Modification date. Source list: Status (e.g. older, differing), Name, Type, Modification date. Each column header sorts ascending/descending alphanumerically.
- A Type drop-down restricts both lists to one data type. A Filter drop-down (activated automatically on selection, "not activated" turns it off): "show differences" lists items present in both with status older/newer/differing; "display older data" shows only target data older than the source's.
- Single transfer: select (multi-select allowed) in the source list and click the left-pointing arrow.
- Bulk: Update menu has "Update project" (replace every outdated or differing item in the target with the source's) and "Complete project" (add items that exist only in the source).
- Undo: if items of type "setting" are transferred, undo is not available afterward; other types can be undone.
**Acceptance:** Source has a newer layer; "Update project" replaces the target's layer; "Complete project" does not change existing items.

### PRJ-014 File (Backstage) view command area `[core]`
**Shall:** Seized Schematic shall provide a File view whose command list gives access to all project management and transfer functions.
**Details:**
- Commands: Information (tabs Properties, Statistics, Structure, Status for the active project); New (Create-project dialog); Open (recent/pinned/browse); Back up (backup/archive/file off); Copy (active project); Delete (active project); Close; Project management; Revision control (change tracking, property comparison); Print (settings and printing); Collaboration (defined working sections, store/file off subprojects); Import and Export (project data, master data, manufacturing data); Extras; Settings (project-, user-, workstation- and company-specific); Help; Exit.
- Extras groups: Organize (compress, clean up, synchronize, create basic project, back up/restore master data); System (system messages); Extensions (automated processing, scripts, add-ons/add-ins, rights management).
**Acceptance:** Every listed command is present and acts on the active project.

### PRJ-015 Project-specific date, time and number format `[core]`
**Shall:** Seized Schematic shall allow a project to use either the operating system's date/time format or its own.
**Details:**
- Settings path: project settings > Display > Date / time / numbers. Useful for cross-border projects with a standardized format. A preview field shows the current result.
- Option "operating system format". Option "project-specific format" enabling: date format (e.g. DDMMYYYY gives 05.01.2007, DMYY gives 5.1.07), first and second date separators (".", "/", "-"), time format (HHMMSS gives 07:05:51, HMM gives 7:05; lower-case h means 12-hour clock so 13:05 shows 1:05), time separator (space or ":"), AM symbol and PM symbol drop-downs.
- Checkbox "numbers output unit with blanks": when on, a blank separates a number and its unit (e.g. kg); when off, none.
**Acceptance:** Select DMYY with "." and see "5.1.07" in the preview and in output.

### PRJ-016 Project management database `[core]`
**Shall:** Seized Schematic shall base project management on a selectable project management database, either an embedded file database or an SQL server database.
**Details:**
- All information in project management lives in this database. Name is freely selectable; default embedded file is named Projects.db.
- Setting path: user settings > Management > Project management database. Buttons: New (create an embedded or SQL server database; SQL opens a generation dialog), selection field with picker for an embedded file, and an SQL server drop-down listing the last 15 SQL databases used (most recent on top; creating/opening a new one may evict the oldest; a context action "delete entries" clears all except the current).
- A newly created database becomes the active project management database automatically. Opening project management without a database yields a message, and on confirmation the database setup dialog opens.
**UI:** Dialog "Settings: Project management database".
**Acceptance:** Create a database, open project management without errors; remove the setting and see the message.

### PRJ-017 Project management dialog and loading directories `[core]`
**Shall:** Seized Schematic shall provide a project management dialog that loads project directories into a tree and shows all projects found.
**Details:**
- Management works for central and decentralized directories; the application scans all subdirectories of the chosen initial directory, loads every project found keeping the folder structure. Only directories that contain at least one project can be loaded. Load: Extras > Load directory > pick initial directory.
- The tree has three root kinds: My workstation (local paths), Server (loaded through a server share), Other workstation (local path on someone else's system, not shared). Items sorted alphanumerically; open projects in bold; icons reflect project type (PRJ-002).
- Capabilities: report on one or many projects, organize many projects and subprojects, show which projects are being edited, assign access rights to project management editing, back up/file off/archive.
- Selecting a directory node equals selecting every project beneath it for menu commands (enabling batch operations such as automated processing).
- Projects opened outside project management that were imported into it are automatically marked open when the dialog is reopened.
- Context command "Remove from project management" removes selected projects or nodes with all sub-directories (does not delete files).
**Acceptance:** Load a folder with nested projects; the tree mirrors the folders; selecting a folder enables Compress for all projects under it.

### PRJ-018 Project management operations: open, move, rename, delete `[core]`
**Shall:** Seized Schematic shall let users open, close, move, rename and delete projects from project management.
**Details:**
- Open: opens normal and zipped (via unpack) projects. Option 1: select project(s), click Open; dialog closes and project(s) open in page navigator. Option 2: Organize > Open keeps the dialog open; opened projects become bold. Context menu additionally has Open (exclusive) and Open (write-protected). Close resets bold.
- Move: opens a "Move project" dialog to relocate one or several projects to another directory.
- Rename: context menu, type new name, Enter. Filed-off and archived projects cannot be renamed. If the new name equals an existing project, a confirmation prompt appears and, if accepted, that project is overwritten and moved to the trash.
- Delete: removes the project file, directory and contents to the trash (restorable). Works on multiple selected projects.
- New / Import / Export / Compress / Automated processing / Back up / Restore / Unpack: see their requirements. Unpack applies only to packed projects.
- Creating a project here (PRJ-006) requires a database and loaded directories, and imports it automatically.
**Acceptance:** Rename to an existing name asks for confirmation and trashes the old one.

### PRJ-019 Copying a project `[core]`
**Shall:** Seized Schematic shall copy a project with a choice of copy scope.
**Details:**
- Entry: File > Copy (active project in navigator); project management > select project > Copy. Several projects can be selected; the dialog then appears once per project.
- Scope options: entirely including reports; entirely without reports; only header data (no pages and no reports, but layer information is kept); only interactive pages (pages of types external document, graphic, P&I diagram, multi-line schematic, single-line schematic, fluid power schematic, panel layout, overview; reports and unplaced functions are not copied).
- Fields: Source project (read-only path and name); Target project (path and name; [...] opens a "Copy to" dialog); Specify creation date (checkbox + date); Specify creator (checkbox; default user code/sign-in name, editable; if off the original creator is kept, blank if none).
- Copying a filed-off project produces a project that is not filed-off.
- Both the project file and its data directory are copied to the target; the copy is added to project management and the last copied project is opened automatically.
**Acceptance:** Copy with "only header data": new project has layers and no pages.

### PRJ-020 Project filter and quick input `[core]`
**Shall:** Seized Schematic shall let users filter the project management tree by project properties and by directory.
**Details:**
- Filter bar: drop-down of available filters (selection activates automatically; "not activated" disables); [...] opens a Filter dialog to create, edit, delete, copy, export, import and manage filter schemes. Context menu: Deactivate (when a filter is set; reverts to unfiltered) and Activate <name> (when none is set; restores last active filter).
- Defining a filter: pick a scheme or create new; add a criterion row with New; the criteria selection offers project properties and a special "Directory" criterion that restricts the search to that directory (other directories are not searched); the Value column has a [...] for directory selection (folder picker) or property value input; further property criteria may be added.
- Quick input: for an active filter, a field set shows one row per criterion where the value can be changed immediately; multiple rows supported.
- Result: only matching projects are displayed in the tree.
**Acceptance:** Filter on a property value; only matching projects are visible; toggle Deactivate/Activate restores prior filter.

### PRJ-021 Project management Extras: refresh, list output, info loading, master data sync `[core]`
**Shall:** Seized Schematic shall provide utility commands in project management for refreshing, exporting lists and bulk-managing projects.
**Details:**
- Extras menu (available in view mode; to leave edit mode click Save): Update data (refresh from database, includes other users' saved changes and check-run results); Load directory; Output project list (writes an XML list of all projects loaded in project management); Edit directory (opens the selected directory in the file manager); Load project information (choose an XML project info file to load); Synchronize project master data (when system master data is newer than project master data and they are compatible, system data overwrites project data); Verify project (see project verification); Output project information (PRJ-037); Show user (PRJ-038); Create basic project (PRJ-008); Read customer data (PRJ-023).
- Organize menu also contains "Automated processing", which opens a "Run automated processing" dialog executing a sequence of actions on one or more selected projects.
**Acceptance:** Output project list produces XML containing every loaded project.

### PRJ-022 Project properties tab and editing `[core]`
**Shall:** Seized Schematic shall display and edit project properties in a Properties tab available in the Information view and in project management.
**Details:**
- Access: Information view of the active project; project management tab for the selected project. Edit mode must be activated with Edit (only in project management); Save writes to the project management database and returns to view mode.
- Header: Project name (copyable; editing the field and pressing Enter or leaving it asks for confirmation to rename); Project path (read-only, copyable).
- Category drop-down filters the properties list; the properties offered in the selection dialog are filtered by the same category.
- Toolbar: New opens the property selection dialog where one or more properties are chosen and added; Delete removes selected properties.
- Table: Property name and Value. Values are edited in the Value column. Properties whose values are generated automatically are shown gray and are not editable. Context menu depends on field type (date, integer, multilingual text).
- Without a project management database properties can still be added/deleted from the page navigator via the Properties context action. With a database, changes made there are stored in the database and remain editable in project management.
**Acceptance:** Add a property, change its value and Save; reopen and see it.

### PRJ-023 Read customer data into project properties `[ext]`
**Shall:** Seized Schematic shall copy address data from the parts database into the project's creator, customer and end-customer property groups.
**Details:**
- Requires a project in project management and a parts database defined in global settings that contains customer/manufacturer/supplier addresses.
- Extras > Read customer data offers: Creator (loads from the manufacturer/supplier group into the "Creator" properties), Customer (from the customer group into "Customer"), End customer (from the customer group into "End customer"). A selection dialog (manufacturer/supplier or customer selection) lets the user pick an entry.
- Existing property values are overwritten. Results appear in the Properties tab.
**Acceptance:** Choose a customer; project customer name/address equal the parts database record.

### PRJ-024 Project management view and edit modes `[core]`
**Shall:** Seized Schematic shall give project management a view mode and an edit mode.
**Details:**
- Edit switches to edit mode where Properties and Structure tabs can be changed. Save stores changes and updates of the Properties, Statistics, Structure and Status tabs in the database and returns to view mode. Extras menu is only available in view mode.
- Tabs for the selected project: Properties, Statistics, Structure, Status.
**Acceptance:** In view mode, property values are read-only.

### PRJ-025 Statistics tab `[core]`
**Shall:** Seized Schematic shall show page-count statistics for a project.
**Details:**
- Table, one row per page type available in the application: Page type, Quantity, Last change (date the count for that type changed), Frozen pages (frozen report pages per type; filterable in the page navigator).
- Totals: Created pages (pages made by the user), Generated report pages, Total number of pages, Number of layout spaces.
- Available from Information view and project management.
**Acceptance:** Add a page of a type; Quantity and Total update.

### PRJ-026 Project Structure tab (structure schemes per project) `[core]`
**Shall:** Seized Schematic shall let users choose, per project, the page identifier scheme and one device identifier scheme per device category, and toggle extended reference identification.
**Details:**
- Available in the Information view of the active project and in project management (editable in project management edit mode). The structure is first set by the template; it can be changed later, subject to PRJ-027 rules for pages.
- Fields: Extended reference identification checkbox (enables a device structure per the functional/location/product aspect standard, with preceding signs "=", "+" and "-"; when on, the product aspect becomes an extra structuring element and device tag entry/reporting changes per PRJ-032; when off, behavior is that of the legacy mode without product aspect). Pages drop-down (all predefined and user-defined page schemes; [...] opens the page structure dialog, PRJ-029). One drop-down per device category (general devices ... mechanical devices) listing identifier schemes; [...] opens the device structure dialog (PRJ-030). [Other] opens the Extended project structures dialog (PRJ-031 to PRJ-033).
- "Superior" checkbox for terminal strips, plugs, cables and interruption points: available only when the chosen scheme has identifying or describing identifier blocks. When on, devices whose device tag has no leading "-" sign are treated like sequentially numbered devices and their full tag omits the project structure identifier blocks (e.g. tag "-X3" shows as Z1+A1-X3, tag "X3" stays X3). This option is deprecated: shown only if already used in the project or if a compatibility setting allowing non-standard-conformant structure is enabled; grayed out under extended reference identification.
- In the Information view, structure changes are applied when the user leaves the tab/view, with a prompt to apply or revert. If a change would create inconsistent data, further messages describe the problem and the user can fix or revert.
**Acceptance:** Switch device scheme, leave the tab and confirm the prompt; devices re-display under the new scheme.

### PRJ-027 Project structure concept and page-structure change rules `[core]`
**Shall:** Seized Schematic shall structure all pages and devices with hierarchical identifier blocks governed by identifier schemes, with safe rules for changing the page structure.
**Details:**
- Every device in an installation needs a unique identifier made of letters/digits, alone or in blocks. Identifier systems supported: GOST (partially), NEC (partially), NFPA, ISO 1219-2, EN 61355-1 and IEC 81346, plus fully user-defined block structures. The "project structure" is the combination of all identifier structures used for pages and devices; pages and devices may use different schemes.
- Each identifier block in a scheme has one of three states: Identifying (part of the unique name and shown in navigator trees by default), Describing (stored and displayable but not part of uniqueness), Not available (block not used). Schemes can be exported from one project and imported into another.
- Page structure change on a project that already has pages: extending (making a further block identifying, e.g. document type; or changing Describing to Identifying) is always allowed. Reducing (changing an identifying block to Describing or Not available) is allowed only if no two pages end up with the same complete name. Otherwise it is refused with a message and up to 10 offending pages are listed in system messages so the user can rename them first.
**Acceptance:** Make document type non-identifying where two pages become equal; the change is refused and the pages listed.

### PRJ-028 Identifier blocks, main identifiers, sub-identifiers and separators `[core]`
**Shall:** Seized Schematic shall define the set of identifier blocks with preceding signs, classification levels and sub-identifier separators.
**Details:**
- Full page and device identifiers are built from blocks, each with a preceding sign, e.g. page =AP+ST1/6 (function designation AP, location designation ST1, "/" separates the page name 6) and device =AP+ST1-F6 (the device block with sign "-").
- A block value splits into a main identifier and sub-identifiers forming a hierarchy; each sub-identifier belongs to a main identifier. Number of levels and allowed separators depend on the block:
  | Block | Preceding sign | Levels / meaning |
  |---|---|---|
  | Functional assignment | "==", "#" or the not-equal sign | main + level 1 (plants, sections, technical facilities, devices) + level 2 (master function, functional units) |
  | Function designation | "=" | main + levels 1 to 3 (plants/sections, facilities and devices, further subgroupings) |
  | Installation site | "++" | main + levels 1 to 2 (building/hall/floor ...; rooms and areas) |
  | Location designation | "+" | main + levels 1 to 5 (construction unit/panel/enclosure; mounting position; further subclassification) |
  | Higher-level function number | user-defined | main only; used when a fluid circuit has more than one higher-level function |
  | Device | "-" | main + level 1 |
  | Document type | "&" (space allowed) | main + levels 1 to 3 (document type like schematic, terminal diagram; technical realization like bus transfer or fixed wiring; further) |
  | User-defined | user-defined, default "#" | main + level 1 + further |
- Default sub-identifier separator "." for functional assignment, function designation, installation site and location designation; user-defined for the user block.
- With "." as separator, leading or trailing sections may be omitted: e.g. (==)MI1.SI1, (==)MI1.SI2.SSI, (==)MI2 where SI* are level-1 subs and SSI a level-2 sub, a missing middle level is written with extra separators.
**Acceptance:** Parse "=A.B.C+X1.Y2-F1" into blocks and sub-levels correctly.

### PRJ-029 Page structure scheme dialog and object identifier (page identification per EN 61355-1) `[core]`
**Shall:** Seized Schematic shall provide a page-structure dialog to create, edit and manage identifier schemes for pages, including the object-identifier method.
**Details:**
- Fields: Scheme (name; drop-down; adjacent toolbar with new, save, copy, delete, import, export); table with a Structure column (each identifier block and its preceding sign) and a Value column (Identifying / Describing / Not available per block). Order of rows defines the order in which blocks appear in navigator trees, page properties, etc.; arrow buttons reorder them.
- Object identifier: assigns a document (page) to an object (function, location or product). Requires "extended reference identification" on in the project; additionally the scheme's "use for structuring" checkbox must be on. When on:
  - Only combination with the document type block is possible; the block table is grayed out except document type and the order is fixed.
  - Full page name = object identifier + document type + page name, e.g. -K01.Q01&EFS/1 (product aspect -K01.Q01 as object identifier, document type EFS, page name 1).
  - The object identifier content is either the identifier of one block (function, location or product aspect) or free text (e.g. a type number). Free text is recognized when the entered text has no preceding sign or several. Block-based values are syntax-checked as normal structure identifiers; free text is not.
  - It is editable in the full page name dialog's structure identifier table.
  - It is identifying: -K01.Q01&EFS/1 and -K01.Q02&EFS/1 are different pages.
  - In the page navigator, with the project option "detached representation of substructures" (tree structure settings for pages), sub-structures appear as separate tree nodes.
  - Page sorting follows the order in structure identifier management; free-text object identifiers sort alphanumerically.
  - Renaming an identifier in structure identifier management also renames it in object identifiers.
  - When off, page structure input and evaluation behave as in the legacy mode.
- A sample template with this structure is delivered.
**Acceptance:** Enable object identifier and create page "-K01.Q01&EFS/1"; the page tree shows the object identifier as its own level.

### PRJ-030 Device structure scheme dialog and user-defined project structures `[core]`
**Shall:** Seized Schematic shall let users create, edit and manage device identifier schemes and user-defined page/device structures, including custom preceding signs and separators.
**Details:**
- Device structure dialog: Scheme (toolbar: new, save, copy, delete, import, export), Description (entered on scheme creation), table with Structure and Value columns (Identifying / Describing / Not available per block). No ordering arrows for devices.
- A user-defined structure uses these blocks: functional assignment, function designation, installation site, location designation, a higher-level function number, the document type, plus one free block with free preceding sign. Procedure: open the structure tab, click [...] for the page or a device category, assign a state to each block, optionally reorder page blocks, confirm.
- Preceding signs and separators (set in the Extended project structures dialog after creating a scheme; only selectable for blocks that are Identifying or Describing):
  | Block | Allowed preceding sign | Separator |
  |---|---|---|
  | Functional assignment | "==", "#", not-equal sign | "." |
  | Function designation | "=" | "." |
  | Installation site | "++" | "." |
  | Location designation | "+" | "." |
  | Higher-level function number | user-defined | none |
  | Document type | blank or "&" | none |
  | User-defined block | user-defined | user-defined |
- Reserved characters that may not be used as preceding signs or separators: "/" (page-name separator), "\" (directory structure), "?" (placeholder for offline numbering), ":" (connection point designation separator).
- Invalid characters (blank, "-" etc., depending on field) trigger a tooltip.
**Acceptance:** Create a scheme with a user block using "~" as sign; "~" is accepted, ":" is rejected.

### PRJ-031 Extended project structures: Display tab `[core]`
**Shall:** Seized Schematic shall provide a dialog tab defining preceding signs and sub-identifier separators for each identifier block.
**Details:**
- Fields (each pair enabled only when the block is identifying or describing somewhere in the project structure), covering in order the blocks functional assignment (signs "==", "#", not-equal; separators "." or the sign itself), function designation ("=" with "."), installation site ("++" with "."), location designation ("+" with "."), the higher-level function number (free sign; tooltip on invalid input), the document type (default "&", or space) and the user block (sign and separator free, same validation).
- Checkbox "automatic separation when number is followed by letter": a change from digit to letter inside an identifier is read as a substructure boundary. If on, "=A1.A2.A3" is displayed and evaluated as "=A1A2A3"; if off, sub-structures need the explicit separators.
- Product aspect group (only when extended reference identification is on): see PRJ-032.
**Acceptance:** Toggle automatic separation; "-K01Q04S01" splits into -K01, Q04, S01.

### PRJ-032 Product aspect and extended reference identification behavior `[core]`
**Shall:** Seized Schematic shall support structuring by function, location and product aspect, with the product aspect as an additional identifier block.
**Details:**
- Aspects: function aspect = function designation ("="), location aspect = location designation ("+"), product aspect = device block ("-"). The product aspect documents which physical parts make up a machine or plant. It is recommended to give every device an identifying product aspect; further describing aspects may be added.
- Setting "use for structuring" (product aspect group) turns the product aspect into a structuring element. Effects: the sign "-" is always part of the full device tag even if no other blocks are used; the tag table is hidden in the Full device tag dialog and the aspect appears in the structure identifiers table; the aspect appears in structure identifier management; product aspects nest at interruption points; segments in the pre-planning module can use it (planning objects may use it regardless). Preceding sign and separator fields (separator "." or others; if "." is chosen, features using sub-counters or dot-separated fluid designations conflict and are partly unusable) are enabled only when this is on. Separate "automatic separation when number is followed by letter" for the product aspect: e.g. -K01Q04S01 becomes -K01, Q04, S01 if on, or is written -K01.Q04.S01 if off.
- With extended reference identification on the following also apply: structure boxes pass the product aspect to subordinate elements; functions without a displayed tag take over the superior structures; the "superior" option is unavailable; the ">" marker is evaluated per identifier block instead of for the whole tag (a structure identifier prefixed with ">" is complete relative to the top level, superior ones are ignored); the "page-nesting option on the inheritance tab is unavailable; the Full device tag dialog shows edit fields in a table with one row for each aspect (tag and each subordinate tag); page structure is not used to structure devices. To still apply aspects to devices from pages, put a structure box around the whole page so its identifiers are inherited and adaptable when pages are copied.
**Acceptance:** With the feature on, device "-K01" shows its sign in the full tag even in a project with no other blocks.

### PRJ-033 Extended project structures: Inheritance tab `[core]`
**Shall:** Seized Schematic shall let users control how components inherit structure identifiers and device tags from surrounding structure boxes, device boxes and pages.
**Details:**
- Nesting group (checkbox per category; decides who adopts tags from the environment):
  - Structure boxes: components without own structure identifiers use those of the box. Off: only the innermost box applies. On: all enclosing nested boxes contribute. Example: F3 inside =A4+O4 inside =A3+O3 inside =A2+O2 gives =A2.A3.A4+O2.O3.O4-F3 when on, =A4+O4-F3 when off.
  - General devices in a device box: on => component takes the box tag (H1 in box U1 with tag =AP+ST1-U1 becomes =AP+ST1-U1-H1; off => =AP+ST1-H1).
  - Terminal strips in a device box (affects terminals and strip definitions); plugs (male pins, female pins, plug definitions); cables (cables, cable connections, shields); general fluid devices: each adopts the device box tag if on, not if off.
  - Trade-spanning: if on, devices across the whole project nest across disciplines (e.g. an electrical device adopts the tag of a fluid device box). Requires the same device structure for all disciplines. Default off.
- Adopt structure group:
  - Disable tag adoption for fluid devices (fluid devices adopt no tag).
  - Always nest structure identifiers at components: sub-structures are strung together (component =.A2-F1 in environment =A.A1 gets =A.A1.A2-F1).
  - Page nesting: the structure identifiers of the page are combined with those of placed components, except full tags prefixed by ">" which stop nesting (and ">" then applies to all structure identifiers and the tag). Example: motor =DD+EE-M1 on page =AB+OC/3 has full tag =AB.DD+OC.EE-M1 when on and =DD+EE-M1 when off.
  - Inherit device box structures to interruption points: function, location, etc. identifiers of device and PLC boxes are inherited by interruption points (legacy-compatible behavior).
**Acceptance:** Reproduce both worked examples (F3 nesting and motor on page) with the option on and off.

### PRJ-034 Copying pages and devices between differing project structures `[core]`
**Shall:** Seized Schematic shall define deterministic behavior when pages or devices are copied between projects whose structures differ.
**Details:**
- Pages copied to a project whose structure is smaller: identifier blocks are kept if the target defines them as describing; they are dropped if the target defines them as not available.
- Devices (general devices, cables, interruption points, device boxes, structure boxes etc.) copied to a target with a reduced structure: the tag as displayed never changes; in the identifying part, only blocks that exist in the target structure are adopted.
**Acceptance:** Copy a page with a location block into a project that marks it "not available"; the block vanishes.

### PRJ-035 Tree representation of structure in navigators `[core]`
**Shall:** Seized Schematic shall let users choose, per project and per navigator, which structure identifier blocks and extra properties form the tree levels.
**Details:**
- By default every identifying block appears in the tree (page navigator, device navigator and others). In project settings (display > tree structure for the navigator) the user can remove a block from the tree (it is then hidden), add properties as additional tree levels via a property selection dialog (e.g. page type, device tag identifier), re-add hidden blocks, and reorder levels with arrow buttons.
- Applies equally to every navigator by analogy.
**Acceptance:** Remove the location block from the page tree; the tree no longer shows that level but pages keep the block.

### PRJ-036 Status tab (project check summary) `[core]`
**Shall:** Seized Schematic shall show the results of the most recent check runs in a Status tab.
**Details:**
- Available from the Information view and project management; refreshed with Extras > Update data if stale.
- Columns: Project checks (message classes), Date of project check (last run), Version and Build number of the program that ran it, Test scheme (e.g. offline, interruption points), Errors / Warnings / Notes (counts by category, identical to message management), Duration (total ms per message class; a [...] button lists individual run times, only for runs actually executed).
**Acceptance:** Run a check, update; the row for that class shows the new date and counts.

### PRJ-037 Output project information `[ext]`
**Shall:** Seized Schematic shall output project information to an HTML overview.
**Details:**
- Modes: Condensed overview (storage location, project name, description, job number, supplementary fields); Complete overview (all project-specific information); Complete overview with updating (refresh the information first, which can take time on large databases).
- Output is written to a temporary-folder HTML file (PrjInfo.htm) and displayed in the browser.
**Acceptance:** Condensed output contains exactly the five items listed.

### PRJ-038 Show user (who is editing a project) `[core]`
**Shall:** Seized Schematic shall show other users currently editing a selected project.
**Details:**
- Table: Sign-in name, Name, Phone, E-mail, Computer name (taken from each user's user settings) and Mode (editing mode). Update button refreshes. Context menu: Copy selected rows (pasteable into spreadsheets), Send by e-mail (opens a mail profile selection), plus standard table menu items.
**Acceptance:** Open the same project exclusively as user A; user B sees A with mode exclusive.

### PRJ-039 Master data synchronization (project vs system master data) `[core]`
**Shall:** Seized Schematic shall let users synchronize master data stored inside a project with the system-wide master data in either direction.
**Details:**
- Master data (symbol libraries, forms, plot frames etc.) is copied into the project, not referenced. Automatic synchronization at open or in report output is controlled by project settings (management general, symbol libraries, output to pages); this dialog starts a manual synchronization. It can be opened only when no master-data editor is open.
- Lists: project master data (Status such as newer/identical, Name without extension, Type e.g. symbol library, form for title page, plot frame, Modification date) and system master data (Status such as not stored/identical, Name, Type, Modification date). Default sort by name; type column sortable. Comparison of file names is case-insensitive.
- Directories drop-down: choose among saved directory schemes (useful with per-customer master data directories); [...] opens the directories settings to create a scheme.
- Arrow buttons: store selected system items in the project, or adopt selected project items into system master data; multi-select; afterwards a message reports how many were updated and whether items were identical.
- Filter: "show differences" (all differing), "project master data" (project items older than system), "system master data" (system items older than project), or not activated.
- Update menu: Project (replace outdated project items with newer system items), System (replace outdated system items with newer project items), Compressed symbol libraries in the project (replace compressed libraries in the project with libraries from system data).
- Safeguards: if an update would replace newer with older data (by modification date) a message is shown and the user can cancel. Symbol library updates check compatibility (e.g. connection point designations); if incompatible the process stops with a prompt.
**Acceptance:** System library newer than project's: filter "project master data" lists it; Update > Project replaces it.

### PRJ-040 Compressing a project: dialog, schemes and flow `[core]`
**Shall:** Seized Schematic shall remove unused or redundant project data according to a saved compression scheme.
**Details:**
- Purpose: reduce project size by deleting data no longer used after planning. The whole project is processed; a filter may exclude data or limit compression to selected hierarchy levels. The outcome is reported as a system message. Compression checks which data is used and consistent; unused data within the scheme's scope is deleted.
- Entry: File > Extras > Organize > Project > Optimize > Compress project (also project management Compress). Also the settings page under project settings > management > compress.
- Compress dialog: Settings field (drop-down of schemes; [...] opens Settings: Compression). The last used scheme is remembered per project.
- Settings dialog: Scheme (drop-down with toolbar: new with name and description, save, copy, delete, import/export), and a checkbox tree "Data to be compressed" with these 13 top-level groups: general project data removal, device revision, unplaced functions, unplaced connections, placed functions, project database reorganization, completely unplaced devices, unplaced functions lacking main functions, comments, net definition points, revision control, 3D data and protection. Ticking a node ticks all children, except under "Reorganize project" where "Advanced mode" must be ticked separately. Settings must be saved as a scheme. Details of each entry: PRJ-041 to PRJ-043; reorganization: PRJ-012.
**UI:** Dialog "Compress project"; dialog "Settings: Compression".
**Acceptance:** Tick "unused layers", run; layers with no data are gone and a system message reports it.

### PRJ-041 Compressible general project data `[core]`
**Shall:** Seized Schematic shall support the following removals under "remove project data".
**Details:**
- Clear list of search results; clear message management; unused stored external documents and bitmaps; unused structure identifiers (those without project data); unused layers; unused symbol libraries (always applied project-wide); unused forms; unused plot frames; unused parts; unused part variants; languages that are not translation languages removed from multilingual texts; project options set in the project options navigator; element groups (group removed, graphics remain); the macro property on all components; saved data backup directories; output data of manufactured connections; unused part reference data; reset the "automatically generated" property on all pages; connections not on the routing path network (topology); user-defined entries in selection lists such as engraving text or mounting site (only unused user-defined entries; missing entries are not refilled); user-defined properties flagged "do not use anymore"; user-defined segment definitions for pre-planning flagged "not to be used anymore" and actually unused; segment property values no longer configured in their segment definitions (values remain on segments and may still display as placed properties); unused and unnamed user supplementary fields (legacy projects); communication units at PLC boxes (legacy); PLC structure data at PLC auxiliary functions (kept only at PLC main functions); invalid pre-planning links from segments; unused user-defined property arrangements (fixed built-in ones such as default value are kept); AutomationML GUIDs (from PLC configuration exchange); bus data at bus ports not in single-line representation (the bus interface name property is kept for all representations); protected groups (macros and components remain); unused outlines; connection definition points without connections (also on connections that end without a target, e.g. at an angle or T-node); project-specific navigator filter schemes; unused blocks.
**Acceptance:** Create an unused plot frame and a used one; only the unused is removed.

### PRJ-042 Compressible devices, functions and connections `[core]`
**Shall:** Seized Schematic shall support removing unplaced or redundant devices, functions and connections through the compression scheme.
**Details:**
- Revise devices: remove spare devices (all their functions become completely unplaced); remove unplaced duplicate functions (a function that has the same identifying properties as another placed or unplaced one; only the unplaced one is removed); remove unplaced surplus device functions (functions not covered by device templates; devices without device definition/function template are untouched).
- Remove unplaced functions of kind: cable/shield definition; device boxes; device connection points; PLC boxes; PLC terminals; terminals; plugs; terminal strip definitions that contain terminals (terminals kept); plug definitions that contain pins (pins kept); single-line functions; external-representation functions; all other functions; terminal strip definitions without terminals; plug definitions without pins (for male+female definitions removes both pin kinds; for male-only removes male; female-only removes female).
- Remove unplaced connections: incorrect (not connected, partially connected, missing targets); duplicate (a placed connection with identical target info exists); all other.
- Remove placed functions: placeholder objects; macro boxes; terminal strip definitions without terminals; plug definitions without pins (same pin rules).
- Remove completely unplaced devices of kind: general devices, terminal strips, plugs, PLC, cables.
- Remove unplaced functions without main functions: general devices; terminal strips/terminals; plugs/pins; PLC devices/connection points; cables/connections in cable.
**Acceptance:** Unplaced erroneous connection is deleted when "incorrect" is ticked and "duplicate" is not.

### PRJ-043 Compressible comments, net definition points, revision data, 3D data and protection `[core]`
**Shall:** Seized Schematic shall support the remaining compression categories.
**Details:**
- Comments: remove all comments (placed and unplaced).
- Net definition points: delete invalid connections attached to net definition points; merge net definition points (several in one network combine into one holding all connections and properties; on conflict the first graphical point wins); remove superfluous net definition points (not needed to specify connections, e.g. when connections use targeted connectors; if the point carries extra properties, a connection definition point with the same properties replaces it); remove all net definition points and correct connection symbols (e.g. to show target wiring at T-nodes after net optimization).
- Revision control: remove results of property comparison (the internal results list).
- 3D data: part placements without main function; unused connection points at a part placement that are absent from the connection point pattern; routing connections invalidated by optimization; unplaced functions; incorrectly placed or empty mounting surfaces on/in an enclosure caused by part exchange; invalid items and connections in saved layout space views.
- Protection: device protection on all objects; manual change protection; automatic change protection set by filing off subprojects; set by creating pages from macros in pre-planning; set by importing 3D design spaces.
**Acceptance:** Remove protection "filed-off subprojects"; objects previously protected become editable.

### PRJ-044 Cleaning up a project: scheme-based correction runs `[core]`
**Shall:** Seized Schematic shall run scheme-controlled automatic corrections on project data.
**Details:**
- Correction runs fix specific errors at terminals, plugs and so on; only multi-line functions are considered. The whole project is processed; a filter can exclude data or limit to hierarchy levels; settings are saved as schemes for reuse.
- Entry: File > Extras > Organize > Project > Optimize > Clean up project; also project settings > management > clean up. Dialog "Clean up project" has a Settings field ([...] opens Settings: Clean up).
- Settings dialog: Scheme drop-down with toolbar (New asks for Name and Description; save; copy; delete), and an "Extent" checkbox tree with four top nodes: Terminals, Plugs, Connections, PLC. Ticking a node ticks its children. Settings must be saved as a scheme.
**Acceptance:** Tick only "Plugs", run: no terminal data changes.

### PRJ-045 Clean-up corrections for terminals, plugs and connections `[core]`
**Shall:** Seized Schematic shall implement the following corrections.
**Details:**
- Terminals: swap number of targets at defective terminals (where connection points have different target counts or the actual count differs from the connection-point logic, exchange the "number of targets" setting between connection points 1 and 2 if the actual counts match the swapped values); add missing terminal strip definitions (create unplaced definitions for non-default strips, which arise when a tag is entered that has no definition or a definition is deleted while terminals exist); allow identical designations (duplicate terminal designations within a strip are not reported as errors; the function gets an "allow same designations" flag); correct manual saddle jumpers (legacy settings from older versions are moved so that only the terminal at the jumper start holds them).
- Plugs: add missing plug definitions (create unplaced definitions for non-default plugs according to male/female/combined pins; up to two definitions per tag).
- Connections: correct connection symbols outside a defined network (re-enable "specify targets" at T-nodes, double junctions and jumpers no longer in a defined network, e.g. after net definition points were removed manually). To remove all net definition points use compression (PRJ-043).
**Acceptance:** Delete a terminal strip definition with terminals present, run "add missing terminal strip definitions"; an unplaced definition exists.

### PRJ-046 Clean-up corrections for PLC data `[ext]`
**Shall:** Seized Schematic shall implement PLC-related project corrections.
**Details:**
- Write back connection point designations: for all PLC control systems, transfer designations from PLC connection points on overview pages to associated PLC connection points on schematic pages, matched by PLC address; requires those schematic points to be connected to terminals or pins.
- Write back and transfer to connected pins/terminals: additionally write the designations into directly connected pins/terminals in the schematic (plug designation goes into the displayed device tag of the pin/terminal; connection point designation into the pin/terminal designation). Only meaningful when PLC connection points and pins/terminals are drawn separately; the pins/terminals must be inside the PLC box and share the connection points' device tag.
- Set data types: for PLC connection points whose data type field is blank, derive the type automatically from the identifier; filled fields are never touched.
- Synchronize bus interface names: copy the bus interface name entered on one representation type to all other representation types of the same bus port; if representation types already have different names, nothing is changed.
- Synchronize names of physical networks: copy the physical network name from the bus master of a logical network to all slaves in it, overwriting existing values; master/slave are matched by logical network name and configuration project (both must be equal). Export of network structures needs all bus ports of a physical network shown (single- or multi-line) and connected; two check runs verify equal names and full connection.
- Delete superfluous configuration project at bus ports: remove the value when equal to the associated PLC box's configuration project, so that it then follows the PLC box.
**Acceptance:** Enable "set data types" with a blank field and an address like I0.0; the data type is filled and an existing value stays.

### PRJ-047 Data backup principles `[core]`
**Shall:** Seized Schematic shall back up and restore projects and individual master data as packed archive files, with project locking and defined file types.
**Details:**
- Use cases: external data backup and long-term archiving. Capabilities: back up one or more projects with all associated master data and a free-text description (e.g. where it is stored); back up individual master data (dictionaries, parts data, templates, macros, forms, plot frames, symbol libraries); restore with checks whether project settings changed and whether data exists and may be overwritten; unpack packed projects; archive; file off; view messages generated during backup/restore.
- A project must be locked for backup/restore. Backup is therefore not multi-user capable: all editors must leave. Open editors/navigators of the project are closed automatically (project management and page navigator may stay open). Master data can be backed up only when not being edited. Several projects can be backed up together.
- Full UNC-style network paths (server and share names, no aliases) must be supported.
- Backup files are always packed archives (lossless; unlike compression, no data is removed). Extensions by content: project; basic project with master data; symbol library; plot frame; form; macro; parts data; dictionary; user/workstation data; outline. Opening a backup file by double-click starts the application in restore mode. Seized Schematic keeps one distinct backup extension per content type. Split backups are named with numeric parts (.000, .001, ...).
- Master data backup: the central pool entries (dictionaries, parts data, macros, forms, outlines, plot frames, symbol libraries, basic projects) and project-independent settings can be backed up and restored from the central master data pool. Unlike projects, master data cannot be filed off or archived: a copy is always made and the original stays editable. Only when whole projects are filed off or archived are their master data filed off or archived with them.
- Long-term archiving: use the archive function (ZIP-format file). Also export database-independent formats: DXF/DWG, image files, PDF, for the whole project or single pages. Graphical reprints: pages may be exported to widespread picture formats (TIFF, JPEG, BMP) or DXF so that plans can be printed again later.
- Data exchange with subcontractors/customers/employees via media or network: the external file contains all project data (symbol libraries, plot frames, macros ...). On restore, existing data is checked and overwrite confirmed; any drive and subdirectory can be the target.
- Linked data and external documents: on inserting external files (documents, images, hyperlinks) the user chooses between copying into the project (documents under a DOC subdirectory, images by default under an Images subdirectory) and keeping the original with only a reference. A backup setting decides whether referenced files are copied in automatically. Only files in the project directory are part of the backup. Restore puts files back where they were at backup time and warns, naming the newer file, before overwriting.
- Manual vs automatic storing: manual storing (interactive, e.g. inserting an image) never gets overwritten automatically by newer source files. Automatic storing (e.g. during backup) prefers the external reference afterwards, serving as a fallback if the source is unreachable, and updates the stored copy when the referenced file is newer. A [Links] button during backup shows which files are stored and how.
- Legacy conversion: projects from older versions with non-ASCII characters in names of stored master data (forms, plot frames, parts) trigger a prompt "update database index data" on restore/open. Yes: indexes are updated and file names are written correctly (as Unicode) in the project management database, project opens. No: project closes. After conversion the project should no longer be edited in the older version.
**Acceptance:** Back up two projects together; two packed files appear, each with description; restoring checks for existing projects.

### PRJ-048 Backup methods: save additionally, file off, archive `[core]`
**Shall:** Seized Schematic shall offer three project backup methods with distinct effects on the source project.
**Details:**
- Save additionally: copy to another medium; several projects saved in sequence (multi-select in project management); source project unchanged.
- File off for external editing (for handing to subcontractors, end customers etc.): a copy is written elsewhere and the source becomes write-protected (changing it would lose edits when the external version returns). All data stays in place. A user trying to edit it gets a message that the project is filed off and locked. The primary project file changes to the filed-off type (PRJ-002).
- Archive: for completed projects, to free storage: a copy is written elsewhere and the source project is deleted from the disk except one information file; the primary file changes to the archive type.
- On file-off a check for changed project settings is performed; if differences exist, the comparison message is shown and stored in message management.
- Messages during backup are kept as system messages.
**Acceptance:** After file off, the project cannot be edited and shows the filed-off icon.

### PRJ-049 Back up projects dialog (and create basic project dialog) `[core]`
**Shall:** Seized Schematic shall provide one dialog for backing up projects and creating basic projects.
**Details:**
- Entry: File > Back up (selected project), project management Back up (multi-select); basic project via Extras > Organize > Project > Back up > Create basic project.
- Fields: Selected projects (list; for basic projects only the one project); Description (text stored with the backup and displayed at backup/restore); Method (save additionally / file off for external editing / archive: only for backing up; "generate basic project": only for basic-project creation, original stays and a basic project file is created in the backup directory); Backup file name (default = project name; picker; for a project in a subdirectory of the project directory the dropdown offers the plain project name first and then a name built from the sub-path with dots plus the project name; not editable when several projects are selected; maximum 260 characters including path); Backup directory (any drive/folder, folder picker, path-variable insertion); Automatically copy referenced files (checkbox: non-stored referenced documents and images are copied into the project, under DOC and Images subdirectories; each in its own subdirectory named after the source directory; manually stored ones are prefixed "M"); [Links] button (dialog to copy referenced files into the project manually).
- Settings are remembered per project and proposed next time. With multiple projects they are packed one after another.
**Acceptance:** Select 2 projects: file name field not editable and each backup uses its project name.

### PRJ-050 Restoring projects `[core]`
**Shall:** Seized Schematic shall restore backed-up projects from the File view or from project management with overwrite protection.
**Details:**
- By default all master data is restored per project and then compared with the master data pool; on differences the user decides which to use.
- File view: Open > Browse, filter for backup files, multi-select allowed; then the Restore project dialog.
- Project management: Organize > Restore; choose the backup directory; the list shows backed-up projects (for split backups only the first part is listed); multi-select.
- Dialog fields: Projects (list), Target directory (path variables allowed), Subdirectory (read-only: the sub-folder the project lived in when backed up, blank if none), Restore in subdirectory (checkbox; disabled if no subdirectory was stored; if the folder does not exist, prompt to create), Project name (editable only for a single project, to avoid overwriting; empty and fixed for multiple), project-management variant additionally Backup directory, [Show contents] (see PRJ-053) and Description (read-only text saved at backup).
- Multiple projects are restored one after another.
- Overwrite rules: project exists and is not open: message and the user decides. Exists and is open by the current user: message; on confirmation the open project is closed, overwritten with the old data and reopened, losing current changes. Exists and is open by another user: message and the restore is canceled.
**Acceptance:** Restore onto a project open by another user; the operation is refused.

### PRJ-051 Opening and unpacking packed projects `[later]`
**Shall:** Seized Schematic shall open or unpack packed project files.
**Details:**
- Via Open > Browse with the file type "packed project" (or double-click the packed project file): the project is unpacked with a cancellable progress bar and then displayed in the page navigator. In project management, select a packed project and choose Organize > Unpack.
**Acceptance:** Double-click a packed project; it unpacks and opens.

### PRJ-052 Backing up and restoring master data `[core]`
**Shall:** Seized Schematic shall back up and restore single master data categories.
**Details:**
- Entry: File > Extras > Organize > Master data > Back up / Restore.
- Categories: dictionaries, symbol libraries, project-independent settings, macros, plot frames, outlines, forms, basic projects, parts data. Graphics in plot frames/forms are only backed up if embedded; referenced graphics cannot be saved.
- Back up dialog: Master data type; Directory (default is the master data directory from user directory settings; picker; path variables); table of master data in that directory (sortable ascending, descending or original order; select items); Back up subdirectories (checkbox); File name (target backup file; picker); Description; Target directory (any location; path variables).
- Restore dialog: Master data type; Backup directory; list of backed-up files (select to restore); [Show contents]; Description; Target directory; Subdirectory (as at backup); Restore in subdirectory (checkbox; disabled when the data was backed up from a top-level master directory such as the symbol directory; enabled when a sub-folder of it was used, in which case it is proposed; on: restores into the original sub-folder; off: directly into the target directory; missing folder triggers create prompt).
**Acceptance:** Back up a symbol library from a sub-folder; restore with checkbox on recreates the sub-folder.

### PRJ-053 Contents of backup file `[later]`
**Shall:** Seized Schematic shall show the contents of a selected backup file.
**Details:**
- Dialog shows the backup directory and the backup file name above a list of all backed-up elements; entries without a directory live in the project/master data directory, others show their sub-path. Opened from [Show contents] in the restore dialogs.
**Acceptance:** Show contents lists every element of a project backup.

### PRJ-054 Multi-user operation and conflict handling `[core]`
**Shall:** Seized Schematic shall let several users edit one project concurrently and notify them of conflicts.
**Details:**
- All users have simultaneous access to project data; the project management shows who is working on a project; when several users want to edit the same data they are notified; they can e-mail the others.
- Projects must be opened in default mode for multi-user work (exclusive excludes others).
- Conflict message: attempting to edit data held by another user opens a conflict dialog stating editing is not possible and listing the holders (name, telephone, e-mail, workstation). Data is still viewable; after closing the dialog the related property dialog opens read-only. When the other user finishes, the data is released; a refresh shows the changes and also re-enables fields of an open property dialog. The dialog is useful only if all users entered their user data (PRJ-057).
- Project-wide exclusive operations (only one user, others get the conflict dialog naming that user): editing project properties; changes in a layout space; opening structure identifier management; compressing, saving or restoring the project by another user; synchronizing master data (since all master-data references change). Exception: several users can still be in structure identifier management and then edit the structure descriptions 1 to 3 and supplementary fields 1 to 10 of identifiers (one user per identifier at a time); all other functions there are grayed out.
- Connection generation: only conflicts when two users update the same connections/pages simultaneously (second user is informed and must regenerate). No conflict when one updates connections while another edits a device on that page, or when they update different pages.
- Undo: each user can undo only their own actions; if someone else changed the object afterwards, undo is refused with a message.
**Acceptance:** Two users edit different pages: no conflict; same device: second gets dialog.

### PRJ-055 Data locking rules in multi-user operation `[core]`
**Shall:** Seized Schematic shall lock edited data at object granularity so others can read but not change it.
**Details:**
- Changing any property of an object locks all of its properties against change (read still allowed); the lock is released right after editing.
- Pages and layout spaces: only when a page/layout space or an object on it is being edited is the page (and all functions on that page) locked for others. Opening an already open page does nothing special; viewing page properties does not conflict; only attempting to edit device properties or page properties triggers the conflict dialog.
- Functions edited in navigators are locked; if placed, their page and all its objects are locked as well. Parent and child tree nodes are not locked unless placed on the same page. Example: user A can rename terminal strip definition X1 (placed on page 8) to X5 while user B edits a single terminal of that strip on page 6; only the definition is renamed. Renaming the whole strip via the device tree node and entering the new tag locks all functions with that tag for others.
**Acceptance:** Renaming a strip definition while another edits one of its terminals does not rename the terminal.

### PRJ-056 Conflict dialog and conflict e-mail `[ext]`
**Shall:** Seized Schematic shall show users in conflict and let the user e-mail them.
**Details:**
- Dialog table: Sign-in name, Name, Phone, E-mail (from user settings) and Computer name (network identification). If a project-wide revision is in progress the responsible user is listed. Standard table context menu plus "Send e-mail message".
- Prerequisites: a mail client set as default mail app; project opened in default mode; users' data entered.
- Send to one: select the row, choose Send e-mail message; if the mail service profile is not yet chosen, a profile dialog appears; the mail client opens with recipient pre-filled and subject "Multi-user conflict". Send to all: select the entire e-mail column and use the same command; all addresses are filled in.
**Acceptance:** Select the e-mail column with 2 users; the new mail has 2 recipients and subject "Multi-user conflict".

### PRJ-057 User code and address settings `[core]`
**Shall:** Seized Schematic shall store user identity data used for multi-user conflicts and for automatically filled properties.
**Details:**
- Settings path: user settings > Display > User code / address. Fields: Code, Name, Sign-in name (read-only; the operating system login, or the rights-management login if rights management is used), Phone, E-mail, Customer number, and "Use sign-in name for changes".
- "Use sign-in name for changes": when on, the sign-in name is written to auto-filled properties such as Creator and Last editor of projects, pages, forms, plot frames etc.; when off, Code and Name entries are written instead. If off and Code/Name are empty, a message appears and the option is switched on.
**Acceptance:** Turn the option off with code "AB": new pages record creator "AB".

### PRJ-058 External editing: concept and behavior `[ext]`
**Shall:** Seized Schematic shall export project or parts-database data to an external file for editing in another program and re-import the changes.
**Details:**
- Exchangeable data: project data (pages, functions, connections, etc.) and parts management data. Import can also create new data (pages, functions, new parts). Which data participate is defined in schemes (PRJ-061).
- Each export covers one object type chosen in the scheme (e.g. devices, cables, pages, path function texts; in parts management: parts, accessory lists, addresses, drilling patterns, ...).
- Output is unformatted; only the order of editable columns is configurable. Sorting: cross-referenced functions together; pages in project sort order. Connection definition points without a device tag cannot be output.
- Import and export can also run via automation actions.
- Informational columns ignored on import: for functions - the full device tag, the function type, the schematic position (page, path, row), the textual function definition and symbol, automatic function text, automatic symbolic address, determined symbolic address; for pages - full page name, page type.
- Output type options (in the export dialog): "Edit in external application and reload" can be chosen only if the scheme defines a target application or the file type is a spreadsheet; the program stays open in the background; when the external application is closed a prompt asks whether to re-import; the Target file field is cleared and disabled in this mode.
**Acceptance:** Export pages, edit a page description externally, re-import, see the change; changing the full page name column has no effect.

### PRJ-059 Spreadsheet templates for external editing `[ext]`
**Shall:** Seized Schematic shall format spreadsheet exports from a template file.
**Details:**
- A template is a spreadsheet with a data table containing two mandatory placeholders (one for headers "#H#" and one for data "###") and a second "format" table assigning formats per marker. Markers: #H# headers; ### data; #ID# object ID; #HD# automatically added header data (e.g. function definitions for connections); #F# footers; #RO# properties not written back (read-only); #RW# properties written back (editable). If the format table is absent all properties are formatted like the data placeholder cell. Filled cells define the formatting; column order comes from the scheme.
- After a successful export all columns are auto-sized. Macros stored in the template are carried over to the target file. Output can be opened by any office application that reads the format.
**Acceptance:** A template with bold #H# cell yields bold headers.

### PRJ-060 Exporting data for external editing `[ext]`
**Shall:** Seized Schematic shall export selected project or parts data through an Edit-externally dialog.
**Details:**
- Project data: a project is open, a navigator shows pages/records, and one or more are selected; File > Export > Project data > External editing > Properties. Dialog: Settings (scheme drop-down, [...] opens scheme settings), Language (export language), Target file, Output type group (e.g. just write file; edit in external app and reload; options per PRJ-058). Progress bar shown. Depending on settings the user may have to finish external editing before continuing.
- Parts data: in parts management with a parts database opened, Extras > Edit properties externally > Export data (all records of the scheme's object type), or select records/nodes and use context menu Export data (selected only; selecting a node includes all records under it).
- Only schemes for the relevant object type of that export path are offered; others must be created.
**Acceptance:** Export selected parts only; file contains exactly those records.

### PRJ-061 Scheme setup for external editing `[ext]`
**Shall:** Seized Schematic shall let users define external-editing schemes that determine object type, file type, target file, template and exported properties.
**Details:**
- Entry: user settings > Interfaces > External editing, or from the Edit-externally dialog's [...] button (also from parts management).
- Steps: pick a scheme or create a new user-defined one by selecting the object type; choose File type; [Options] for file-type-specific settings; Target file (path and name, picker); for spreadsheets a Template file; Data tab: select exactly one source object in "Available format elements / Source object" and move it to "Selected format elements" (for parts management a property selection dialog then lets the user choose several properties); repeat for further elements; order via toolbar buttons.
- Prepared schemes do not exist for each object type.
**Acceptance:** Create a scheme for cables with chosen properties in a chosen order; export honors that order.

### PRJ-062 Importing externally edited data `[ext]`
**Shall:** Seized Schematic shall re-import externally edited project and parts data.
**Details:**
- Added rows: new objects (function, page, part, part sub-object such as function templates, drilling patterns, accessories) require their row to be included in the spreadsheet's named import range (a named range in the spreadsheet); sub-objects are given in the second column and must follow their main object. Identification and allowed values for each object and sub-object follow the parts data import action documentation.
- Project data: export without "edit in external app and reload", edit, save; with the target project open use File > Import > Project data > External editing > Properties, pick the file; progress bar for large volumes.
- Parts data: in parts management with the target database open, Extras > Edit properties externally > Import data; dialog fields: File name(s) (multi-select), Record identification group (by object ID of the parts management, or by name; name is used for data created in external systems), Import group (options for treatment of new and existing records). Messages report newly created records, records already present and missing data.
**Acceptance:** Import a file with a new part row; a new part is created and a message says so.

### PRJ-063 Creating new objects through spreadsheet round trip `[ext]`
**Shall:** Seized Schematic shall create new functions, parts and part sub-objects by adding rows to an externally edited spreadsheet and re-importing it.
**Details:**
- Use the "edit in external application and reload" output type. For new functions choose a scheme whose object type is all functions (a default "device" scheme exists); for new parts a scheme with object type parts (a default scheme exists; another default covers parts including function templates).
- Each exported row carries an object key in its first column of the form `<type>/<object id>`. New row procedure: duplicate an existing row, edit identifying columns (functions: full device tag and displayed device tag; parts: part number and variant), and set the object id part of the key to 0 (e.g. a new function `17/0`, a new part `117/0`).
- Sub-objects of parts (e.g. function templates) have no first-column key; their key is in the second column in the form `<sub type>/<parent type>/<sub id>/<parent id> (<parent type>/<parent id>:<sub type>/<sub id>)`. To add one, duplicate a sub-object row, edit its function template (category / group / definition) column, and set both object ids to 0 (e.g. `99/117/0/0 (117/0:99/0)`).
- After adding rows the named range of values to import must be widened to cover them (via the spreadsheet's name manager).
- After saving and closing the spreadsheet, the user is asked to confirm importing; new parts appear in parts management; new functions appear as unplaced functions in the device navigator.
**Acceptance:** Duplicate a function row, set key to 17/0 and change device tag; after import a new unplaced function with that tag exists.

### PRJ-064 External-editing scheme dialog, General tab, Data tab `[ext]`
**Shall:** Seized Schematic shall provide a settings dialog to manage external-editing schemes.
**Details:**
- Entry: from the Edit-externally dialog ([...] next to Settings), user settings > Interfaces > External editing, or from parts management.
- Scheme drop-down with toolbar (new, save, copy, delete ...). Object type (read-only after creation: chosen when the scheme is made via New; project export offers types such as devices, cables, path function texts; parts management offers parts, addresses, drilling patterns, ...).
- General tab: File type (drop-down: spreadsheet files (xlsx/xlsm), tab-delimited text, tab-delimited Unicode text, XML exchange file); [Options] opens type-specific settings; Target file (path with path-variable insertion); Template (for spreadsheet type only; path with path-variable insertion).
- Data tab: for project data: Category drop-down (type of property shown), Find text filter (clear to restore), Available format elements (single selection only), move right to add. For parts data: Source object list: an object type outputs its own data and that of associated objects (function templates, drilling patterns, accessories ...); an indexed node (e.g. "function template [4]") addresses one particular sub-object; moving a source object right opens a property selection dialog (multi-select) to choose its properties. Selected format elements table shows name and "Changeable" yes/no; toolbar: delete, move to beginning, move to end, up, down, exchange two selected entries.
- Spreadsheet options dialog: Include column header (No: no headers; Only property name e.g. "DT (full)"; Complete: relation prefixed, e.g. "Cables / DT (full)"); Calculate formulas after the export (auto-evaluates template formulas; requires the spreadsheet application installed and a template in use). Also used for parts and labeling output.
- Text options dialog (tab-delimited text, Unicode text, XML exchange): Application (program used to open the file; picker with path-variable insertion).
**Acceptance:** Select "Complete" headers: the header reads "Cables / DT (full)".

### PRJ-065 Edit externally dialog and parts-data import dialog `[ext]`
**Shall:** Seized Schematic shall provide an export dialog and a parts-import dialog for external editing.
**Details:**
- Edit externally dialog fields: Settings (all user-defined and predefined schemes for the relevant object types; [...] edits/creates); Object type (read-only); Language (all project languages / all languages: multilingual data output for each configured language, on import only the imported languages are replaced and others remain, translation must be started afterward; or one specific language); Target file (path with variable insertion; for page exports the path variables "project directory complete" and "project name" are empty because they can change independently); Output type: Export (write only, e.g. for editing elsewhere), Export and start application (open directly or view then rework elsewhere), Edit in external application and reload; "Apply to entire parts management" (only from the parts-management context menu: extends the selection to all records of the object type, e.g. selected parts become all parts).
- Import parts data dialog (not shown when "edit in external application and reload" was used): File name (multi-select); Record identification: via object ID (default), or via name (parts by part number and variant; addresses by short name; used for data from external systems); Import mode: add new records only; replace existing records only (new ignored); replace existing and add new. Replacement is complete record replacement.
**Acceptance:** "Replace existing records only" with a new record in the file adds nothing.

### PRJ-066 Project verification: concept and procedure `[ext]`
**Shall:** Seized Schematic shall verify an incoming project against a comparison project and quality checks.
**Details:**
- Scenario: participants (client, supplier) exchange a project; the receiver checks whether the returned state meets requirements: free of errors (no scheduled check run produces messages), project settings unchanged, project data properties unchanged, conforming to planning specifications. If it does not, a message report documents the deviations. If the comparison project came from a different program version, settings/changes involving newer features may not be reported.
- Comparison project: the unchanged original, or a copy generated from it; allowed types: standard, editable (including revision), filed-off, completed, reference, temporary comparison projects, revision projects with change tracking. Incoming project: the project to check (either one's own against a standard, or one returned from a third party).
- Steps: (1) generate a reference (completed) project from the original, or use a standard project; (2) send original, get incoming back; (3) create a settings comparison scheme; (4) create a properties comparison scheme; (5) create a check-run scheme for verification; (6) verify; (7) results appear in a Project verification results dialog and in message management, and are attached to the incoming project; results can be copied from message management to other applications.
**Acceptance:** Run all steps on a pair of projects; results dialog and messages appear.

### PRJ-067 Verification schemes and Verify project dialog `[ext]`
**Shall:** Seized Schematic shall let users define comparison and check schemes and run a verification from project management.
**Details:**
- Entry: project management > select incoming project > Extras > Verify project (requires a project management database and loaded directories, and access to the original).
- Settings comparison scheme: [...] next to "Compare settings"; New scheme with a name; a tree "Settings to be compared" mirroring all project settings with a checkbox each (tick = compare); save.
- Properties comparison scheme: [...] next to "Compare properties"; New scheme; tabs for property groups: Device, Connections, Graphic, Pages, Potentials, Project; move properties from "Do not compare" to the compared list; save.
- Check-run scheme: [...] next to "Perform project checks"; New scheme; select a message class in the Class column to display its messages; per message, Category (error / warning / note) and Type of check (online and offline / offline only / no); save.
- Dialog fields: Select comparison project (field with New button and file picker); Compare settings (checkbox + scheme drop-down + [...]); Compare properties (same); Perform project checks (same); Compare project structures (everything in the structure tab); Compare layers (+ "report new layers", enabled only when layer comparison is on; a DXF/DWG import is one way new layers appear); Stop at the first difference (all selected comparisons and checks stop at the first difference relevant to settings/properties; the results dialog then shows which actions could not run).
- Tip: settings alone can be compared using the settings search, which shows a combined tree for all opened projects.
- Result: overall result in the results dialog; detail in message management.
**Acceptance:** With "stop at first difference" on and a differing setting, the results dialog lists skipped checks.

### PRJ-068 Project verification results `[ext]`
**Shall:** Seized Schematic shall summarize verification outcomes in a results view and in message management.
**Details:**
- Results table with a Description column, one row each for: comparison of settings; comparison of properties; comparison of project structures; comparison of layers; project checks (extra statistics such as error counts and check scheme are in the Status tab). Selecting a row shows a message description beneath. Detailed results go to message management.
- Status column per row (and overall): all correct (no setting/property differences and no check messages); warning (differences found and/or check messages generated); warning "not completed" (comparison/check not selected, or interrupted because "stop at first difference" hit a difference).
- Settings comparison scheme dialog: Scheme drop-down + toolbar; tree "Settings to be compared" mirrors project settings; a ticked entry means that setting and all subordinate settings must be equal in both projects.
**Acceptance:** A differing setting makes the settings row show warning and the overall status warning.

### PRJ-069 Comments: concept and review workflows `[core]`
**Shall:** Seized Schematic shall support review comments on project pages shared among users and exchangeable with reviewers without the application via PDF.
**Details:**
- Comments are stored in the project and visible to all users. Comment forms: text, rectangle or polygon on a page; or unplaced text comments created in the navigator (placed later). Comment text and reply texts are multilingual and translatable (translation includes them when the translation scope setting for free texts is on).
- Default display: comments created in the application sit on one default comment layer, imported PDF comments on another; layer management controls visibility and printing of each.
- Individual or all comments can be deleted; a History tab records who changed what and when; each comment has a status and replies.
- Workflow A (PDF): editor exports the project as PDF, reviewer adds comments in a PDF viewer, returns it, editor imports the PDF comments, processes and marks them in turn, and finally deletes all comments.
- Workflow B (in-app): editor saves and sends the project, reviewer opens it with the application, adds comments, saves and returns it, editor processes and marks them and finally deletes all.
**Acceptance:** Export PDF, add a PDF comment externally, import it, see it in the comments navigator.

### PRJ-070 Inserting comments on pages `[core]`
**Shall:** Seized Schematic shall insert comments as text, rectangle or polygon on an open page.
**Details:**
- Needs an open project, an open page and the comments navigator open.
- Text: command Insert > Text > Comment; property dialog with Comment tab (Comment text) and Format tab (formatting); OK; click to place; repeat until canceled (Esc or cancel-action context item).
- Rectangle: choose Rectangle in the comment drop-down; click start point, drag to end point; then comment text and format; OK; cancel to end.
- Polygon: choose Polygon; click start and subsequent points; finish with Space or "complete polyline" context item; then text and format; OK; cancel to end.
- Closed graphics (rectangle, polyline) and graphics with line segments can use a cloud-shaped line type (selected in the Format tab, display property line type).
**Acceptance:** Insert a polygon comment with a cloud line; it appears on the page and the navigator.

### PRJ-071 Unplaced comments and placement `[core]`
**Shall:** Seized Schematic shall allow text comments to exist unplaced and be placed later or un-placed.
**Details:**
- Create: in the comments navigator select a comment or other tree level and choose New, enter text in the Comment tab; the comment appears under the "Unplaced" tree level.
- Place: select one or more unplaced comments, choose Place (or drag and drop onto a page), click the position; thereafter the comment appears on the page and in the navigator under that page.
- Delete placement: select a placed text comment (graphic or navigator) and use Delete > Placement; the graphic is removed and the comment returns to unplaced.
- Graphic comments (rectangle, polygon) can only be placed comments; their placement cannot be removed separately; they can only be deleted completely.
**Acceptance:** Delete placement of a text comment; it appears under Unplaced; rectangle comments lack this option.

### PRJ-072 Importing PDF comments `[core]`
**Shall:** Seized Schematic shall import comments from a reviewed PDF export back into the project.
**Details:**
- With the project open: Tools > Comments > Import, choose the PDF; or File > Import > Project data > Comments > PDF comments. If comments would be added or overwritten, a confirmation prompt appears.
**Acceptance:** Import a PDF with 3 comments; 3 comments appear.

### PRJ-073 Editing and deleting comments `[core]`
**Shall:** Seized Schematic shall edit and delete comments from pages or the navigator.
**Details:**
- Edit: select a comment (page or navigator) > Properties: change comment text, add reply, change status; Format tab for placed comments.
- Delete: select one or more comments, or the project node in the navigator, choose Delete and confirm; the selected comments or all comments of the project are removed. Alternative: compression with the comments option (PRJ-043).
**Acceptance:** Delete at the project node removes every comment.

### PRJ-074 Comments navigator `[core]`
**Shall:** Seized Schematic shall provide a comments navigator with tree and list views.
**Details:**
- Opened via Tools > Comments > Navigator, or from any editor via View > Navigators > Open > Comments.
- Filter drop-down (applies to tree and list; "not activated" disables; [...] opens the filter manager for create/edit/delete/copy/export/import; context menu Deactivate / Activate <name> as in project management) and quick input rows per criterion.
- Tree: comments arranged under the project pages they refer to; replies shown below their comment with a distinct icon. List: all comments; "Configure representation" selects shown properties (author, status, placement ...) and sorting.
- Context menu: Select all (list), New (unplaced comment), Delete (prompt; all selected comments or all under a selected tree level, placed and unplaced), Go to (graphic) (jump to the comment on its page), Place, List with preselection (tree only; list opens with an automatic filter of the current selection), Select in tree (list only), Properties, plus standard table items.
**Acceptance:** Go to (graphic) on a comment opens its page and shows the comment.

### PRJ-075 Comment properties: Comment tab and History tab `[core]`
**Shall:** Seized Schematic shall show comment data and an audit history.
**Details:**
- Comment tab: Author (sign-in name of the creator, read-only), Creation date, Modification date, Comment text (editable; also used to create a new comment), Status (from PDF or set in the app; editable), Replies (list with author and modification date; edit or add via the reply text property).
- History tab: newest changes first. Columns: Status icon (new = value added, e.g. a reply; deleted = value removed; changed = value modified), User name (sign-in name), Modification date, Property, Previous value, New value.
**Acceptance:** Change the comment text; History shows a "changed" row with old and new text.

### PRJ-076 Defined working sections (filtered editing scope) `[ext]`
**Shall:** Seized Schematic shall restrict a user's visible and editable scope within a large project to a defined working section described by a filter scheme.
**Details:**
- Purpose: transparency, speed and concurrent editing for large projects. Division criteria are stored in filter schemes. For structure-identifier projects, any combination of existing structure identifiers can be used; additionally, pages, layout spaces, functions and connections can be filtered by trade. Sequentially numbered projects can only be divided by trade. Criteria can be combined logically (e.g. one identifier and one trade), and values may use wildcards ("*" and "?") so substructures are captured in one expression.
- Selection: without rights management each user picks their own section; with rights management a project administrator assigns sections centrally. Navigators then show only matching pages, devices etc. Editing can be extended temporarily to the whole project. The title area of navigators shows a percent prefix before the project name when sections are active.
- On open: if section selection is active for a project, the Define working sections dialog appears at once. In multi-user use, the "all editors" column shows whether another user has already chosen a section (not whether another user has opened the project). On program restart with auto-opened projects that use sections, a message is shown.
- Whole-project operations (e.g. device numbering "apply to entire project") only affect the user's section while a section is active; to affect the whole project, enable "entire project" temporarily (File > Collaboration > Defined working sections > Activate > Entire project) and disable it afterward. "Go to (graphic)" can still jump to objects outside the section (e.g. from a report page to its schematic page).
- Connection update (manual or automatic) only affects the current section; a connection belongs to a section when one of its targets does. Out-of-date connections elsewhere may yield wrong reports, so extend to the entire project before updating them.
- Reports: "generate project reports" evaluates reports lying fully or partially in the section. Report pages outside cannot be created, deleted or updated (also model views). Report blocks update entirely or not at all; the block's start page must be inside the section. For whole-project reports extend temporarily. Recommended: output section reports into a separate report project; whole-project reports into another project or in place (e.g. regenerated overnight).
- Devices and terminal strips without structure identifiers are listed under "Without structure identifier" in the device navigator; they can be selected by an empty identifier filter value. A newly entered structure identifier is available as a filter criterion immediately but is not added to the current scheme automatically.
**Acceptance:** Activate a section with "=A*"; navigators list only pages with function designation starting with A.

### PRJ-077 Define working sections dialogs (user and administrator) `[ext]`
**Shall:** Seized Schematic shall provide dialogs to choose and to administer working sections.
**Details:**
- Entry: File > Collaboration > Defined working sections > Define > Define; and "Define as project administrator" (requires rights management and the permission). After choosing, enable via Activate > "Activate selected defined working sections".
- Table columns: Status (green check = does not overlap any other section; yellow warning = part of it is also in other sections; "overlap" means shared objects such as pages, layout spaces, pre-planning segments; overlap forbids subproject creation); Scheme (names of filter schemes); Description; Revision (current revision if revised); All editors (other users who chose a section; in the admin dialog editable: add or remove editors, comma-separated, via a selection dialog or manual entry, copy/paste across cells; typed names must exist in rights management; user names are stored upper-case); My defined working section (checkbox choosing the scheme); Locked by (cause if locked, e.g. section filed off as a subproject).
- Checkbox "Work temporarily in entire project": extends editing to the whole project; off restricts to the chosen section.
- Admin dialog: Edit button opens a filter dialog to create/edit schemes (all structure-identifier properties and the trade property available); Import/Export of schemes as XML. Even an empty structure identifier defines a section that can be chosen.
- Trade rules: a section for the general fluid power trade also includes the specific trades hydraulics, pneumatics, cooling and lubrication. Pages carry a "General" trade as well (default for generated report pages); when filtering by a specific trade, pages with the General trade are included.
**Acceptance:** Scheme with trade "Hydraulics" lists pages with General trade too.

### PRJ-078 Select editor dialog `[ext]`
**Shall:** Seized Schematic shall let an administrator assign editors to a working section.
**Details:**
- Permission group drop-down limits the table to members of the chosen group. Table "Edited by" lists users of rights management with Name and Description, plus users already entered manually but unknown to rights management. The Assign checkbox grants or removes edit authority for the current section.
**Acceptance:** Assign two users; the All editors cell shows them comma-separated.

### PRJ-079 Subprojects: concept and Subprojects dialog `[ext]`
**Shall:** Seized Schematic shall split large projects into subprojects that can be edited offline or by external editors.
**Details:**
- Where defined working sections suit internal teams on a good network, subprojects suit external editors without network access or offline work: subprojects can be stored on local media via backup or sent out.
- Each defined working section (set up beforehand by the administrator and activated) is a possible subproject. Sections must not overlap (shared pages, layout spaces, pre-planning segments); status icons indicate separation.
- The Subprojects dialog (File > Collaboration > Subprojects > Store / file off > Store / file off subprojects) works only on exclusively opened projects. If not exclusive, the project is closed and reopened exclusively automatically; if that fails, a message appears and the action aborts.
- Dialog: Project (read-only name). Table: status, subproject number, scheme name, description, and a Directory column (default: project directory; [...] picks another target directory, remembered in the source project) and Only extend checkbox (applied before filing off: objects in the new subproject get change protection so only additions are possible, not modification or deletion). Numbers are assigned consecutively in section order, zero-padded (e.g. Project#003); a section added later gets the next free number.
- Status icons: cannot be filed off (scheme criteria not used in project); overlaps but can be filed off; overlaps with an already-filed-off section so cannot be filed off; stored; filed off; not an editable project (e.g. backed up separately) so cannot be filed off; cannot be filed off because the section is being revised.
- Buttons: File off (greyed if an overlapping section was already filed off), Store (multi-select), Update (store new states of subprojects without filing off again).
- Original and subprojects must not be renamed, moved or deleted (warning with abort option, e.g. from project management), as the association would be lost. Project-wide data/settings/master data must not be changed in the original or subproject until all subprojects are stored.
- Sub-subprojects: a subproject's sections are reset, so new sections must be defined to divide it further; numbers append with another separator and zero-padding (e.g. Project#003#002).
- Cross-references to counterparts in the original project are kept in an "external cross-reference" property on interruption points, PLC connection points, coils etc., shown automatically on the first properties tab after filing off. A "@" in the value marks the position of the reference in the cross-reference list; several targets give several lines; contact-image references include the contact image symbol with connection point designations. A project setting (cross-reference settings) defines an optional prefix string to distinguish external cross-references.
**Acceptance:** Two overlapping sections: filing off one disables filing off the other.

### PRJ-080 Filing off subprojects `[ext]`
**Shall:** Seized Schematic shall create subprojects from selected non-overlapping sections.
**Details:**
- Select the sections in the dialog and click File off. Effects: the subproject is entered as user of the section (shown by number); the section is blocked for others and cannot be selected; the subproject is created with the "only header data" copy mode so properties, settings and master data are inherited, and all pages, layout spaces and pre-planning segments of the section are copied in; the original project's name is stored in a "subproject of" project property plus the subproject number; functions and interruption points with a cross-reference to an object outside get the external cross-reference property and are change-protected; in the original, the section's pages, layout spaces, pre-planning segments and structure identifiers receive change protection and show the subproject number; the subproject appears in the page navigator as original name plus number (three digits, e.g. Project#003). It can then be edited directly or handed out as a backup.
**Acceptance:** After filing off, the original's section pages are protected and the subproject contains copies.

### PRJ-081 Storing subprojects back `[ext]`
**Shall:** Seized Schematic shall merge edited subprojects back into the original project.
**Details:**
- Select filed-off subprojects (multi-select) and click Store. Pages, layout spaces and pre-planning segments are copied 1:1 into the original, overwriting the originals; external cross-references and the section's change protection are removed; the subproject number is removed as section editor; the subproject ceases to exist.
- If the protected section was modified in the original, or the subproject contains pages etc. outside its section, a prompt asks whether to store anyway; module-specific check messages are written to message management so the user can abort and jump to the offending objects.
- Afterward the user may need to correct the sorting of structure identifiers and update or create reports. Subprojects can be created again later.
**Acceptance:** Edit a page in a subproject, store; the original page equals the edited one and protection is gone.

