# Harness Design: Projects, Variants, Revisions, Rapid Prototyping and Cable-Assembly Specifics

## Overview
The Seized Schematic harness design module is a separate project-based environment for designing 3D wire harnesses, 2D manufacturing layouts (nailboards), cable-assembly drawings and manufacturing reports. A harness project holds variants, 3D design documents (workspaces and workdesks), derived 2D documents, reports and arbitrary attached files; parts are placed from a component library that is kept apart from the project. This area specifies the project container (creation, templates, backup, cleanup, revisions, multi-user rules), variants and electrical configurations, the 3D design workspace/workdesk and its generic commands (placing, routing, constraints, views, selection, import/export), and the cable-assembly flavor of the same product (cablespace, rapid prototyping parts, cable units). It connects to the ECAD side through wire-list / name imports and to the mechanical side through 3D model import. Part definitions themselves belong to the component-library area; the 2D nailboard layout and report content belong to other harness areas.

## Concepts and data model

| Entity | Key attributes | Rules |
|---|---|---|
| Component library | Structure of library items (parts) usable in harness projects; managed in a separate library application | A project may reference several libraries; one is the *active library* |
| Library connection | Small file describing how to reach a library (file-system based or SQL-server based) | Stored in a per-user shared connections folder; a project lists the connections it uses |
| Project | Name, location, project folder (= location + name), creator, description, creation/modification dates, last-modifying user, active library, free properties, preview image, settings | Self-contained: every placed or imported object is copied into the project folder, so a project opens without its libraries |
| Variant | Name, creator, description, dates, electrical configurations, variant-specific attached documents | Represents a mechanical configuration of the product. Contains its own workspaces, workdesks, nailboards, cable drawings, reports |
| Electrical option | Name, description | Project-wide list; assignable to electrical objects |
| Electrical configuration | Name, set of electrical options, number (part number), description | Per variant; acts as a filter on 3D documents; not used by cable drawings |
| Workspace | 3D document with mechanical 3D models and harness design | Source for nailboards, cable drawings, reports |
| Workdesk | 3D document with locked-by-default Z axis imitating a 2D manufacturing drawing | Source for the same outputs; can spawn an independent workspace |
| Nailboard / Cable drawing | 2D documents derived by flattening a 3D document | Show up-to-date/outdated status |
| Report | Manufacturing report derived from a 3D document | Show up-to-date/outdated status |
| Attached document | Any external file (mail, PDF, spreadsheet, word-processor file, image, contract) | Project level or variant level |
| Revision node | Read-only snapshot of a document, named `<doc name>[major.minor]` | Lives below the un-revisioned document |
| Wire harness / cable unit | Named grouping of objects (wires, cables, connectors, bundles, special components, leading parts, surface protections, ties, labels...) | Prerequisite for deriving nailboards, cable drawings and reports; an object belongs to at most one cable unit |
| Project BOM ID | Project-wide identifier of a part | Same part number gets the same ID regardless of source library |
| Path (organizer / source object) | Bundles, wires, cables, surface protections, looms, wrap tapes, flexible tubing, twists | "Source objects" are routed through "target objects" (bundles, twists, surface protections, leading parts, clips, cable ducts, cable trays) |
| Control point | Virtual point shaping a path; end point, inner point, or shared point (shared by two or more organizers) | Not a physical part, not in BOM |
| Constraint | Master/slave relation between objects or control points; simple or offset type | Moving a master moves its slaves, not vice versa |
| Saved view | Slot with name, description, camera, visibility, cutting planes, permanent-highlight state | First eight slots bound to function keys |

General invariants:
- Document states: *opened for edit by one user*, *read-only for other users*, *read-only revision*, *out-of-date* (derived documents).
- Modified unsaved documents are flagged with an asterisk in their tab.
- Objects are named in the tree view by a Name property; for connectable objects and special components the name is the reference designator (REFDES).
- Units default per document/project unit settings; property types for free properties: Yes/No, Color, Date, Text (default), With units.
- Import wizards share one pattern (see HPRJ-043): source file + optional wizard template, separator/ignore-row/column-range selection, column mapping, option checkboxes, save-as-template, Start, result log, Finish.

## Requirements

### HPRJ-001 Harness design module overview and document environments `[ext]`
**Shall:** Seized Schematic shall provide a harness design module that manages projects composed of variants, 3D workspaces, 3D workdesks, 2D nailboards, 2D cable drawings, reports and attached documents.
**Details:**
- Purpose: create 3D wire harnesses from simple cable assemblies up to complex multi-branch harnesses, independent of the availability of a mechanical prototype; import any 3D geometry from a mechanical CAD system and any wire list from an ECAD system.
- Two applications/modules exist conceptually: a component-library editor and the project environment described here.
- Workspace: full 3D environment where mechanical models are loaded and the harness is designed with point-and-click commands.
- Workdesk: 3D environment with the Z axis locked for normal operation (imitates a 2D manufacturing drawing), but the Z value stays editable in position properties and the scene can be rotated; a workdesk can be converted to a workspace.
- Nailboard / cable drawing: created by flattening a chosen 3D document to 2D; variants and electrical configurations let the user derive the needed harness directly. A status indicator always shows whether the 2D document is up-to-date or outdated.
- Report environment: produces wire lists, cable reports, bills of materials and similar from a chosen 3D document, with the same up-to-date/outdated indicator.
- Continuous background checks feed a Tasks list: live bending-radius monitoring, absent attached parts, general consistency, electrical-class clashes and fixed-length verification.
- Variants + electrical configurations allow modelling a "150 percent" harness and extracting the production harness with a few clicks.
- Intelligent imports (wire lists, connectable object names, etc.) link 3D documents to the ECAD system.
- Projects can contain additional documentation (e-mails, PDFs, spreadsheets, word-processing files).
**Acceptance:** Create a project, confirm the structure tree offers variant, workspace, workdesk, nailboard, cable drawing, report and attached document nodes.

### HPRJ-002 Multi-user operation and project folder integrity `[ext]`
**Shall:** Seized Schematic shall allow several users to work on one harness project concurrently under single-writer-per-document rules, and shall keep all project data self-contained in the project folder.
**Details:**
- All project-specific and attached documents are stored inside the project folder; all library objects placed in documents and all imported objects are copied there. A project can therefore be opened when its libraries are unavailable, and can be handed to another company by sending the whole folder.
- The project folder must not be edited manually outside the application (risk of corruption); the UI shall warn about this.
- Each 3D/2D document (workspace, workdesk, nailboard, cable drawing) may be fully open for exactly one user; all others get read-only access.
- A change of project structure by one user (e.g. adding a cablespace) becomes visible to the other users after the first user saves the project.
- If another user modified the structure in the meantime, switching to the structure view triggers a reload; depending on the setting "suppress warning when reloading" the user is asked to confirm or the reload is automatic.
**Acceptance:** Open the same workspace from two sessions; the second gets read-only access; add a variant in session A, save, and see it appear in session B on switching to the structure view.

### HPRJ-003 General and global shortcut commands `[later]`
**Shall:** Seized Schematic shall provide default key bindings for general and global commands of the harness module, flagging duplicate bindings.
**Details:**
- Only default bindings are documented; all other commands are bindable in application settings; duplicate bindings are shown in red in the shortcut settings.
- General commands: switch to project structure tab, save active document, save all edited documents, close all documents and project (via File), print current content of working window (use a Fit command first to print everything), delete selected object, undo, redo. Documents can be closed with the middle mouse button.
- Global default bindings (access point in parentheses): Copy Ctrl+C, Cut Ctrl+X, Paste Ctrl+V (3D and 2D documents); Delete Delete; Select all Ctrl+A; Undo Ctrl+Z; Redo Ctrl+Y; Redo last action Space (repeat the previous command); Save Ctrl+S; Save all Ctrl+Shift+S; New project Ctrl+N (project structure); Rename document F2 (project structure); Insert new item Insert (tables, lists); Cancel Esc.
- Visibility: Hide H; Hide all but selected Ctrl+H; Show S; Show all Alt+H; Interactive visibility A; Isolation mode Ctrl+I. Highlighting: Highlight permanently Ctrl+P (3D only); Remove permanent highlight Shift+P; Remove all permanent highlights Ctrl+Shift+P.
- Views: user-defined view slots 1-8 on F2-F9; Home view numpad-period (3D); Save as home view Ctrl+numpad-period (workspace only); Fit all numpad 0; front 1, rear 3, left 4, ISO 5, right 6, top 7, bottom 9; rotate view clockwise numpad 8, counter-clockwise numpad 2; Zoom Z.
- Placement axis locks (3D): X locks axis X, Y locks axis Y, Z locks axis Z; Shift+Z locks XY plane, Shift+Y locks XZ plane, Shift+X locks YZ plane.
- In the cable-assembly variant the same table applies without per-environment "point of access" distinctions.
**Acceptance:** Rebind a command to an already-used key and verify the duplicate is flagged; press Ctrl+Shift+S with two edited documents and both are saved.

### HPRJ-004 Nailboard and cable drawing default shortcuts `[later]`
**Shall:** Seized Schematic shall define default key bindings for 2D document editing commands.
**Details:**
- Move M; Move wire harness segment Alt+M; Move wire harness segments - set base point A; Scale Ctrl+Alt+S; Rotate R.
- Drawing aids: Free drawing Alt+F; Free grid Alt+V; Visible grid Alt+B; Invisible grid Alt+C; Key points Alt+K.
- Add gap Ctrl+L (nailboard only).
- Z-order: bring one layer forward Ctrl+numpad-plus; bring to front Ctrl+Alt+numpad-plus; send one layer backward Ctrl+numpad-minus; send to back Ctrl+Alt+numpad-minus.
**Acceptance:** In a nailboard, press Ctrl+numpad-plus on a selected object and see its layer index increase by one.

### HPRJ-005 Workspace and workdesk default shortcuts `[later]`
**Shall:** Seized Schematic shall define default key bindings for 3D design commands.
**Details:**
- Routing/placing: Manual route Ctrl+M; Place bundle B; Place connector C; Place part P; Place wire W; Place wire terminal graphically Ctrl+T; Place control point "."; Remove last placed control point Backspace; Toggle cutting planes Shift+C.
- Manipulation: Move M; Move wire harness segment Alt+M (workdesk only); Rotate R; Rotate while placing T; Scale Ctrl+Alt+S.
- Workdesk drawing aids: Free drawing Alt+F; Free grid Alt+V; Invisible grid Alt+C; Visible grid Alt+B.
- Display/selection: Show auxiliary objects V; Surface selection L; Free-space selection J; Key point selection K.
- While placing: switch coordinate system G; next mounting point Right arrow; previous mounting point Left arrow; reverse reference direction while aligning N. Add to bookmarks Ctrl+B.
**Acceptance:** While placing a part with several mounting points, Right/Left arrows cycle the active mounting point.

### HPRJ-006 Project concept, library connections and components `[ext]`
**Shall:** Seized Schematic shall model a harness project as the top-level object composed of variants, workspaces, workdesks, nailboards, cable drawings, reports and attached documents, using libraries accessed through connection files.
**Details:**
- Library: a structure of reusable parts; created and edited in the library application.
- Connection: a small file that tells the project environment how to reach a library; kept in a shared per-user connections folder (default under the public user area, per product version).
- Variants represent mechanical configurations of the device; each variant may define electrical configurations.
- Attached documents cover files not part of the 2D/3D documents (building plans, images, contracts).
- Cable-assembly flavor: the project consists of variants, cablespaces and attached documents only (a cablespace manages the machine cabling of an ECAD project); nailboards, cable drawings, workdesks and reports are not part of that flavor's tree.
**Acceptance:** Inspect a new project and confirm the node types listed above are available in the structure tree.

### HPRJ-007 Creating projects (wizard and from template) `[ext]`
**Shall:** Seized Schematic shall create new harness projects through a step-by-step wizard, either empty or from a project template.
**Details:**
- Empty project (File > New > Empty project): step 1 Name and Location; Project folder is derived automatically as `<Location>\<Name>`. Step 2: number of variants and their names (names editable/addable later in the structure tab). Step 3: checkbox "Set default project library" plus browse button for a library connection; Finish becomes enabled once a library is chosen or the checkbox is cleared. If no connection exists yet, clear the checkbox and pick a library afterwards via the project's General info panel.
- From template: on the welcome page choose a template from the list (or use "Set project templates folder" to point to the folder containing templates); start via the popup menu "New project from template" or by double-clicking; wizard asks only Name and Location, then Finish.
- A project can also be imported (see backup/restore).
- Each new variant automatically receives one workspace and one workdesk (see HPRJ-032, HPRJ-039).
**UI:** Welcome tab with New project group (template list, set-templates-folder command) and Recent projects; wizard dialog with Back/Next/Finish.
**Acceptance:** Create a project with 3 variants and a default library; verify folder `<Location>/<Name>` exists and the tree has 3 variants each with a workspace and a workdesk.

### HPRJ-008 Project templates `[ext]`
**Shall:** Seized Schematic shall let users save a project as a reusable template.
**Details:**
- A template can carry: the set of electrical configurations plus electrical options; display-configuration sets for nailboards and cable drawings (all existing ones are applied to every project created from the template); free properties (only when the settings option "Save with free properties" for templates is enabled); the active library; ECAD-integration-pane settings including property-tag schemes and filters; the project description.
- Creation: make or open a project, set the desired properties, switch to the project structure tab and run File > Info > Save as template. A template may be derived from any existing project by executing just the last step.
**Acceptance:** Save a project with 2 electrical options and an active library as template; create a project from it and verify both are present.

### HPRJ-009 Project cleanup `[ext]`
**Shall:** Seized Schematic shall provide a Clean up project command that removes unused object files from the project folder.
**Details:**
- Because placed objects stay in the project folder even after being deleted from a document (and deleted revisions also remain), cleanup shrinks the data volume.
- Objects that could still be restored by Undo directly after deletion in an open document are not removed.
- Procedure: delete unwanted objects, save and close all documents, switch to the project structure tab, run File > Info > Clean up; execution is automatic.
**Acceptance:** Place and delete a large 3D model, save/close, run cleanup, and observe the project folder size shrink.

### HPRJ-010 Project statistics `[later]`
**Shall:** Seized Schematic shall show project statistics in a File > Info > Statistics view.
**Details:**
- With a project open: Documents section shows total document count, attached-document count and path of the active library.
- With a 3D document open: Parts section lists the parts used in that document, including unsaved changes.
- Under a connection-limited license (300 connections) a Connections row shows total connections used.
- The table refreshes each time the tab is opened.
**Acceptance:** Add a part without saving and confirm the Parts count includes it.

### HPRJ-011 Opening and managing existing projects `[ext]`
**Shall:** Seized Schematic shall open, list and delete harness projects from the welcome page, file browser and command line.
**Details:**
- Open from file system (File > Open > Browse, project file selection) or from the Recent projects list (popup Open or double-click). The project opens with the structure tab showing.
- Command-line opening: executable path, then project file path, then optionally a document path (workspace, workdesk, nailboard, cable drawing or report file); quotation marks recommended. The named document opens inside the project.
- Default project storage location is a public per-version projects folder.
- Delete from Recent projects (popup Delete) opens a "Delete project from history" dialog with checkboxes: *Delete project files* (unchecked = remove only from history; checked = delete all project files but leave backup files) and *Delete project backup files* (enabled only when the first is checked; deletes the whole project folder including backups).
**UI:** Welcome tab; Delete dialog with the two checkboxes and OK.
**Acceptance:** Delete with only the first box checked and verify backup files survive; with both checked the folder is gone.

### HPRJ-012 Project backup and restore `[ext]`
**Shall:** Seized Schematic shall create and restore single-file project backups.
**Details:**
- Backup: in the structure tab, File > Info > Backup, enter file name and path; produces a backup archive file of the project's current state.
- Restore: File > Open > Restore backup (or open a backup file from the command line); choose the backup, then the Restore project dialog asks for Name (new name), Location, and checkboxes. A unique name restores as a new project. If the name exists: *Overwrite existing project* (existing files with same names are overwritten, other files in the folder stay); *Clean project folder first* (available only when overwrite is on; deletes the entire folder before restoring); *Preserve backup from cleaning* (available only when clean-first is on; keeps existing backup files).
- Finish performs the restore.
**Acceptance:** Restore a backup over an existing project with clean-first and preserve-backups on, and confirm other backup files remain.

### HPRJ-013 Batch update of derived documents `[ext]`
**Shall:** Seized Schematic shall update out-of-date derived documents from the project structure, singly or in bulk.
**Details:**
- Select a parent node to update all out-of-date documents beneath it, or select one out-of-date document; run Project > Document > Update.
- Out-of-date state is indicated by the document icon.
- A closed document that is updated is automatically saved (update not undoable); an opened document that is updated must be saved by the user.
**Acceptance:** Edit a workspace, select the Nailboards node, run Update, and verify all nailboards become up-to-date.

### HPRJ-014 Document revisions: overview, create and delete `[ext]`
**Shall:** Seized Schematic shall support revisions of workspaces, workdesks, nailboards, cable drawings and reports as read-only snapshots.
**Details:**
- Revisions are stored in a revision node below the original document. An opened revision is read-only and its tab title carries a "[read-only]" suffix.
- Create: select a document, choose Create revision (popup or ribbon), confirm. The revision node gets the document's name plus a numeric suffix, e.g. `Workdesk_1[1.0]`; every contained revision document also gets the suffix (e.g. `Nailboard_1[1.0]`).
- If a revision is made from a workspace/workdesk, revisions of all derived nailboards, cable drawings and reports are created as well.
- Delete: select revision node or document, Delete, confirm; removes the selected node and everything inside. If only one document exists in a revision node and it is deleted, the empty node stays but cannot receive documents - users should delete it.
- Deleted revisions remain on disk until project cleanup. Re-creating a revision from the same document increments the minor version (deleting `Workspace_1[1.0]` then revising again gives `Workspace_1[1.1]`).
- Workspace and workdesk revisions can be exported; an exported revision behaves like an exported document, and when imported lands in the matching document node.
- Cable-assembly flavor: revisions exist for cablespaces only.
**Acceptance:** Revise a workspace that has one nailboard; verify two revision documents `[1.0]`; delete and re-revise to get `[1.1]`.

### HPRJ-015 Promoting revisions `[ext]`
**Shall:** Seized Schematic shall promote a revision to a normal editable document.
**Details:**
- Select a document in a revision node, run Promote (popup or ribbon).
- A new document appears in the matching Workspaces/Workdesks/Nailboards/Cable drawings/Reports node; the revision stays in the revision node.
- The promoted document gets a unique name (numeric suffix appended to the original name) and is no longer read-only.
**Acceptance:** Promote `Workspace_1[1.0]`; verify an editable `Workspace_1_<n>` exists and the revision remains.

### HPRJ-016 Project General info panel and library connection management `[ext]`
**Shall:** Seized Schematic shall provide a project General info panel and a dialog to manage library connections.
**Details:**
- Read-only fields: name, project folder, creation date, last modification date, last-changed-by user. Editable: Creator, Description, Active library drop-down.
- The active library's content is shown by default in the part navigator when placing components.
- The drop-down offers connections already attached; a "Library connections" link opens an Open-library dialog listing connections with buttons: *Add* (browse to an existing connection file), *Connect* (create library: choose file-system-based or SQL-server-based type, then a new-library wizard), *Remove* (detach selected library); OK confirms.
- At least one library should be assigned to use predefined parts; repeat to attach several.
**Acceptance:** Attach two libraries; the part navigator library drop-down lists both and the active one is preselected.

### HPRJ-017 Project Properties panel (preview and free properties) `[later]`
**Shall:** Seized Schematic shall show a Properties panel for the project and for any opened document with a preview and free properties.
**Details:**
- Preview: by default a snapshot of the working window; can be replaced by an image (bmp, png, jpg, gif) via Add and removed via Clear. (Cable-assembly: separate preview setting selects which 3D view type is used as document preview.)
- Free properties: user-defined name/value pairs; types selectable via context menu: Yes/No (checkbox), Color (drop-down), Date (defaults to current date; edit by keyboard or calendar), Text (default), With units (value or range auto-completed with the default unit of the chosen quantity; other unit can be typed). Property names can be chosen from previously used names.
- Project-level free properties are shown when the top node is selected in the structure tab; properties and previews are read-only in the structure tab and editable in the individual documents' panels.
**Acceptance:** Add a Date free property and see today's date as default.

### HPRJ-018 Project structure tab `[ext]`
**Shall:** Seized Schematic shall present the opened project as a tree in a project structure tab named after the project.
**Details:**
- Top node: project; sub-nodes: variants and project-level attached documents. Each variant node contains its workspaces, workdesks, nailboards, cable drawings, reports and variant-specific attached documents.
- Operations on documents: open, copy, add, rename (F2), restore (from revision/backup), delete, import/export document, create revision, promote, update, save as template, HTML export. Command availability depends on state (open/not open, selected node type).
- Information panels (properties, free properties, previews) are read-only here.
**Acceptance:** Select a closed document and verify only state-appropriate commands are enabled.

### HPRJ-019 Project BOM ID `[ext]`
**Shall:** Seized Schematic shall assign a project-wide unique Project BOM ID to each distinct part used in a project.
**Details:**
- The identifier is valid in every document type and identifies a placed object whether placed in several 3D documents or displayed in 2D documents/reports.
- Identity is by part number: connecting another library having an item of the same part number gives the placed object the same ID.
- Pattern defined in project general settings: (1) an edit box giving digit count plus fixed characters (fixed characters may be anywhere); (2) initial value; (3) display of the last ID issued; Reset button sets the counter so that the next new part gets the initial value unless it already belongs to another part.
- The feature takes effect in BOM reports only when "Use Project BOM ID in bill of material reports" is enabled in project settings.
- A Project BOM IDs editor (ribbon of the structure view) lists all parts of the project with their variant and ID; the ID cell is directly editable.
**Acceptance:** Place the same part in two workspaces and verify both show the same ID; edit one in the editor and confirm both change.

### HPRJ-020 Variant General info `[ext]`
**Shall:** Seized Schematic shall provide a variant General info panel.
**Details:** Name, creation date and last-modification date shown; Creator and Description editable.
**Acceptance:** Edit the description of a variant, save, reopen and see it retained.

### HPRJ-021 Electrical options `[ext]`
**Shall:** Seized Schematic shall manage a project-level list of electrical options and let objects reference them.
**Details:**
- An Electrical options panel defines options by name and description; a combination of options is chosen for each electrical configuration.
- Electrical objects in 3D documents get an "Electrical options" field in the Advanced properties group, assigning the object to one or more configurations.
- Example semantics: variant = mechanical version (sedan/station wagon); configuration = equipment level (basic/enhanced/full); option = individual unit (ABS, air conditioning, sound system).
- Bulk entry: options may be pasted from an external document whose data is tab- or semicolon-delimited; columns beyond the table width are ignored.
**Acceptance:** Paste three semicolon-separated rows into the panel and get three options.

### HPRJ-022 Electrical configurations `[ext]`
**Shall:** Seized Schematic shall let users define per-variant electrical configurations.
**Details:**
- Attributes: unique name, combination of electrical options (one column per option, default header "Function [number]"), number/part number, description.
- Definition: open project, double-click variant node, double-click an empty row in the Electrical configurations table, fill name, tick options, part number, description, then save (Ctrl+S). The configuration is then available in the configuration drop-down in 3D documents.
- Bulk entry by pasting tab- or semicolon-delimited data; extra columns ignored.
- Each configuration can be shown separately in a 3D document; special nailboards and reports can be derived from it. Cable drawings do not use configurations.
**Acceptance:** Create a configuration with two options and verify it appears in the drop-down.

### HPRJ-023 Electrical configuration selector in 3D documents `[ext]`
**Shall:** Seized Schematic shall let users filter a 3D document by electrical configuration through a drop-down list.
**Details:** Choosing a configuration shows (in working window and tree view) only objects whose electrical options are included in the configuration, plus objects with no electrical options specified. The entry "Not specified" restores display of all objects.
**Acceptance:** Select a configuration lacking option X; objects tagged only with X disappear; select "Not specified" and they return.

### HPRJ-024 Workspace environment and navigation `[ext]`
**Shall:** Seized Schematic shall provide a 3D workspace environment with a navigation side panel, working window, properties panel, tasks list, ECAD-integration pane, menus and ribbon tabs.
**Details:**
- Navigation panel (left by default) tabs: General info, Properties, Tree view, Placement history, Bookmarks, Global search.
- Working window: central 3D area; supports 3D mouse devices for pan/zoom/rotate. A navigation cube in the top-right corner: click sets the closest orientation to the clicked face/edge/corner; Shift+click sets the exact standard orientation; a home button applies the view configured as "navigation cube home button view" in document settings; Shift+home-icon stores the current view as user home view.
- Rotation arrows (top right) rotate the view by 90 degrees clockwise/counter-clockwise.
- A search field in the upper right finds commands, or selects objects whose part number or properties contain the typed string.
- Properties panel (right by default) shows and edits the properties of the current selection.
- Cable-assembly flavor: the equivalent environment is the cablespace; it imports machine 3D models and cabling data, and is driven by the ECAD-integration pane for cable-unit and wire-harness data coming from the ECAD project.
**Acceptance:** Click the cube's top face and confirm top-aligned camera; Shift+click and confirm exact top orientation.

### HPRJ-025 3D document General info panel `[ext]`
**Shall:** Seized Schematic shall provide a General info panel for 3D documents.
**Details:** Name, creation date and modification date read-only; editable Creator, Revision (free text for a revision number or similar note) and Description.
**Acceptance:** Enter a Revision text, save, reopen and see it retained.

### HPRJ-026 Tree view panel `[ext]`
**Shall:** Seized Schematic shall display the document content as a hierarchical tree with per-object state icons and a context menu of commands.
**Details:**
- One row per object; items are sorted automatically by type and name; category nodes group objects.
- Quick-actions column (toggled via a Show/hide quick actions button) with up to three icons per row: Show/Hide, Selectable, Permanently highlighted. Icons are clickable to change state; they remain visible when the state is active (hidden, unselectable, highlighted) even without mouse-over. Main category nodes have no states; buttons appear only when the command applies. Hidden nodes are grayed. Anchored objects are drawn in yellow with an Anchored button.
- Context-menu commands: Zoom to; Delete; Show; Hide; Hide all but selected; Highlight permanently; Remove permanent highlight; Remove all permanent highlights; Expand all; Collapse all; Go to wire / Go to pin (only for wire-end subnodes: select the wire connected to a pin, or the pin to which a point is connected); Replace (same-type object); Unroute (from a chosen organizer); Activate wire / Deactivate wire (a deactivated cable wire is disconnected and has no 3D representation; activating prompts for pins); Connect shield / Disconnect shield (conductive shield of a cable); Add pins / Add wires (rapid prototyping parts); Modify cable unit; Add to cable unit; Remove from cable unit; Add to terminal strip; Remove from terminal strip; Export (selected complex entity to exchange file).
- Keyboard: `+` expands node, `-` collapses node, `*` expands node with all children, `/` collapses all.
- Hovering a row highlights the object in the scene (can be disabled in settings).
**Acceptance:** Hide an object via the row icon; node turns gray and the object vanishes; icon stays visible.

### HPRJ-027 Tree view filter `[later]`
**Shall:** Seized Schematic shall filter tree views of 3D and 2D documents by keyword.
**Details:** A "Filter in Tree view" field accepts a string; Enter or the filter button applies it. Matching is on object name or REFDES (substring, e.g. "pe" matches both "VolumenkoerPEr" and "M1-PE"). Only categories that contain matches remain visible. A delete button cancels the filter.
**Acceptance:** Filter by "pe" and verify non-matching categories disappear.

### HPRJ-028 Part navigator `[ext]`
**Shall:** Seized Schematic shall provide a part navigator dialog for choosing library items to place, bookmark or replace.
**Details:**
- Toolbar: Update (sync with current library state); Search (matches part number, description and designation; start by button or Enter); Tags drop-down (items carrying the tag); Stop active query (clears all filters); Library drop-down (libraries associated with the project).
- Categories: hierarchical tree of relevant categories of the active library; hierarchy defined in application settings (category tree); contents depend on where the navigator was opened from.
- Parts list: columns can be dragged to reorder, dragged off the header to hide, restored through the Column customization window (header context menu "Customize columns" or "Show this column"). Context menu: sort ascending/descending (equal to clicking header; active sort shown by arrow), customize columns, autofit column, autofit all columns. Part number and Part state columns cannot be hidden.
- Preview of the selected item (when defined in the library); tabs for user-defined properties, free properties, and Documents (attached documents/links defined on the library part).
- Query section: No. of pins (enter value + Enter); Connectable object type buttons (all active on open; clicking a button hides that category); Connector type (pin type) buttons; a conditions table, each row = property name + operator (list depends on property) + value, combined with AND; Start query / Stop active query.
- An Add bookmark button creates a bookmark for the selected part while placing.
**Acceptance:** Query "No. of pins = 4" plus a property condition and verify only items satisfying both are listed.

### HPRJ-029 Placement history panel `[later]`
**Shall:** Seized Schematic shall keep a per-session history of parts placed in a 3D document.
**Details:** Placed library objects are listed so they can be re-placed without the part navigator; double-click or popup menu activates placement (behavior depends on part type). The history lives only in the current document session and is not saved in the project; it is empty after reopening. Rapid-prototyping parts are not recorded.
**Acceptance:** Place a connector, then double-click its history entry and place a second copy.

### HPRJ-030 Bookmarks panel `[later]`
**Shall:** Seized Schematic shall provide user-level bookmarks of frequently used library parts.
**Details:**
- Bookmarks are stored in the user settings and are valid across projects and libraries (so parts not in the active library can still be placed). Resetting settings deletes them; they are not part of settings export/import.
- Add: Add bookmark button/popup opens the part navigator, select parts, OK. Also from the part navigator while placing, or for an already-placed object via Add to bookmarks (Edit or object menu; Ctrl+B).
- Use: double-click, Place button, or popup Place. Delete: Del key, Delete button or popup.
- Rapid-prototyping parts cannot be bookmarked.
**Acceptance:** Bookmark a part, create another project with a different library, and place it from the bookmark.

### HPRJ-031 Global search panel `[later]`
**Shall:** Seized Schematic shall provide a two-condition search across a 3D or 2D document.
**Details:**
- Condition 1: object type filter (select types); condition 2: choose a field in the adjacent menu and enter a value; result = AND of both. Searchable: values and names of user-defined, free and foreign-system properties; external numbers are searched via Part number as second condition.
- "Add to selection set" button adds results to the current selection (otherwise the selection is replaced).
- Results sortable by part category, name or part number; double-click zooms to the object and highlights it in the tree; right-click opens the object context menu.
**Acceptance:** Search type=Connector, Part number contains "TE" and verify results zoom and highlight.

### HPRJ-032 Creating workspaces `[ext]`
**Shall:** Seized Schematic shall create a workspace automatically for every new variant and allow adding more.
**Details:** Left-click the Workspaces node of a variant, Add, enter a name, Finish. Checkbox "Open after creation" (default on) opens the new document.
**Acceptance:** Add two workspaces to one variant and check both appear under the node.

### HPRJ-033 Workspace and workdesk templates `[later]`
**Shall:** Seized Schematic shall save a 3D document as template carrying settings.
**Details:** Template content: document settings; free properties (only if the template option "Save with free properties" is enabled in document settings); ECAD-integration-pane properties (active filter, view type, selected scheme). Procedure: create or open a document, run Document > Save as template, choose location and name in the Save-as dialog.
**Acceptance:** Save, then create a new document from the template and see identical settings.

### HPRJ-034 Object properties panel `[ext]`
**Shall:** Seized Schematic shall show selected-object properties in grouped sections.
**Details:**
- Reopenable via View > Panels > Show properties.
- General: Name (substituted by REFDES for connectable objects and special components); Part variant (if the part has variants); Part number (library name, for library objects only); Internal number; Alt. parts drop-down with Replace button for compatible alternatives; Selectable checkbox; Wire harness and Cable unit assignment (essential: defines nailboard/cable drawing/report membership); Project BOM ID; Highlighted permanently; Actual bending radius (for a selected control point).
- Advanced: library-derived and custom attributes; Electrical class (prevents e.g. high- and low-voltage wires sharing a bundle - conflicts appear in the Tasks list); Electrical options group; preferred Supplier.
- Position: position and rotation; only for freely placeable objects; Anchored button.
- Constraints: list of constraints affecting the object; Edit constraint (selects it for editing) and Delete constraint (removes association).
- Routing: electrical class settings for auto routing (only for auto-routing-capable objects).
- Attached documents: documents of the library item; hidden when none.
- Free properties: imported from library or defined here.
- Part properties: user-defined and foreign-system properties; toggle all/filled-only; text filter.
- Section contents vary by object type.
**Acceptance:** Select a wire; Routing section is present; select a bundle control point; Actual bending radius is displayed.

### HPRJ-035 Bending radius `[ext]`
**Shall:** Seized Schematic shall support a bending radius on control points of bundles and surface protections.
**Details:** Set in the command bar while placing, or later in properties; the value used while placing becomes the default for new objects of the same type in that document. Field only appears when Interpolation is "Rounded corners". Setting the value with the path selected changes all control points; selecting a single control point changes only that one. The effective value for a control point is displayed as Actual bending radius.
**Acceptance:** Set radius 20 on a bundle, then select one point and set 10; actual radii differ per point.

### HPRJ-036 Path diameter `[ext]`
**Shall:** Seized Schematic shall support a path diameter for bundles and all surface protections except flexible tubing.
**Details:** Entered in the command bar while placing; the last value becomes the default for new objects of the same type in that document. In the cablespace flavor only bundles carry a path diameter.
**Acceptance:** Place a bundle with diameter 8, place another and see 8 preset.

### HPRJ-037 Placement offset `[ext]`
**Shall:** Seized Schematic shall support an Offset field when placing components.
**Details:** Offset = distance between the surface and the component's origin or center axis; entered in the command bar (Enter to apply), changeable at any time; a component placed on a surface sits above it by that distance. When placing a cable, an offset is specified for each cable component.
**Acceptance:** Place a connector with offset 5 on a face and measure 5 units clearance.

### HPRJ-038 Workdesk environment, grids and active dimensions `[ext]`
**Shall:** Seized Schematic shall provide a workdesk environment with global grid, local radial grid, active dimensions, coordinate-system and measurement modes.
**Details:**
- Panels: navigation panel (same tabs as workspace), working window (3D mouse supported; rotation arrows), properties panel, command bar (options of the active placement/command), Tasks list, search field.
- Global grid: shown in the working window; placed objects snap to it. Object under Environment node; editable name, distance, line pattern, line thickness, color, line color; changes apply immediately; defaults come from workdesk settings (global grid).
- Local radial grid (Environment node): Name; No. of segments (sectors); Stepping option - *Fixed distance* (uses "Fixed no. of circles" field as the spacing between circles) or *Relative to initial distance* (uses "No. of circles" in relation to the grid diameter given by the first and last control point of the path under construction); Color (background); Line pattern; Line thickness; Line color. Available when switching to polar coordinates while placing paths and when using Move wire harness segment; defaults from settings.
- Active dimensions: placed inside wires, cables, ribbon cables (and rapid-prototyping versions), bundles and surface protections. Environment-node properties: Selectable; Line thickness (dimension and help lines); Color; Font group (font, size, style); Displayed value - *Length of a path segment* (default, real length shown in square brackets) or *Distance between control points*. Each dimension can additionally be edited in the working window. Defaults in settings.
- Coordinate system: while placing wires, cables, ribbon cables, twists, bundles, surface protections switch between Cartesian and polar in the command bar. Measurement: switch between absolute and relative.
- Z axis: typical work is in X/Y with Rotate, Move and Move wire harness segment; Z and rotation can still be edited in the Position section; the scene may be rotated in 3D.
**Acceptance:** Move a bundle control point in the workdesk and verify snap to grid step; switch active dimension mode and see value change.

### HPRJ-039 Creating workdesks `[ext]`
**Shall:** Seized Schematic shall create a workdesk automatically for every new variant and allow adding more.
**Details:** Same flow as workspaces: Workdesks node of a variant, Add, name, Finish, with "Open after creation" (default on).
**Acceptance:** Add a workdesk and see it listed under the Workdesks node.

### HPRJ-040 Creating a workspace from a workdesk `[ext]`
**Shall:** Seized Schematic shall create an independent workspace from an opened workdesk.
**Details:** Command Workdesk > Create > Workspace; the new workspace has no global grid and no active dimensions but inherits the workdesk's settings; afterwards it is not linked to the source in either direction. Name wizard and "Open after creation" apply.
**Acceptance:** Change something in the workdesk after conversion; the workspace is unaffected.

### HPRJ-041 3D model export `[later]`
**Shall:** Seized Schematic shall export 3D documents to neutral 3D formats.
**Details:**
- Formats: STEP (stp, step, stpz), 3MF, ACIS (sab, sat), IGES (igs, iges), JT, Parasolid (x_t), PRC, STL, Universal 3D, VRML, Wavefront OBJ.
- STEP application protocol selectable in data-exchange settings: AP242 (default), AP214, AP203. Supported formats depend on license.
- Parts are exported only when their "3D exportable" property is on; sub-parts follow their parent; per-object-type defaults for this flag are in data-exchange settings.
- Procedure: Workspace/Workdesk > Export > 3D model, Save-as dialog (location, name, type). Images attached to the model are not exported.
**Acceptance:** Export to STEP AP214 and verify only 3D-exportable parts appear.

### HPRJ-042 3D model import `[ext]`
**Shall:** Seized Schematic shall import mechanical 3D models into workspace and workdesk.
**Details:**
- Input formats (with version limits to be tracked): ACIS, AutoCAD 3D (DWG/DXF), 3DS, Inventor, CATIA V4/V5/V6 (3DXML), Collada, Creo/Pro-E, glTF 2.0 (gltf, glb), I-deas, IFC (IFC2 to 2.3.0.1 and IFC4 to 4.3), IGES 5.1-5.3, JT, Parasolid, PRC, Revit, Rhino 3D, Solid Edge, SolidWorks, STEP (AP203, AP214, AP242), STEP/XML, STL (tessellation only, no tree), U3D, Unigraphics/NX, VRML 1/2, Wavefront OBJ.
- Procedure: Workspace/Workdesk > Import > 3D model, choose file; the model is placed automatically.
- Boundary-representation (BREP) input is recommended for best results; a transparency slider is available for the whole model or its elements; imported models have "Allow cutting" active by default and can be scaled, anchored, constrained, and given materials.
**Acceptance:** Import a STEP assembly; it appears under Parts and obeys transparency slider.

### HPRJ-043 Common import wizard pattern and bundle import `[ext]`
**Shall:** Seized Schematic shall import bundles from CSV/TXT through a multi-step wizard.
**Details:**
- UTF-8 encoding required for special characters.
- Source file consists of a `[ControlPoints]` section (name, X, Y, Z per point) and a `[Bundles]` section (name, color, list of control points the bundle passes through). A control point appearing in several bundles is a shared point.
- Wizard steps: (1) source file and optional wizard template (template extension distinct per import kind); (2) data selection for control points: separator(s), "Ignore rows starting with" character, number of columns/rows to use (default = actually used), live preview; (3) column mapping for control points (ID = name in tree, X, Y, Z) plus checkboxes *Update changed objects* (reposition existing control points; if off only control points of existing bundles are updated, no new bundles are imported) and *Case-sensitive* (names must match letter case); (4) data selection for bundles (same controls; bundle control points may sit in one cell separated by a second separator such as semicolon, so TAB and Semicolon may both be active); (5) column mapping for bundles (ID, Color - empty = document default color, Starting point) plus *Delete objects not in list* (removes existing bundles and every surface-protection kind (looms, wrap tapes, flexible tubing and so on)) and *Update changed objects* (reposition control points; control points not in the file are removed; color changes applied); (6) link "Save as template" stores wizard settings; Start; (7) Import result page lists actions (imported, updated...); Finish.
- Default length units follow the unit settings.
- This staged pattern (source -> data selection -> mapping -> options -> result) is reused by all import wizards below.
**Acceptance:** Import three bundles sharing one point; verify three bundles exist and meet at the shared point.

### HPRJ-044 Import connectable object names `[ext]`
**Shall:** Seized Schematic shall import connector/connectable-object/terminal names and link them to library parts via the Tasks list.
**Details:**
- UTF-8 CSV/TXT. Purpose: pre-name objects, e.g. "Connectable object for wires 1,2,3", later linked to a library part; the same name may map to different parts in different projects.
- Mapping columns: ID (tree name), Part number (library part; empty or not found means the part navigator opens when the task is resolved). Options: *Use rapid prototype parts* (create rapid-prototyping connectable objects for unknown names, using rapid-prototyping settings and the source names); *Case-sensitive*; save wizard template.
- Import creates Tasks; resolving a task: part found in active library = place it directly; not found + rapid-prototype option = place the rapid-prototype object; not found without option = part navigator opens for the proper category.
- Wizard steps as in the common pattern; a result page is shown.
**Acceptance:** Import a name with unknown part number; the created task opens the part navigator when resolved.

### HPRJ-045 Import connectable objects (positions) `[ext]`
**Shall:** Seized Schematic shall import connectable objects with placement data from CSV/TXT.
**Details:**
- Covers connectors, connectable objects, terminals. The import takes the highest-version matching item in the active library; if missing, a task is added.
- Columns: ID, Part number, X/Y/Z position, Rot X/Y/Z rotation, Option (electrical options, which must already exist; several separated by `|`).
- Import options: *Update existing ones* (enables the other boxes; alone = import regardless of whether the object already exists); *Delete all before import* (greys out the others; removes all connectable objects and their attached wires/cables); *Delete objects not in list*; *Update changed objects* (match by ID + Part number; update position/rotation; wires, cables, bundles and surface protections follow, control points keep position); *Check for highest library version* (swap to newer library version when the new part has pins named like the connected pins); Add accessories: *Mandatory* / *Optional*; *Use rapid prototype parts* (needs ID and Part number filled); *Case-sensitive* (a tree-name mismatch in letter case prevents update).
- Template extension separate from other imports; result page reports imported/replaced.
**Acceptance:** Re-import with a changed X coordinate and "Update changed objects"; the connector moves, its wires follow.

### HPRJ-046 Import wires `[ext]`
**Shall:** Seized Schematic shall import wires (stand-alone or into cables) with their connectivity from CSV/TXT.
**Details:**
- Uses library wires of the active library (missing = task). Connection targets: pins, grouped pins, special components; pin names in the file must be full pin names and must exist. Assemblies/devices must contain a connectable object with pins mapped to connection pins whose name matches From/To; if pins are not mapped, wires connect to the pins of the connectable object inside the assembly. Several objects with equal REFDES are all searched for the pin.
- Stand-alone wires: leave Cable name and Cable wire ID empty, fill Part number. Wires into empty cables: leave Part number empty, fill Cable name and Cable wire ID (an empty wire ID means the first still-inactive wire is taken, then the next, and so forth). Wires can be activated or reconnected in empty, rapid-prototype and library cables.
- Columns: ID; Part number; From/To; Pin from/Pin to; Wire terminal from/to (library terminals added at wire ends, not for rapid-prototype wires); Stripping length from/to (turns on user-defined stripping length for the end); Cable name; Cable wire ID; Option (electrical options, `|` separated, must exist); Wire harness ID (created if absent); Electrical class (multiple separated by `;`) and Separation code (both only for stand-alone wires); Assembly from/to (disambiguates equal-named assemblies); Cavity seal from/to (not for rapid-prototype wires).
- Options: Update existing ones / Delete all before import (removes all non-ribbon wires) / Delete objects not in list (non-ribbon wires) / Update changed objects (match ID + Part number; reconnect; control points unchanged) / Check for highest library version (needs same pin names) / Add accessories Mandatory, Optional / Use rapid prototype parts (add and activate rapid-prototype wires in addition to inactive ones; if off, existing inactive wires are activated) / Case-sensitive (wire, cavity seal, terminal names).
- Rapid-prototype wires imported get properties from rapid-prototyping settings and names from the file; no terminals or seals.
**Acceptance:** Import two stand-alone wires and two cable wires with the sample layouts; verify connections, harness ID creation and option assignment.

### HPRJ-047 Import drawings (DXF/DWG) into workdesk `[later]`
**Shall:** Seized Schematic shall import DXF/DWG drawings into a workdesk as background geometry.
**Details:** Workdesk > Import > Drawing; click for the lower-left corner (or type coordinates in the command bar); specify Width or Height (aspect ratio locked, so setting one updates the other) and Enter, or drag and click. Properties: Name (tree label), Width/Height, Position, Rotation, Scale.
**Acceptance:** Import a DXF, set width 500; height auto-adjusts.

### HPRJ-048 Import images `[later]`
**Shall:** Seized Schematic shall import raster images into workspaces, workdesks, nailboards and cable drawings.
**Details:** Formats bmp, gif, jpg/jpeg, png. Command Import > Image: click first corner, then second corner (or type X,Y in the command bar and OK). Aspect ratio locked by default; unlock, set border color, height and width in the properties panel after selecting the image in tree nodes Images or Free images.
**Acceptance:** Place an image, unlock aspect ratio and set different width/height.

### HPRJ-049 Export and import of workspace/workdesk documents `[ext]`
**Shall:** Seized Schematic shall export a workspace/workdesk document to a file and import one into a project.
**Details:** Export document: select doc in structure tab, popup or ribbon, Save-as. Import document: select the Workspaces/Workdesks node, Import document, choose file. Imported document name gets an underscore and index appended (`Workspace_verA` becomes `Workspace_verA_1`). Revisions can be exported/imported the same way.
**Acceptance:** Export and re-import `Workspace_verA`; imported one is named `Workspace_verA_1`.

### HPRJ-050 Export image `[later]`
**Shall:** Seized Schematic shall export the visible 3D scene as a PNG image.
**Details:** Workspace/Workdesk > Export > Image, Save-as dialog.
**Acceptance:** Export and check PNG shows the current view.

### HPRJ-051 Export 3D documents to standalone HTML `[later]`
**Shall:** Seized Schematic shall export workspaces/workdesks to a self-contained interactive HTML file.
**Details:**
- The project must be saved first. Started via File > Export > Viewer > Export to HTML file, the document popup "Export to an HTML file", or the ribbon HTML button; multiple documents can be selected.
- Dialog: target location, export name, export parameters, documents (and specific variants) to include; Export button.
- Output: no reference to the source project; contains 3D data, object properties, predefined views, camera and visibility at export time; includes its own renderer. The browser keeps viewer settings (quality, color scheme). File can be local or hosted. The target browser needs WebGPU; a dedicated GPU is advisable. Optionally bundles work-instruction scenarios (see HPRJ-068).
- Seized Schematic may gate it as an extension.
**Acceptance:** Export, open the file offline in a WebGPU browser, orbit the model and read object properties.

### HPRJ-052 Auto routing overview and routing options `[ext]`
**Shall:** Seized Schematic shall provide an Auto route ribbon group with routing commands, routing-option toggles and an Unroute command.
**Details:**
- Commands: All, Selection, Wires, Cables (selection also routes bundles). Options (toggle buttons) choose the target object classes: Into bundles, Into cable trays, Into cable ducts, Into leading parts, Into clips, Control points.
- If no option is on, or Control points is the only one on, routing commands are disabled. Unroute honors the same toggles - it only removes from enabled target classes.
- Workflow: pick options, run command; source objects get routed into/unrouted from the matching targets.
- Behavior is tuned by application settings (Automatisms) - notably the "Auto routing connection threshold" which determines how large a gap between organizers may be bridged - and by electrical-class criteria (HPRJ-058).
**Acceptance:** Disable all options and verify routing commands are disabled; enable Into bundles and verify they enable.

### HPRJ-053 Auto route wires, cables and selected objects `[ext]`
**Shall:** Seized Schematic shall auto route all unrouted wires, all unrouted cables, or user-selected source objects through the nearest target objects.
**Details:**
- Source objects: Wires command = wires and rapid-prototype wires; Cables command = cables, rapid-prototype cables, prefabricated cables, empty cables; Selection = wires, prototype wires, cables, rapid-prototype cables, prefabricated cables, empty cables, bundles; All = all unrouted of both kinds. Targets depend on enabled options.
- For multi-segment targets the source is pulled through the first and last end points of the closest target; control points cannot be pulled through.
- Cable ducts: those aligned with the Y axis of the pin coordinate system are preferred (pin must be placed/aligned correctly).
- One-step commands (use Manual route for step-wise control). Existing control points, labels and cable ties on a source are lost when routed unless the Control points option is enabled; then the longest segment of the source with control points is routed, also for sources with loops or already clipped.
- Selection flow: pick sources (Ctrl for multi), right-click to finish. Wrong results can be undone with Unroute (corresponding organizer type enabled).
**Acceptance:** Auto-route a stand-alone wire between two connectors with a bundle between; verify it enters the bundle at the closest ends.

### HPRJ-054 Manual routing `[ext]`
**Shall:** Seized Schematic shall let users route source objects through targets they click.
**Details:**
- Sources: wires, cable wires, rapid-prototype wires, cables, empty cables, rapid-prototype cables, bundles, surface protections, looms, wrap tapes, flexible tubing. Targets: bundles, twists, leading parts, clips, all surface protection types, cable ducts, cable trays.
- Flow: choose sources (Ctrl multi-select, right-click to confirm), click first target segment, keep clicking more segments/targets; right-click ends. Space repeats.
- Multi-segment targets: all selected segments are used. Works on empty and partially filled targets. Control points, labels, cable ties on the source are lost; control points cannot be pulled through.
**Acceptance:** Route a wire through two consecutive bundle segments; both list the wire.

### HPRJ-055 Route and unroute path segments `[ext]`
**Shall:** Seized Schematic shall add or remove a path segment of a source object to/from one segment of a target.
**Details:**
- Route path segment: sources as in manual routing; targets: bundles, twists, all surface protections. Pick a source segment between two control points (highlight point moves) or an existing control point, then the target segment; pulls the source through the two end points of that segment. One step; repeatable (space or button). Control points/labels/ties on the source are retained. Works with empty and partially filled targets. For multiple targets use Manual route.
- Unroute path segment: select the source then the target; removes the source from that one segment of the parent path; repeat for others; use Unroute for all at once. Control points/labels/ties retained.
**Acceptance:** Route a segment of a wire through one bundle segment, then unroute that segment only.

### HPRJ-056 Semi-automatic routing `[ext]`
**Shall:** Seized Schematic shall route selected unrouted sources between a user-picked start and end point.
**Details:** Sources as in manual routing but only stand-alone wires (not cable wires) per note; targets: bundles, twists, surface protections, cable ducts, cable trays. Pick sources (Ctrl, right-click), click start and final points (need not be on the same target). Honors auto routing connection threshold and bridges gaps to find an optimal route; if none is found nothing is routed. Control point handling as in auto route (Control points option). Works on empty/partial targets. Repeatable.
**Acceptance:** Select two points on different bundles, verify the wire is routed across the gap, and unchanged if the gap exceeds the threshold.

### HPRJ-057 Unroute selected objects `[ext]`
**Shall:** Seized Schematic shall unroute selected sources from the enabled target classes.
**Details:** Sources: wires, rapid-prototype wires, cables, empty cables, rapid-prototype cables, prefabricated cables, bundles, surface protections, looms, wrap tapes, flexible tubing. Either preselect then run, or run then pick (right-click ends); removes the sources from all targets in the enabled classes. One-step; also in object context menu.
**Acceptance:** Unroute a cable with Into bundles on; it leaves its bundles but stays in cable trays if that option is off.

### HPRJ-058 Electrical-class-based routing `[ext]`
**Shall:** Seized Schematic shall restrict auto routing by electrical classes.
**Details:** Each source or target occurrence may carry multiple electrical classes (Routing section of properties). The class property of a library wire holds one class; more can be added per occurrence in the document. Classes defined in a document are not transferred; project defaults are defined in project-level settings (electrical class routing). Targets also have an Electrical classes routing filter acting as allow-list or deny-list; the field offers existing classes or accepts new ones. Manual routing can override the filter.
**Acceptance:** Deny class "HV" on a bundle; auto route skips an HV wire but manual routing still works.

### HPRJ-059 Auto place attached parts `[ext]`
**Shall:** Seized Schematic shall automatically place, remove and replace wire terminals, cavity seals and cavity plugs.
**Details:**
- Attached parts must be pre-assigned in the library to connectors, connectable objects, terminals, special components. A new attached part inherits the wire harness identifier of its host.
- Wizard (Data > Auto place attached parts): choose objects (wire terminals, wire terminals on pins, cavity seals, cavity plugs) and mode: *Add* (no replacing), *Remove* (other settings irrelevant), *Delete redundant objects* (keeps one terminal per wire end, one seal/plug per pin; also a terminal on a pin that already has a wire is redundant; other settings irrelevant).
- Placement rules: *Place <object> if required* (only parts flagged required in the library); *Replace all <objects> while placing* (replace manually placed attached parts by the library-defined suitable ones; only together with Add; honors the required flag); *Enforce one wire terminal for multiple wires* (overrides pin-level Multiple wire terminal setting; the same terminal is added to every wire end on the pin and BOM quantity is 1; if off each wire end gets one terminal and BOM sums up quantities); *Place wire terminals graphically*; *Propagate cable unit assignment* (attached parts take the host's cable units).
- Selection rules: wire terminal on wire ends chosen by wire cross-section and, if the terminal's insulation crimp required flag is set, also outside diameter (otherwise only cross-section); wire terminals on pins go on pins with no wire, using the first terminal in the library list, ignoring dimensions; cavity seals go on pins with a wire, chosen by wire outside diameter and connector cavity size; cavity plugs go on pins without wire, chosen by cavity size.
- Multiple wires on one pin are treated as lying side by side: total outside diameter = sum of diameters (a diameter derived from cross-section when none given, e.g. 1 mm2 gives 1.13 mm, 0.5 mm2 gives 0.8 mm, total 1.93 mm; equivalent total cross-section 2.926 mm2); with specified insulation diameters sum those instead (1.5 + 1 = 2.5 mm). The terminal's ranges must cover those totals.
- Start runs placement and shows a result list (errors red, successes black); Save log file writes it; Finish closes. Default for Multiple wire terminal can be set in document automatism settings.
**Acceptance:** With two wires 1 mm2 and 0.5 mm2 on one pin, verify the chosen terminal covers 2.926 mm2 and 1.93 mm.

### HPRJ-060 Constraints `[ext]`
**Shall:** Seized Schematic shall support master/slave constraints between objects in 3D documents.
**Details:**
- Types: *Simple constraint* (between any existing objects; supports orientation switching) and *Offset constraint* (created automatically when a component is placed on another via surface/edge/circle/arc snap; has an Offset property defaulting to 0, editable in the constraint's property grid).
- Possible relations: control points of a path to a surface; two control points of same or different paths; imported 3D geometry to other objects; assembly/device members to other objects. Objects may have multiple master and slave constraints.
- Behavior: moving/rotating a master moves/rotates all slaves; moving a slave moves only itself. Constraints are listed under a Constraints node of the tree.
- Create: Edit > Tools > Create simple constraint; click master, Ctrl+click slaves, right-click to place.
- Delete: select constraint and press Del, or use the Delete button in the Constraints section of the master or slave object; deleting removes the master and all subordinate constraints of that master.
- Switch orientation: object properties > Constraints > Edit constraint > Toggle master/slave reverses parent/child.
**Acceptance:** Create a master with two slaves; move master and both move; toggle and verify reversed behavior.

### HPRJ-061 Patterning `[ext]`
**Shall:** Seized Schematic shall create regular patterns of copies of placed parts.
**Details:**
- Applies to connectors, connectable objects, terminals, parts, housings, backshells, leading parts, grommets, clips. Already patterned objects cannot be patterned again.
- Command Edit > Tools > Create pattern with the selected objects. Command bar: General settings (Mandatory and Optional accessory inclusion), Distance (coordinates and offset per direction; negative values reverse), Number (copies per axis), Naming pattern (prefix, name separator, starting suffix number; numbered automatically). Live preview; rotate with the rotation handle; OK creates.
- Result nested under a Pattern node beneath the type node (e.g. Connectable objects > Pattern) including the original. The pattern node can be moved, rotated or deleted as a whole; individual members cannot be moved, rotated, deleted or replaced.
- Delete entire pattern: delete any member -> removes node, all copies and the original. Delete pattern node only: delete the node itself -> all members including the original stay and are re-nested under their type node.
**Acceptance:** Pattern a connector 3x2; delete the node only and verify 6 independent connectors remain.

### HPRJ-062 Placing parts `[ext]`
**Shall:** Seized Schematic shall place library parts with snapping and alignment aids.
**Details:**
- Applies to connectors, connectable objects, terminals, leading parts, clips, grommets, general parts, backshells, connector housings, assemblies, devices. Placing a part on another creates a constraint.
- Flow: Place menu, choose part type; part navigator; OK. The part sticks to the cursor centered on its main handle. Left-click to place freely, or enter coordinates in command bar and OK. Rotate by Angle value + Rotate buttons or R (T while placing).
- Alignment: if the part has a coordinate system, lock axes X/Y/Z and choose positive/negative directions, then drop onto an existing coordinate system. Snap targets (toggle buttons): surfaces/edges/circles/arcs, coordinate systems, handles, mounting points. G cycles handles, mounting points, coordinate systems, origin. If the placed part has a main handle and the target has mounting points, it aligns by the main handle to the mounting point; Left/Right arrow selects among several mounting points.
- Visibility of coordinate systems/handles/mounting points toggled via View > Show coordinate systems/handles/mounting points (or key).
**Acceptance:** Place a connector onto a mounting point and verify a constraint is created.

### HPRJ-063 Replacing parts `[ext]`
**Shall:** Seized Schematic shall replace placed objects by other library parts of the same type under compatibility rules.
**Details:**
- Edit > Edit > Replace on a selection (multiple same-type objects can be replaced at once); choose part in part navigator.
- Cables: cable by cable and ribbon cable by ribbon cable only (no mixing); new cable must contain wires with same names as the active wires of the old (deactivated wires not checked); surplus wires of the new cable stay deactivated (activatable later); shape, length, control points of cable components are kept; only the cable is replaced, mapped connectors irrelevant.
- Connectable objects (connector, terminal, relay, contactor, sensor, switch, pushbutton, signal device): may be replaced by any connectable object or wire terminal; pin properties must match - on mismatch a "Replace: data mismatch" dialog lists requirements (informational only). Pins vs grouped pins interchangeable only if just wires (no shield/insulator components) end there; cable components ending on grouped pin require grouped pin target; ribbon grouped pin only to ribbon grouped pin; ribbon grouped inline pin only to ribbon grouped inline pin; names of (ribbon) grouped pins need not match; terminal designation is not replaced.
- Leading parts only with leading parts, clips with clips, grommets with grommets; if nothing is routed through, endpoint names/interconnection need not match; if a path is routed, end-point names and internal interconnection must match (for clips, clip point name).
- Special components (splice, fuse, light, capacitor, resistor): replaceable by another special component; if a wire is on a splice pin, new pin must have the same name; pin properties must match as above.
**Acceptance:** Replace a 4-wire cable with a 5-wire cable of same wire names; fifth wire is deactivated.

### HPRJ-064 Update parts from library `[ext]`
**Shall:** Seized Schematic shall refresh placed parts that changed in the active library.
**Details:** Data > Update parts from library opens a dialog listing parts; select, Start; result lists replaced parts and, in red strikethrough font, not-replaced ones; Finish. Replacement obeys the rules of HPRJ-063; all object types may be updated at once.
**Acceptance:** Change a connector in the library, run update, and see it replaced; one violating pin rules is struck through.

### HPRJ-065 Visibility: show, hide, isolation, interactive visibility `[ext]`
**Shall:** Seized Schematic shall provide show/hide, isolation and interactive visibility commands for 3D and 2D documents.
**Details:**
- Show (popup, S, or row button - single object only via row button); Show all (popup in empty area). Hide (popup/row button; node grays out); Hide all but selected.
- Isolation mode (View > Visibility): all non-selected objects vanish, edits apply to the isolated ones; ending the mode (same command) restores the others.
- Interactive visibility: hidden objects turn transparent; left-click makes a transparent object visible permanently; right-click hides an overlapping object to reach one behind; Cancel or Esc ends; previously visible objects remain visible plus chosen ones.
**Acceptance:** Hide objects, run interactive visibility, click one transparent object, press Esc; it stays visible.

### HPRJ-066 Saved views panel `[later]`
**Shall:** Seized Schematic shall let users save, apply, rename, replace and delete named views.
**Details:**
- Views panel (3D and 2D documents) with slots; first eight slots bound to F2-F9. Create: click an empty slot or right-click > Replace with current view; or Add current view to append a slot with a preview image.
- Each view records toggles: Set camera, Set visibility, Set cutting planes, Highlighted permanently - each toggle decides whether applying the view restores that aspect or keeps the current state.
- Rename view name and description by clicking the field (confirm by clicking away or Tab). Slots have no name until assigned.
- Apply: double-click or right-click > Use view; first eight via function keys.
- Delete: a predefined-key slot only loses its view (slot remains); other slots are removed. Replace with current view: select, Replace with current view in toolbar or menu, type new name.
**Acceptance:** Save a view with visibility toggle off; apply it later and confirm visibility unchanged.

### HPRJ-067 Predefined views and zoom commands `[later]`
**Shall:** Seized Schematic shall provide standard camera views and zoom commands.
**Details:** View > Predefined views: ISO, Top, Bottom, Right, Left, Front, Rear (also numpad keys, always active in 3D). Zoom commands: Fit (all objects), Zoom to (selection; also in popup), Zoom to area (drag rectangle).
**Acceptance:** Press numpad 7 for top view.

### HPRJ-068 Work instructions (scenarios and steps) `[later]`
**Shall:** Seized Schematic shall let users author step-by-step instruction scenarios inside 3D documents.
**Details:**
- Scenarios panel: list of document-specific scenarios; each opens by double-click or "Open scenario". Scenarios track progress; Reset and Done commands; Copy/Paste (also across documents or projects); drag to reorder; Delete; Export to PDF (selected scenarios via Ctrl/Shift, or all when none selected). Add scenario via toolbar or the Add tile.
- Scenario view: name, description, step list; step commands: Add step, Delete step, Apply view (view saved with the step), Reset step, Done, Copy, Paste, "Apply view when changing steps" toggle; steps reorderable by drag.
- Step view: short description and rich-text details; scene toggles - restores camera state, visibility state, cutting planes state, permanent highlight state; "Restore saved states from this step"; "Replace view in the step with current view"; "Mark as finished" (click again to unmark). Navigation buttons: back to list, previous step, next step (the next button becomes Add step on the last step). While editing step text, Undo/Redo apply to the text only.
- Steps are mainly consumed after HTML export (HPRJ-051).
**Acceptance:** Create a two-step scenario with different camera views, export to PDF and verify both steps appear.

### HPRJ-069 Cutting planes `[later]`
**Shall:** Seized Schematic shall provide movable cutting planes for exposing hidden geometry.
**Details:** Panel enabled via View > Panels > Cutting planes. A global Cutting planes checkbox turns the effect on/off without deleting planes. Three default axis-aligned planes (XY, YZ, XZ) that can be renamed, removed, and restored through a Default cutting planes button. Add: click Add, then pick an object surface or enter X/Y/Z direction parameters; name can be given in the command bar. Remove button per plane. A slider per plane spans the full scene extent (-1 = minimum, 1 = maximum position along the axis, also counting objects that disallow cutting). Only objects with property Allow cutting are cut (by default only imported 3D models). Planes are saved per view (see HPRJ-066); switching to another view may therefore show different planes. Shift+C toggles cutting planes.
**Acceptance:** Cut an imported STEP model with the XY plane at slider 0.2; a cable (Allow cutting off) stays uncut.

### HPRJ-070 Alignment commands `[ext]`
**Shall:** Seized Schematic shall align objects by auxiliary objects, edges, surfaces and points.
**Details:**
- Align coordinate systems/handles/mounting points (Edit > Alignment > Auxiliary objects): these must exist in the library part; source (to be moved) then target; lock axes or toggle direction in command bar; preview; click to align.
- Place edge on edge (Alignment > Edges): source edge, hover target edge, click. Place surface on surface (Alignment > Surfaces): N flips direction. Place point on point (Alignment > Points): connects two key points or control points (also pins); objects remain two.
- Space repeats each command.
**Acceptance:** Align two connector faces and flip with N.

### HPRJ-071 Anchored objects `[ext]`
**Shall:** Seized Schematic shall allow anchoring objects to fix them in place.
**Details:** Anchorable: library components, path control points, imported 3D models. Anchored button in Position section or tree row; anchored rows turn yellow. Anchored objects cannot be moved/rotated. Constraint interplay: slaves can move even when their master is anchored; a master cannot move if its slave is anchored.
**Acceptance:** Anchor a connector; Move command refuses it.

### HPRJ-072 Copy and paste shape `[later]`
**Shall:** Seized Schematic shall copy the shape of one path to another.
**Details:** Works on bundles (and surface protections), wires, cables; source needs at least three control points. Select source (Ctrl+click an end point to define the starting end), Copy shape (popup); select target (likewise define start end), Paste shape; target shape mirrors the source.
**Acceptance:** Copy the shape of a 4-point bundle to another bundle; geometry matches.

### HPRJ-073 Connecting, disconnecting and reconnecting wires `[ext]`
**Shall:** Seized Schematic shall provide a connections editor and a reconnect command for wire-to-pin assignments.
**Details:**
- Editor (title varies: Special components, Grouped pin, Ribbon grouped pin, Connection pin editor; identical behavior), opened by the Connections button in General properties of a special component, connectable-object sub-node or connection pin with wires. Sections: *Unconnected wires* (connected to the host but not to a virtual pin); *Connectable object* (upper list: Pin name, Color, connected wires separated by semicolons; lower list per wire: Wire name, Color, Diameter, Opposite pin). Checkbox "Use one wire terminal for multiple wires". Add auxiliary pin button creates a pin for spare wires so the Tasks list does not complain; it can be deleted.
- Connect: select pin, select unconnected wire, Add wire (or double-click); OK. Disconnect: select pin, select wire in lower list, Remove wire (or double-click); OK.
- Reconnect (Edit > Edit > Reconnect): moves a wire or ribbon cable end from a pin/grouped pin/ribbon grouped pin/splice to another: pick wire, pick the pin/object to free, pick the new one. Repeatable.
**Acceptance:** Move a wire end from pin 1 to pin 2 via reconnect and verify the opposite pin column updates.

### HPRJ-074 Fixed length `[ext]`
**Shall:** Seized Schematic shall support a required fixed length for cables, wires, bundles and surface protections with live feedback.
**Details:**
- Properties: Fixed length checkbox, Required length, Snap checkbox, Customized tolerance checkbox (otherwise the default relative/absolute tolerance from document length-calculation settings).
- While moving or rotating something that changes the length, an annotation shows path name and Length / Required length. Length includes global extra length, fixed extra length of connectors/terminals, embedded length of special components, rounding, etc.
- Defaults (annotation visibility, mouse snapping) in length calculation settings. When snap is on, the cursor sticks within tolerance around the required length; after snapping, the user moves a small distance to leave the zone, and smooth movement toward higher precision is allowed.
- Tasks list offers a Fixed length check verifying the current length lies within tolerance of the required length.
- Moving a bundle/cable-tray control point is blocked once any routed cable with fixed length reaches its length; Alt held while moving overrides.
**Acceptance:** Set Required length 300 with 2 tolerance; drag a connector; cursor snaps near 300 and the task check passes within tolerance.

### HPRJ-075 Material editor `[later]`
**Shall:** Seized Schematic shall let users assign and edit visual materials on harness objects.
**Details:**
- Materials can exist on surface protections and library elements (cuboids, cones, cylinders) from the library and on imported 3D models; in the project environment they can be applied to bundles, parts, backshells, connector housings and imported models. Display depends on the current view.
- Material drop-down in properties has Edit and Reset (removes assignment). Changes do not modify the library.
- Editor: Name and preview; Diffuse color, Ambient color, Emissive color, Specular color, Specular exponent, Transparency; Textures: Diffuse map, Normal map, Reflection map (Browse to add image, Delete to remove); OK saves, Reset reverts; live preview.
**Acceptance:** Set a diffuse texture on a housing and see it in the scene; Reset removes it.

### HPRJ-076 Merge and split bundles `[ext]`
**Shall:** Seized Schematic shall merge two bundles at a common point and split one bundle at an inner control point.
**Details:** Merge bundles: select the point shared by two connected bundles, Edit > Organizers > Merge; they become one bundle. Split bundle: select an inner control point, Edit > Organizers > Split; the point becomes the common point of the two resulting connected bundles.
**Acceptance:** Split then merge a bundle and verify the original segment count.

### HPRJ-077 Merging control points `[ext]`
**Shall:** Seized Schematic shall merge control points to connect organizers and place parts on paths.
**Details:**
- Pull wire/cable/bundle through a clip: choose an inner point (needn't be an existing control point), click the clip; a control point is placed on the clip. If the clip is selected first, the clip moves to the point.
- Pull ribbon cable through an inline ribbon grouped pin: same, point on the grouped pin; reverse order moves the grouped pin.
- Connect a bundle end point to a leading part (or grommet) end point.
- Replace a bundle control point by a special component: bundle point moves to the component and the bundle splits in two; selecting the component first moves it to the point.
- Connect two bundles: if the first selection is an inner point, the second must be an end or shared point and the first moves there; if the first is an end point, the second can be an end, shared or inner point (need not exist) and the first moves there.
- Connect two cable trays: second tray's control point moves onto the first's and forms a junction; the second tray adapts to the first; control points are eligible only if the merge keeps within the horizontal/vertical mode switching limits of cable trays.
- Shared point: a point common to two or more organizers; drawn in a distinct color configurable in document settings (control points node).
**Acceptance:** Merge an inner bundle point with another bundle's end point; the two bundles share that point and it renders in the shared color.

### HPRJ-078 Move, rotate and scale objects `[ext]`
**Shall:** Seized Schematic shall move and rotate multiple objects and scale imported geometry.
**Details:**
- Movable/rotatable: connectors, leading parts, special components, housings, backshells, path control points, and whole paths (select path first). Several at once.
- Command (Edit > Manipulate > Move/Rotate) before or after selection; command bar: choose Global or Local (object) coordinate system; Position section: enter value + OK for an axis, command stays active; axis handlers can be dragged; Cancel ends.
- Ribbon cable control point with simple folding set shows a special handler giving independent in/out vectors and angle.
- Alt overrides the fixed-length block (HPRJ-074).
- Scale (Edit > Manipulate > Scale) only for imported geometry (STEP and other formats); proportions preserved; drag the handler or set Scale in Position properties; Esc ends.
**Acceptance:** Rotate two connectors together around local Z by 90 degrees.

### HPRJ-079 Highlighting `[ext]`
**Shall:** Seized Schematic shall provide mouse-over highlighting with tooltips, permanent highlighting and whole-path display.
**Details:**
- Enable highlighting (View > Options): hovering highlights objects and shows tooltips (wire source/target, wire length, connector pin count, ...). Tree-row hover highlighting remains active unless disabled in settings; permanent highlight works regardless.
- Permanent highlight: object stays marked even unselected, visible through other objects but selectable only if directly visible. Default color in application settings (3D documents > Environment); additional colors defined per project. Ways to set: context menu Highlight permanently (optionally a project color, remembered per object while it is still defined); Highlighted permanently checkbox in properties; quick-action button in tree view. Remove per object (menu or checkbox) or all at once.
- Saved views can include permanent highlights (HPRJ-066).
- Show whole path (View > Options): hovering over a wire/cable bundle highlights it together with the objects it is routed in; permanent highlight then keeps the whole path highlighted.
**Acceptance:** Permanently highlight a wire with whole-path on; its bundles stay highlighted.

### HPRJ-080 Selecting objects in 3D documents `[ext]`
**Shall:** Seized Schematic shall provide selection tools for 3D documents.
**Details:** Click selects; Ctrl+click adds; dragging a rectangle selects all within; selection highlight color is configurable. Alt+click opens an object selection dialog listing every selectable object at that spot (click an entry to select; Show all toggles visibility of related items). Unselectable objects show a Selectable button in the tree. Selection modes: surface (L), free-space (J), key point (K).
**Acceptance:** Alt+click on overlapping objects and pick the hidden one from the list.

### HPRJ-081 Show control points and auxiliary objects `[later]`
**Shall:** Seized Schematic shall toggle visibility of control points and of auxiliary objects.
**Details:** View > Filter > Show control points: on = all control points of paths visible, off = only start and end points. View > Show auxiliary objects (V): toggles coordinate systems, handles and mounting points defined in library parts.
**Acceptance:** Turn control points off; only path ends remain.

### HPRJ-082 Loops `[ext]`
**Shall:** Seized Schematic shall provide loop objects storing extra length on paths.
**Details:** Auxiliary > Prototypes > Loop; click a suitable control point of a bundle (including with surface protection), cable or wire (preselecting the point places immediately). The loop inherits the object's wire harness ID. Properties: Diameter; Number of loops; Length (total length stored). Loop length is included in the length of its host. Repeatable.
**Acceptance:** Add a loop with 2 turns; host length increases by the loop Length.

### HPRJ-083 Remove special component from bundle; repeat cable tie `[ext]`
**Shall:** Seized Schematic shall offer removal of a special component from a bundle and multiplication of cable ties.
**Details:**
- Remove special component: select it, Edit > Organizers > Remove special component, click in empty space to drop it there; not possible for a component on a wire; repeatable.
- Repeat cable tie: select a placed tie, Edit > Organizers > Repeat cable tie; in command bar give distance between ties (in the cable-assembly flavor optionally the number; the other value is derived and the last value entered wins); OK distributes ties evenly; avoid spacings that put a tie on a control point. Works on bundles and surface protections.
**Acceptance:** Repeat a tie with distance 50 on a 200 mm bundle; ties are evenly spaced.

### HPRJ-084 Stretch and shrink surface protection `[ext]`
**Shall:** Seized Schematic shall extend or reduce a surface protection across connected bundles.
**Details:** Stretch (Edit > Surface protection > Stretch): select protection, click an adjacent bundle; bundles must share one point; only a single path, not both arms of a branch. Shrink: select the protection to remove it from a bundle, or remove a segment between two shared points to restretch along another path. Repeatable.
**Acceptance:** Stretch a loom over a neighboring bundle, then shrink to remove it.

### HPRJ-085 Wire coating `[ext]`
**Shall:** Seized Schematic shall support coatings on wire ends.
**Details:** For wires and cable wires; select a wire end in the tree, tick Coating, set Coating length and Coating material. Length may not exceed the stripping length. Coatings are drawn in nailboards/cable drawings; wire/cable reports and wire lists get columns coating, coating length, coating material for from/to ends; connectable object and special-component reports get coating, length, material columns.
**Acceptance:** Set a coating longer than stripping length and see it rejected.

### HPRJ-086 Drawing header (title block) definition `[later]`
**Shall:** Seized Schematic shall allow a drawing header (title block) to be defined in the library for use in 2D harness documents.
**Details:** Drawn in a 2D window of the library item (one by default, more can be added) with rectangle/line commands, then text elements inside the grid; text fields get external values via a formula editor or are edited manually in the project environment.
**Acceptance:** Create a header with a text field bound to project name; value appears in a drawing.

### HPRJ-087 Measure distances `[later]`
**Shall:** Seized Schematic shall measure distances in 2D and 3D windows.
**Details:** Measurements are temporary and disappear when another command starts or on Delete. Types: Linear distance (start and end point) and Continued distance (chain; each left click adds a link, total shown at the end; right-click ends). Edit > Tools > Measure distance, then in the command bar choose Free, Key point or Surface dimension. Persistent 2D dimensions use a separate Dimension command.
**Acceptance:** Chain-measure three points and see the total.

### HPRJ-088 Cable-assembly flavor: scope and differences `[later]`
**Shall:** Seized Schematic shall provide a cable-assembly (machine cabling) configuration of the harness module with a reduced project model centered on cablespaces.
**Details:**
- Project contains variants, cablespaces, attached documents. Its overview stresses managing machine cabling in 3D space, importing machine 3D models and ECAD-sourced cable-unit/wire-harness data (through the ECAD-integration pane), runtime tasks (bending radius, missing attached parts, consistency).
- Shortcut set limited to cablespace commands: Manual route, Place bundle, Place connector, Place control point, Toggle cutting planes, Move, Rotate, Rotate while placing, Scale, Show auxiliary objects, surface/free-space/key-point selection, switch coordinate system, next/previous mounting point, Add to bookmarks (same keys as HPRJ-005).
- Project and variant info panels are the same as in HPRJ-016 and HPRJ-020.
- Revision applies only to cablespaces (see HPRJ-014), including export/import of revisions.
- Path diameter limited to bundles (HPRJ-036).
- Cable units and wire harnesses cannot be created in a cablespace, only imported (HPRJ-091, HPRJ-092).
**Acceptance:** In the cable-assembly flavor the structure tree offers no nailboard or workdesk nodes.

### HPRJ-089 Placing cable ties and labels (cable-assembly specifics) `[ext]`
**Shall:** Seized Schematic shall place cable ties and labels on bundles, cables and wires.
**Details:**
- Cable tie: ties a bundle of wires; placed on bundles; inherits the bundle's wire harness ID. Place > Others > Cable tie -> part navigator -> OK (if a suitable object was preselected the tie is placed immediately) -> click a supported object; repeat with space. Repeat cable tie: after selecting a placed tie, Edit > Organizers > Repeat cable tie; the command bar takes either the number of ties or their spacing; the other quantity is computed and, if both are typed, the later entry prevails.
- Label: adhesive or plastic tab for bundles (including with surface protections), cables, wires; inherits wire harness ID; Place > Others > Label -> part navigator -> click supported object; repeatable.
**Acceptance:** Repeat a tie with count 4 and verify spacing derived; then enter spacing and verify count recalculated.

### HPRJ-090 Surface protection and shrink tubing placement `[ext]`
**Shall:** Seized Schematic shall place surface protections (including shrink tubing) on bundles.
**Details:**
- Surface protection kinds: generic surface protection, looms, wrap tapes, flexible tubing, braided sleeves, shrink tubing (tube that contracts when heated). Targets: bundles; a single protection can span several connected bundles via Stretch/Shrink (HPRJ-084).
- Placement: automatically between two end points, or manually between any control/end points of targets; either on an existing target or freely in the window (a bundle is then created together, and other objects can be routed through later).
- Placing: Place > Surface protections > type -> part navigator -> OK; in Properties choose mode *Free* (snap to existing bundles/protections, their control points, leading-part end points, clip points), *Surface* (place onto surfaces with a surface offset, still free, not snapped), or pick a bundle; Backspace removes an accidentally placed point; coordinates may be typed in command bar + OK; right-click finishes.
- Design aids: place freely, on a key point or anywhere on a surface; combinable.
**Acceptance:** Place a shrink tube on a bundle using Free mode; it snaps to bundle control points.

### HPRJ-091 Cable units: adding objects `[ext]`
**Shall:** Seized Schematic shall let users add objects to cable units that were imported from an ECAD project.
**Details:**
- A cable unit is an arrangement of wires, cables, ties, labels etc.; in the cablespace it can only come from the ECAD project through the integration pane or from a harness data exchange file import. Cable units appear under a "Wire harnesses / cable units" tree node; properties editable: Part number, ERP number, Name, Description, Free properties.
- Any 3D object can be added, but an object belongs to at most one cable unit at a time.
- Flow: right-click object > Add to cable unit; with exactly one unit and one candidate it is added directly; with several units, choose the unit; with several candidate objects the command bar lists them with Check all / Uncheck all and Remove from cable unit controls. For a cable wire candidates are connected connectable objects, labels, cable ties and surface protections the cable is routed through.
**Acceptance:** Add a label to a unit; adding it to a second unit is rejected.

### HPRJ-092 Wire harness membership and separators `[ext]`
**Shall:** Seized Schematic shall manage wire harness membership of objects in cablespace documents, with propagation and separator rules.
**Details:**
- Wire harness definition: arrangement of wires/cables with branches, tied or sheathed. Harnesses cannot be created in a cablespace, only imported; objects can be added/removed and harnesses deleted.
- Setting "Auto propagate wire harness affiliation" (cablespace automatism, default on): assigning an object adds all connected objects to the same harness; off = only the selected object.
- Wire harness separator: Advanced-section property that blocks propagation (e.g. a PLC connected to two harnesses).
- Assign through the Wire harness drop-down in the General properties section.
**Acceptance:** Two harnesses linked via a PLC: with separator on the PLC, adding an object to harness A does not pull harness B objects.

### HPRJ-093 Bundle creation and interpolation `[ext]`
**Shall:** Seized Schematic shall place bundles with spline or rounded-corner interpolation.
**Details:**
- Bundle: virtual grouping of wires defining path shape; not physical, not in BOM; may be pulled through other bundles and leading parts; other bundles, cables, wires can be pulled through bundles.
- Interpolation: *Spline* (passes through control points) or *Rounded corners* (straight segments, bending radius at middle points). Chosen in the command bar while placing, or in properties afterwards; the last-used value is remembered for the next object supporting it.
- Diameter: empty bundle diameter editable in General properties; with contents the diameter is recalculated per algorithm; default color and diameter algorithm in cablespace settings.
- Placing: Auxiliary > Prototypes > Bundle; click first end point (or enter diameter and coordinates in command bar, OK); further points likewise; leading-part end points and clip points can be used as intermediate points; path diameter and interpolation changeable during placement; Backspace deletes the last point; right-click or Finish ends; space repeats.
- Ties and labels can be placed on bundles.
**Acceptance:** Place a 3-point bundle with Rounded corners, radius 15; the middle point bends with radius 15.

### HPRJ-094 Placing control points `[ext]`
**Shall:** Seized Schematic shall allow adding control points to bundles, cables and cable trays.
**Details:** Auxiliary > Prototypes > Control point; left-click on a supported object (all selectable objects highlight on hover); repeat with space. Control points are virtual shape aids; they are deleted automatically when the host object gets routed through another object.
**Acceptance:** Route a bundle with an added control point through a clip-bundle and see the point removed.

### HPRJ-095 Rapid prototyping parts overview `[ext]`
**Shall:** Seized Schematic shall provide library-independent rapid prototyping parts for quick design.
**Details:**
- Concept: quick partial or full models focused on function. Parts: rapid prototyping cables, ribbon cables, wires, connectable objects, splices and similar; created directly in the project environment and modifiable before placement.
- They are not listed in placement history and cannot be bookmarked; otherwise behave like their library counterparts and have own icons in tree views. Placement supports free, key-point and surface modes.
**Acceptance:** Place a rapid prototyping cable without any active library.

### HPRJ-096 Rapid prototyping part properties `[ext]`
**Shall:** Seized Schematic shall provide editable properties and shared-property behavior for rapid prototyping parts.
**Details:**
- Shared properties (all RP parts): weight per item (value+unit), cost per item (value+unit), minimum order quantity, lead time, temperature. With the document option "Share general properties" on, editing a shared property of any placed RP part changes all existing RP parts of the same type (and the defaults); newly placed parts of the type start with no properties defined.
- Editable: RP cables - name, outside diameter, minimum bending radius, separation code, electrical class, wire harness. RP ribbon cables - name, separation code, electrical class, wire harness. RP connectable object - REFDES, selectable, in bill of materials, connectable object type, required wire terminal / cavity seal / cavity plug, wire harness. Grouped pins of RP connectable object - name, color, fixed extra length, cavity size, preferred coating, stripping length, in bill of materials, multiple wire terminal, pin requirements, wire harness.
- Non-active wires: Add non-active wire (properties button) adds one; popup Add wire(s) prompts for a Number (up to 100); Activate/Deactivate wire via popup; wires removed via Delete or Del key. RP ribbon cables: Add wire button adds one (prompts for end pin if branched); Add wire(s) same as for cables. RP ribbon connector grouped pins can receive pins the same way.
**Acceptance:** Edit weight on one RP splice with sharing on; all RP splices change.

### HPRJ-097 Document preview settings `[later]`
**Shall:** Seized Schematic shall let users choose which 3D view is stored as the document preview.
**Details:** A "Preview layout" setting specifies the 3D view type used as the preview image of the document (cable-assembly settings page). Overlaps with HPRJ-017 preview behavior.
**Acceptance:** Change the preview layout and confirm the structure-tab preview updates.
