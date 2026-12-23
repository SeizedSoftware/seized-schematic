# User Interface, Workspaces and Settings

## Overview
This area defines how a user works with Seized Schematic: the main window with its ribbon, quick access toolbar, status bars, backstage view and dockable navigators; the dialog conventions shared by all features (dialog memory, tables, filters, schemes, drag and drop, pop-up menus); the workspace mechanism that stores whole window layouts; and the layered settings system (project, user, workstation, company) with import, export, reset and rights-based access. Almost every other functional area plugs into these mechanisms (navigators, property editing, filters, schemes, settings pages), so the rules here are shared infrastructure and must be implemented generically rather than per dialog.

## Concepts and data model

### Settings layers
| Layer | Scope | Storage unit (logical) | Notes |
|---|---|---|---|
| Project | one project | settings store saved with the project, tagged with program version | follows the project to any workstation/user; defaults supplied by the program, editable and saved with the project |
| User | one operating-system user | one store per (program version, user name) | loaded for the OS user regardless of workstation |
| Workstation | one computer | one store per (program version, station id) | any user of the workstation may change it |
| Company | all workstations | one store per (program version, company name) | company name read from the OS; if none is set, a generic "Basic" company store is used |

- Each store is a database plus a small access/link file; all stores live in a shared configuration directory (local, or on a server volume for network installs). Seized Schematic may choose its own file format but must keep the four layers, versioning by program version, and the per-user / per-station / per-company keying.
- Settings are organised in a tree: main category (Project, User, Workstation, Company) > sub-categories > leaf settings pages. The leaf pages are what the user edits. Some features also expose a module-local settings dialog; values set there are local and take precedence over the project-wide setting.
- Schemes (named, reusable groups of settings) exist for many features. See the scheme requirements.

### Scheme
A scheme has: name (unique within its dialog/type), description (free text), origin (shipped/read-only default, or user-defined), storage scope (user-specific by default; for navigator filter schemes and navigator display-configuration schemes optionally project-specific) and a payload specific to the feature. Shipped default schemes cannot be edited or deleted. The last user-specific scheme of a type cannot be deleted.

### Workspace
A workspace is a scheme that records: size and position of the main window and of every editor window, the docking state of each dockable dialog (docked side, tab group, flyout, floating, size, position), the insert-center placement, and the ribbon/quick-access customisation.

### Dialog memory
Per user and per dialog: size, position, screen resolution at save time, minimised/maximised state, splitter position, active tab, last selected row or tree branch, table column widths, row heights, bold flags. Exchangeable through user-settings export/import.

### Property/value display rules shared by tables
- Table cells offer different pop-up menu items depending on field type and on whether the cell is merely selected or being edited.
- Multilingual text fields may carry a marker icon depending on a user setting.
- A property value that differs from its specification source (part reference, logic model, segment template) is highlighted.

## Requirements

### UI-001 Application start, session restore and exit `[core]`
**Shall:** Seized Schematic shall start into a pre-configured main window, optionally restore the previous session, and on exit persist all interface state.
**Details:**
- Startup may open the most recently used project(s) and, only if that is enabled too, the most recently used page in the graphical editor; both are user settings (see the user interface settings requirement). With them off, the program starts with no project.
- Exiting is possible at any time via the backstage Exit command or Alt+F4. On exit all data and interface state (open dialogs, hidden ribbon tabs, window layout, docking) is saved and reapplied at the next start.
- When a project-rights mode is active, a sign-in may be required before work is allowed, depending on the rights operating mode.
- An optional online account sign-in (e-mail and password) before the main window opens is a cloud-integration feature, not required for the offline product `[later]`.
- On the first start of a new program version, the import-settings dialog (see settings import) is offered so the user can carry over settings areas from the previous version; selected areas are imported and the corresponding settings stores are created. Property configurations, dialog memory and tree/list configurations are included in that carry-over.
**Acceptance:** Enable "open most recent project" and "open most recent page", close with Alt+F4 on an open page, restart: the same project and page are open with the previous window layout.

### UI-002 Check for a newer program version `[later]`
**Shall:** Seized Schematic shall optionally check at startup whether a newer version exists and notify the user.
**Details:**
- A company-level setting "Check for a new version" (checkbox, under Company > Management) enables the check.
- When enabled and a newer version is found at the next start, a system message is raised and an icon appears in the main status bar; clicking the icon opens the download/installer manager.
**UI:** Settings page with a single checkbox.
**Acceptance:** With the checkbox on and a newer version available, the status bar shows the update icon after start; with it off, no check occurs.

### UI-003 Migration of settings on program update `[core]`
**Shall:** Seized Schematic shall let the user decide, on updating to a newer version, which settings are adopted.
**Details:**
- All settings are adopted on update, but a prompt lets the user choose per layer (user, workstation, company) what to take over; alternatively everything can be reset to program defaults.
- Schemes and configurations from versions older than the supported baseline are not directly usable; they must first be exported in the old version and then imported through a conversion import in the new one. Older toolbar and workspace files are not importable.
**Acceptance:** Update from a profile with custom user settings; choosing "user only" keeps user settings and resets the company layer to defaults.

### UI-004 Documentation access and context help `[core]`
**Shall:** Seized Schematic shall give access to product documentation, including context-sensitive help for the active dialog.
**Details:**
- The documentation is organised per chapter into Basics, Proceed-as-follows and Reference sections, plus overview material (property lists, placeholder lists).
- F1 in an open dialog opens the matching topic; a context-independent entry is available from the backstage Help page.
- Glossary terms appear underlined in topics; hovering highlights them and clicking opens the definition in a separate window.
- Documentation may be online and opened in the default browser.
**Acceptance:** Press F1 in the Filter dialog: the filter topic opens.

### UI-005 Documentation search, filter, language and URL copy `[later]`
**Shall:** Seized Schematic documentation viewing shall offer full-text search with suggestions, category filters, language switching and URL copying.
**Details:**
- Full-text search uses syntax familiar from web search engines, is tolerant of synonyms and misspellings, and auto-completes terms from the documentation index (also combined with a category filter).
- A "Search in" drop-down restricts results to a category: product variant/module or page type (for example operating instructions, check-run messages). The filter can be set before the search or changed on the results; results update to the chosen category.
- A language button in the help toolbar lists all available languages and shows the current page in the selected one.
- A toolbar button copies the current page URL to the clipboard (for support requests).
**Acceptance:** Type a partial term: suggestions appear; pick a category: only hits of that category are listed.

### UI-006 Backstage Help page `[core]`
**Shall:** The backstage view shall contain a Help page with documentation, support and product-information commands.
**Details:**
- Contents group: information portal (web site with product documentation, tips, release notes, global full-text search over all published technical material) and the help system.
- Support and updates group: support request form (web) and download/installer manager to install program components.
- Information group showing: product, licensed add-ons/modules, copyright/trademark, system information.
**Acceptance:** Open File > Help: all three groups are present and the information group lists licensed add-ons.

### UI-007 Main window composition, appearance and multi-screen use `[core]`
**Shall:** Seized Schematic shall present a configurable main window made of title bar, ribbon, quick access toolbar, dockable dialogs, editors and status bar, in light or dark appearance.
**Details:**
- First launch uses a pre-configured layout. The user can rearrange it and store the arrangement as a workspace.
- Appearance setting "User interface design": Light, Dark, or Automatic (follow the operating system). Dark mode renders navigators and dialogs dark with light text.
- Everything must be operable by mouse and keyboard; key assignments are user-changeable; multi-monitor use is supported through undocked editors and dialogs.
- Dockable dialogs and editors can be moved by dragging the title bar.
**Acceptance:** Switch the design setting to Dark: all navigators and dialogs use dark backgrounds; Automatic follows the OS theme change.

### UI-008 Ribbon structure and context-dependent tabs `[core]`
**Shall:** Seized Schematic shall provide a ribbon of tabs divided into task-oriented command groups, some tabs depending on the active editor.
**Details:**
- Hierarchy: tab > command group > command. Example: the Home tab holds groups for clipboard, page, 3D layout space, graphical preview, text, edit and find.
- User-defined tabs, groups and (through the plug-in API) commands can be added. The ribbon can be minimised to give more working area.
- The Insert, Edit and View tabs are context dependent: they exist only while an editor is open and their groups and commands vary with the editor type.
- An undocked editor shows its own ribbon containing only the context tabs. If the ribbon has been customised, an undocked editor shows only commands that belong to the categories Insert, Edit and View and are placed in those tabs; user-defined tabs, commands of other categories and actions are hidden there. A command of one category can still be placed in another tab (a View command in the Edit tab).
- A tab with cloud-service access, if present, is generated dynamically and is not customisable (see the cloud products requirement).
**Acceptance:** Open a page editor: Insert/Edit/View tabs appear; close all editors: they disappear.

### UI-009 Find-command search field `[core]`
**Shall:** The ribbon (and each undocked editor) shall offer a "Find command" field that locates commands by name.
**Details:**
- Typing a term lists matching commands (term "page" yields navigator, new, number, and so on). Selecting a result executes it, normally opening its dialog.
- Hovering an entry shows a tooltip with the command description and its location path in the form "[tab | group]". Location variants: gallery buttons add the gallery group; backstage commands show command area and group; commands living in the status bar show "[Status bar]"; commands not placed in the ribbon by default show a "Customize ribbon / Further commands (category)" hint; user-placed commands show their user path on an extra line.
- In an undocked editor, only the commands available in that context are found.
**Acceptance:** Search "export image": the result tooltip shows the backstage path; a user-added command shows both its default and custom path.

### UI-010 Ribbon adaptive layout and button kinds `[core]`
**Shall:** The ribbon shall adapt to window width and support three button kinds with attached drop-down command lists.
**Details:**
- On shrinking the main window: first labels of some commands are hidden (icon only), then groups collapse into single buttons whose commands open in a drop-down; at extreme widths only part of the ribbon is visible and scroll buttons at both ends shift the visible section.
- Button kinds: split button (main command on the button, more commands in the arrow list; e.g. Delete in the clipboard group); drop-down button (no own command, only groups the commands below; e.g. page macro); collapsed command group (group reduced to one button for space reasons).
- Small arrows beside buttons or below group names indicate such lists.
- Minimising: pop-up menu "Minimize the ribbon" or Ctrl+F1 toggles; when minimised only tab headers remain and clicking a tab shows its commands temporarily.
**Acceptance:** Narrow the window to 800 px: no command becomes unreachable.

### UI-011 Quick access toolbar `[core]`
**Shall:** Seized Schematic shall provide a user-customisable quick access toolbar for frequently used commands.
**Details:**
- Located by default in the title bar, left; optionally below the ribbon (checkbox "Show below the ribbon"). Defaults include previous page, next page, undo list and similar. A drop-down on the toolbar toggles visibility of default buttons.
- Adding commands: via the Customize dialog (Quick access tab) or via right-click on any ribbon command > "Add to quick access toolbar". Removal through right-click on the button > "Remove from quick access toolbar". Order is changed with up/down buttons. A Reset button (with confirmation) restores defaults.
- Persistence: the toolbar contents are kept across sessions; to be part of a workspace the configuration must be saved into a workspace (see workspaces).
- Commands that occur in several places in the ribbon depending on context (image file, DXF/DWG, hyperlink, QR code insertion) and cloud-service commands cannot be added.
- Button image is the command's standard image; a command with no image is shown as a coloured dot.
- Toolbars of older versions cannot be imported.
**UI:** Customize dialog "Quick access" tab: list "Tabs" (all ribbon tabs plus "All commands", which lists all commands eligible), list "Commands", add button, list of selected commands with up/down buttons, "Show below the ribbon" checkbox, Reset.
**Acceptance:** Add "Number" from the ribbon; restart; the button is still there; Reset restores defaults.

### UI-012 Main window status bar `[core]`
**Shall:** The main window status bar shall show project and system state indicators.
**Details:**
- Connection state of the current editor: a "#" sign means the project has out-of-date connections; "*" means the open page has out-of-date connections. "*" is also shown when, before saving wire ducts, routing ranges, wiring cut-outs or manual routing paths, the routing network of the layout space is found to be stale.
- "~" means the routing path network in some layout space of the project is stale; it persists until a project-wide routing run succeeds. Saving routing paths, routing points, topology interruption points or topology targets while editing the topology also marks the route as stale.
- Error icon: appears at the right edge when a new system message arrived since the system-message dialog was last opened; clicking it (or the hyperlink in the popup notification) opens the system-message dialog; icon is removed after viewing. If the user setting "Show notification for system messages" is on, a notification pops up for a few seconds in the lower right corner as well.
- Direct-editing icon: shown while direct editing mode is on.
- "+" sign: shown when an extended diagnostic logging mode (activated via a logging configuration tool) is on, since it can slow the program; the user can switch it off.
- Update-available icon (see version check).
**Acceptance:** Make a connection stale: "#"/"*" appears; regenerate: it disappears.

### UI-013 Editor status bar `[core]`
**Shall:** Every editor window shall have its own status bar with cursor, grid, snap, scale and zoom information and the related quick commands.
**Details:**
- Items: cursor position (X/Y, or RX/RY in grid units depending on coordinate system); object snap; snap to grid; quick snap (2D only); viewing angle (3D only); grid size and visibility toggle; page report type (logic or graphic) with current data-entry language when text is being entered; page scale; zoom (window / entire page).
- These items are commands as well as indicators, so they are not in the ribbon.
- Example reading: cursor at RX 42.00 RY 30.00 in grid units, grid C 4.00 mm, logic page at scale 1:1.
**Acceptance:** Move the cursor in a page editor: coordinates update; toggle the grid via the status bar: grid appears/disappears.

### UI-014 Backstage view `[core]`
**Shall:** Seized Schematic shall provide a backstage view (File tab) containing project-level and application-level commands.
**Details:**
- Left: command area (management and transfer commands for projects). Right: display area, usually split into a context-dependent command list (middle) and the dialog elements for the chosen command.
- Editing inside projects (pages, layout spaces, project data) is never done here; it takes place in the main window, navigators and editors.
- Keyboard: Alt+D opens the backstage and overlays access letters on the command area; Shift+Tab jumps from the first control in the display area to the middle command list, and from there to the command area; Up/Down move to previous/next command, Enter or Space activates it (works in both lists).
- Project menus include recent projects and pinned projects (see user interface settings for the list length).
**Acceptance:** Press Alt+D: access letters appear; Up/Down + Enter selects a command.

### UI-015 Dialog categories, dockable windows and tab groups `[core]`
**Shall:** Seized Schematic shall support dockable windows (navigators, message and layer management, graphical preview, open pages, forms, editors) that can float or dock inside the main window or to each other.
**Details:**
- Docking targets: top, left, bottom, right of the main window, or relative to another dockable element; docking as a tab joins a tab group which forms a visual unit.
- While a floating window is dragged, docking aids appear: one for joining a tab group laterally or as a tab, and four for docking to the left, right, top or bottom edge of a tab group or of the main window. The target position under the pointer is highlighted in blue.
- Message/notification windows (info, error, confirmation) are fixed size.
- Navigators are specialised views of project data (e.g. device navigator, terminal strip navigator) of one or more open projects (see navigators).
- Preview dialogs: dialogs showing image previews (graphical preview, symbol selection, parts overview). Ctrl+double-click on a preview opens an enlarged, freely resizable preview window.
- Write-protected dialogs: content editable only with the proper access rights. A whole dialog or single elements may be read-only because their data source is. Attempts to edit are refused with a message about missing rights.
- Dialog splitter: the border between selection and data areas can be dragged horizontally or vertically (pointer changes shape). Position is stored in dialog memory; resizing the dialog scales the splitter proportionally; internal minimum sizes limit travel. Hint: size the dialog first, then move the splitter.
**Acceptance:** Drag the page navigator over the right docking aid of another window: it docks right of that window.

### UI-016 Undocked editors as main working window `[core]`
**Shall:** An undocked editor shall be designatable as the "main working window" so that new pages open into it.
**Details:**
- Designation via the editor title-bar pop-up menu item "Main working window"; the designated editor gets a blue frame.
- By default a page or layout space opens in the active docked editor of the main window or in the active undocked editor. When a main working window is designated, pages and layout spaces open there via the pop-up item "Open in new window". If it is empty, double-click opening fills it.
**Acceptance:** Designate editor B as main window; open page via "Open in new window": it appears in B.

### UI-017 Docking and undocking procedures, flyouts, tab groups `[core]`
**Shall:** The user shall be able to dock, undock, group and flyout windows with mouse or menu.
**Details:**
- Undock: drag the title of a docked dialog while holding Ctrl to suppress docking and release when the frame shows as thick; or pop-up on title bar/tab > Undock. The window becomes an independent desktop window.
- Dock: drag a floating window into the main window to a docking aid; or pop-up on the title bar > Dock.
- Group several floating windows: drag one onto another to make it an extra tab. Ctrl+F7 cycles among stacked tabs of a window.
- Dock as tab: pop-up "Dock as tab" (or drop in the centre of the cross-shaped aid) turns an editor or dialog into a tab; repeating the item makes it independent again. Ctrl+F6 cycles through the tabs of a tab group. Pop-up items "New tab group > Horizontal / Vertical" split tabs into separate groups.
- Flyout: windows can be pinned to the right, top or bottom margin. A pinned window is hidden and represented by a tab at the margin; hovering shows it, leaving hides it. Pin button in the title bar > Flyout; unpin button or the Flyout item again restores docking.
- Persistence: the last arrangement (docked/undocked, size, position) is stored on exit; to keep it across workspace switches it must be saved in a workspace. Task-bar thumbnails for each undocked editor allow bringing it to front.
- Closing the page in an undocked window, or re-docking the editor, leaves an empty window to preserve position and size (useful for a second screen); the user may close it. It can be refilled by drag and drop of a page/layout space or by designating it main working window and using "Open in new window".
**Acceptance:** Undock the device navigator, save the workspace, switch workspace and back: position restored.

### UI-018 Navigators: concept, tree/list views and filtering `[core]`
**Shall:** Seized Schematic shall provide navigators that show filtered subsets of project data in a tree view and a list view.
**Details:**
- Each navigator has a Tree tab (hierarchical) and a List tab (alphanumeric rows). Both are filterable (see filters) and configurable (see list/tree configuration). The property overview, parts management and part selection behave like navigators in having tree and list views and a dialog memory.
- Navigators show only subsets: the device navigator shows all functions except those of representation types "external" and "graphic" (which are not project content and not reported); the cable navigator only cables and shields; the terminal strip navigator only terminal strips and terminals. A filter criterion that cannot occur in a given navigator (e.g. representation type "external") cannot be used there.
- Sorting ignores leading zeros of counters, so pages and functions are not sorted purely alphanumerically. Example order of strips: X001311, X1312, X01313, X1511, X1611 (a plain text sort would give X001311, X01313, X1312, X1511, X1611).
- Without structure identifiers, devices that have a device tag but no structure identifiers go into a "Without structure identifier" level; devices lacking a device tag go into "Without DT".
**Acceptance:** Project with strips X001311, X1312, X01313: terminal strip navigator orders them as in the example.

### UI-019 Navigators: multi-project display, selection, editing scope `[core]`
**Shall:** Navigators shall handle several open projects, hierarchical selection and edit only what they display.
**Details:**
- With more than one project open, the first tree level is the project (with a project icon) and the project name also appears in the navigator title; list views always include a project-name column when zero or several projects are open.
- The "current project" is derived from the selection in the page navigator, independent of which window has focus; the project name updates immediately, the page name only when another page is opened.
- Selecting a tree node selects everything beneath it, limited by what that navigator displays (selecting a project in the page navigator selects pages and their devices; in the terminal strip navigator only strips and terminals). An active filter restricts the selection too, even at project level.
- Editing: only displayed/selectable data is editable in a navigator (page navigator: pages and functions on them; device navigator: all functions; terminal strip navigator: strips and terminals but not cables or plugs; cable navigator: cables and shields only; analogous elsewhere). If the selection does not suit the action, a message is shown. An active filter also limits what the editing dialog affects.
- Write-protected projects appear with a grey text background in trees and lists.
- Project-wide checkbox "Apply to entire project" in dialogs such as numbering: when checked, the action extends to all devices of the project (in specialised data navigators all devices rather than the displayed functions; in the page navigator also unplaced functions) and ignores any filter; when unchecked, only the selection (e.g. placed devices of the selected page, or the selected strips, or the filtered strips of a chosen location) is processed.
- "Go to (graphic)": pop-up command navigating from the selected object to its placement in the schematic; with Shift held it opens a new graphical editor window. Available in every navigator that can open a page (including search results, message management, table editing). The connections navigator also offers go-to for source and target.
- After check runs, faulty functions show a marker in navigators. The "Selection" checkbox in message management restricts the message list to the selected function; used from the page navigator it restricts to messages of objects on the selected pages; used from the graphical editor it restricts to messages of the selected component, connection definition points and interruption points.
**Acceptance:** Select a project node with a location filter on and run numbering with "Apply to entire project" on: filter ignored.

### UI-020 Navigator icon vocabulary `[core]`
**Shall:** Navigator trees shall use a consistent icon set with tooltips.
**Details:**
- Icons exist for: project level (only with several projects open); structure levels (functional assignment, function designation, installation site, location designation, higher-level function number, user-defined structure); prefix; prefix/identifier; counter; subcounter; device; function by representation type (multi-line, overview, pair cross-reference, single-line, P&I diagram, 3D mounting layout, functional, fluid-power function overview); function template; part placement; part; assembly part; device box / PLC box; shield; cable definition; plug definition; terminal strip definition; distributed terminal; insulated wire termination.
- Overlay/combination icons: placed main function, unplaced main function, unplaced function/object, function overlapping a function template, safety function, function or segment with device protection, with change protection, faulty function/object (after a project check when data are inconsistent or incomplete).
- Combined icons produce one tooltip per component icon. Specific navigators document additional icons.
**Acceptance:** A placed multi-line main function shows both representation and main-function icons with two tooltips.

### UI-021 Property overview `[core]`
**Shall:** Seized Schematic shall provide a dockable property overview to edit properties of one or many selected objects.
**Details:**
- Works on texts, graphical elements, functions/components, segments. Properties are grouped by source object because identical names occur across object kinds.
- Common formatting of several graphical elements at once (line thickness, colour, line type, etc.). Non-function-specific block editing edits properties common to different components.
- Toolbar: tree view / list view; all properties; filled properties only; properties from scheme. With "from scheme" active a drop-down selects the property-configuration scheme and "[...]" opens the configure-properties dialog. Tree/list switch is available when any of the three filter buttons is on; in tree view the selected source objects form hierarchy levels.
- Find field: filters both property names and values; clear button restores the view.
- Property/Value table: editable values depend on the selected scheme. Cells whose value deviates from the part's specification, logic model or segment template (part-reference properties, connection point logic, pre-planning properties) have a yellow background. An info area under the table shows e.g. property id, designation and description.
- If more than 100 objects are selected, only a subset is loaded and a hint plus a "Load all objects" button is shown; loading may take time.
- Global editing of distributed functions is not possible while the "Properties (global)" mode is active.
- A shipped "Default" scheme covers all important objects.
- Pop-up menu per cell as defined in the pop-up requirements.
**Acceptance:** Select 150 objects: hint appears, "Load all objects" loads all.

### UI-022 Drag and drop `[core]`
**Shall:** Seized Schematic shall support drag and drop between the operating system, other applications, navigators and editors with the reactions below.
**Details:**
- Cursor feedback: three cursors (not allowed, can insert, can assign). The status bar explains the action that will be performed (move pages, place function, insert external file, ...). Some drops can also open a dropped file directly.
- OS file manager into the page navigator: editable project opens; page macro is inserted; CAD (DXF/DWG) file imported; form, plot frame, symbol library, outline open in their editors/selection; other external files are inserted according to type.
- OS file manager into the graphical editor: macro inserted; DXF/DWG inserted; external document inserts a hyperlink to it; image inserted.
- From a spreadsheet application: cells go into a table; selected text goes into a table or input field.
- Page navigator tree to OS file manager: with Shift held, creates a page macro from the dragged pages.
- Within page navigator tree/list: moves pages; with Ctrl copies.
- Within the layout-space navigator tree of a macro project: reorders the hierarchy (e.g. re-parent an enclosure door).
- Navigator to graphical editor: any function may be placed repeatedly, regardless of placed/unplaced status or original representation; the created representation type follows the target page type. After release the function hangs on the cursor and a click commits. Multi-selection places the selected functions one after another. Source navigators and reaction: symbol selection inserts; device, PLC, cable, plug, terminal strip, connection, interruption point navigators place or assign; bill-of-materials navigator inserts with part data; device list inserts with part data or assigns (3D: placed); potential, 2D panel layout, pre-planning, topology, piping, 3D mounting layout navigators place; part master data navigator inserts with part data or assigns; comments navigator places unplaced comments.
- Special rules: with multi-selection in a tree, the selection survives only if the drag begins on the last-selected function (clicking another selected function resets selection). Dragging a device tag offers all of its functions successively; N pages through functions, Tab pages through symbol variants. In list views, rows must be selected first and dragged from inside the blue selection frame.
- Assign instead of place: hold Ctrl+Shift during the drag, release the mouse (function description hangs on the cursor), release keys, then click a suitable component to transfer function data to it. A function cannot be assigned directly by drop without these steps.
- Navigator to navigator: part master data to device list inserts; part master data to device navigator inserts; cable/plug navigator to plug navigator inserts; project-option items move within the project options navigator; pre-planning navigator to page navigator inserts.
- Navigator to a device's property dialog: with Ctrl+Shift a part (from part master data navigator or device list) can be added to the main function of a placed device; if the device already has parts, a prompt asks whether to extend or replace.
**Acceptance:** Drag a page with Shift to the file manager: a page macro file is created; with Ctrl inside the navigator: page copied.

### UI-023 Filters: schemes, project-specific storage and quick input `[core]`
**Shall:** Seized Schematic shall provide reusable filters for lists and trees, with optional project-specific storage and a quick-input field.
**Details:**
- A filter is a set of criteria saved as a scheme; saved filters are chosen from a drop-down and applied immediately.
- Filter schemes and display-configuration schemes in navigators are user-specific by default but can be saved project-specifically so they travel with the project (not for part-oriented dialogs like parts management). If both kinds exist, the drop-down shows two headings, "User-specific" and "Project-specific"; with several projects open, this split is not shown and project-specific schemes are unavailable. Deleting works for project-specific schemes entirely; the last user-specific scheme cannot be deleted. Project compression removes all project-specific filter schemes.
- Quick input: for any criterion marked "Quick input" in the filter dialog, the dialog shows below the filter selector a field per such criterion (with the property and operator). Typing a value + Enter re-filters and writes the value back into the filter scheme's criterion. "[...]" in the field opens a value picker. Several values separated by semicolons mean OR. If no criterion has quick input, no field is shown.
- Combine: criteria with the same short text or number in the Combine column share one quick-input row (only the first criterion's property is displayed; the entered value is applied to all). Numbers also order rows: smaller number appears higher.
- Examples: location designation = A1 with quick input; changing to A2 in the navigator updates the filter dialog's value. Two OR-linked criteria (location designation of pages, location designation of functions on pages) combined via the same Combine value yield a single field applied to both.
**Acceptance:** Combined quick input: entering A2 once filters pages with A2 as well as pages with functions at A2.

### UI-024 Filter dialogs: criteria, operators, values `[core]`
**Shall:** The filter dialog shall build filters from rows of criterion, operator, value and flags, with helper dialogs for picking criteria and values.
**Details:**
- Opened by "[...]" beside a filter drop-down (or the filter field), or from the insert center customisation for a page type (no scheme selector there). The scheme toolbar is available except in the insert center.
- Table columns: Active (checkbox), Negated (checkbox), Criterion, Operator, Value, Language, Quick input, Combine. Rows are AND-combined by default; a row of type "OR" starts an OR alternative. A bracket row "(...)" groups all following criteria to control precedence; deep nesting can yield wrong results through unbalanced brackets, order otherwise irrelevant.
- Filtering is field based: it checks whether the entire field content matches the text.
- Operators compare property to value; text-type fields compare text only, so numeric operators on text boxes (e.g. voltage) are unreliable.
- Value: wildcards `*` and `?`; several values in one cell separated by semicolons = OR. In directory-valued fields `*` also includes subdirectories.
- Language: default "All languages" (searches all); a specific language restricts to it.
- Quick input / Combine: only for dialogs with tree and list views; Combine shows a warning if the properties cannot be combined.
- Example "unplaced functions": main function = (empty/true value) AND placement = (empty).
- Criteria selection dialog: a Find field narrowing the tree (clear button restores), a tree of criteria showing only those meaningful for the calling context (navigator, reports, defined working sections ...), and the "(...)" entry for brackets. Example: main function AND ( function definition = terminal strip definition OR function definition = plug definition for male pins ).
- Value selection dialog: lists the values existing in the project for the chosen criterion (e.g. structure identifier values); wildcards and semicolons as above.
**Acceptance:** Build the bracket example: only terminal strip and plug main functions are listed.

### UI-025 Ribbon actions catalogue `[core]`
**Shall:** Seized Schematic shall let user-defined ribbon commands run parameterised "actions".
**Details:**
- Actions are chosen under the "Actions" command category and configured through a command line with replaceable `?` placeholders.
- Action set: define setting (set a user/station/company setting to a value); import settings (property arrangement, dialog memory, tree and list configurations); run external program; export manufacturing data / output labelling; set format of graphical elements (apply formatting to selected elements; if nothing selected the cursor lets the user pick an area); export functions, pages, connections (properties of the current project for external editing); insert device (predefined device without dialog); insert macro (specific variant without dialog; message if variant missing); export terminal-strip manufacturing data for automatic assembly equipment `[later]`; manage project (project management actions such as reorganise); set project property; define project setting; set component property; set component format (formatting of all property texts of components, with area picking); set page property; insert symbol (if `?` placeholders are not replaced with sensible values, the symbol selection dialog opens); insert symbol with function definition; set text format; set graphical format of connection and potential definition points (with area picking).
**Acceptance:** A custom command "insert symbol" with concrete library and symbol values places that symbol on the cursor on click.

### UI-026 Cloud service tab `[later]`
**Shall:** Seized Schematic shall optionally show a ribbon tab for online services the signed-in organisation can use.
**Details:**
- Content depends on the organisation. Buttons open services either in an embedded browser window or in the system browser. Some services (a cloud dashboard) appear at the right of the title bar and open as an extra window, with the tab's groups and commands synchronised to it.
- The tab is generated dynamically, is not user-customisable, and its commands cannot go into the quick access toolbar.
**Acceptance:** Sign in with an organisation having two services: two buttons appear.

### UI-027 Keyboard operation of the interface `[core]`
**Shall:** The entire interface shall be operable by keyboard.
**Details:**
- Alt displays access characters for ribbon tabs and quick access buttons.
- Dialogs: Tab moves between controls; Ctrl+Tab / Ctrl+Shift+Tab switch tabs right/left; Space toggles checkboxes and opens menus (then arrows + Enter); Alt+Down opens a drop-down, arrows select, Enter accepts.
- Trees and lists: select the top level and press numeric-keypad `*` (or the Fn alternative on laptops) to expand all; keypad `/` collapses all; Ctrl+Tab switches tree/list; arrows move.
- Tables: arrows move between cells, F2 starts editing, Enter commits and moves down one cell.
- Ctrl+F12 cycles between dockable dialogs (page navigator, message management, an editor).
**Acceptance:** Without the mouse, expand a navigator tree, switch to list, edit a cell and commit.

### UI-028 Customize dialog: quick access and ribbon tabs `[core]`
**Shall:** A Customize dialog shall edit the quick access toolbar and the ribbon.
**Details:**
- Opened from the quick-access drop-down ("Further commands") or via pop-up "Customize ribbon" on the ribbon.
- Changes become persistent in a workspace only after saving the interface configuration as a new or the current workspace.
- Ribbon tab elements: "Select commands" category drop-down plus command list and an "assign" button (assign only into a user-defined command group); "Customize ribbon" category selector; "Main tabs" tree (tabs > groups > commands) with a visibility checkbox per tab; New tab (creates a user-defined tab below the selected one, together with a user-defined group); New command group; Edit (rename tabs, groups and commands in user groups; commands in standard tabs cannot be renamed); Delete (pop-up only; only for user-defined groups and tabs); up/down order buttons; Reset all customisations; "Shortcut keys: Customize" button.
- Commands display their label; identical labels are told apart by tooltip, which shows the category (also for commands not in the ribbon by default).
- Procedures: new group appears as "New command group (user-defined)", shown with the suffix "(User-defined)"; commands go only into user-defined groups; actions are added after choosing the "Actions" category and filling the Edit dialog. Reset requires confirmation.
- Export ribbon: pop-up "Export ribbon" writes the complete ribbon as an XML file. Import ribbon: pop-up "Import ribbon" selects an XML file, then the Customize dialog shows its contents as a tree from which single commands, groups or tabs are chosen and assigned (single commands only into user-defined groups). A bulk-import action replaces all existing customisation. Ribbons exported by a newer version cannot be imported; from an older version only user-defined tabs are imported.
**Acceptance:** Create a user group, add the "Run external program" action with a command line; restart: command present; export, reset, import: restored.

### UI-029 Edit dialog for ribbon elements `[core]`
**Shall:** An Edit dialog shall set name, image and behaviour of a custom ribbon element.
**Details:**
- Opened when assigning an action or via Edit on a tab, group, or user-group command.
- Fields: Image (only for actions/commands; may import own SVG files: recommended 64x64 px, must contain real vector data, embedded bitmaps are not rendered, files should be small; for converted files remove embedded bitmaps); Displayed name (single-language, no multilingual input; may be empty for an action or command only if an image is assigned); Command line (actions only; shows an example; `?` marks replaceable placeholders, e.g. a symbol insert with library name, symbol id, variant id); Tooltip (header text; actions only); Description (second tooltip line; actions only).
- If no image chosen, a standard image is used.
**Acceptance:** Leave name empty and no image: OK is refused; with an image it is accepted.

### UI-030 Customizable keyboard shortcuts `[core]`
**Shall:** Users shall be able to assign and remove keyboard shortcuts for commands.
**Details:**
- Dialog fields: Tabs (ribbon tab selector; choose "Home" to reach default quick-access commands; "All commands" also lists backstage commands such as print or back up), Commands, Current keys (a command can have several), Description, New shortcut key (press the combination to record it; if already used, the name of the command holding it is shown), Assign, Remove, Reset all (confirmation; restores default).
- Shortcuts are part of user settings and can be exchanged via user-settings export/import.
- The table commands "Adjust column width" and "Column width automatic" can also get shortcuts (visible under "All commands"), usable in dialogs that stay open while editing (message management, table editing, navigator lists).
**Acceptance:** Assign Ctrl+Alt+N to a command already using it: the conflicting command's name is shown before assignment.

### UI-031 Table interaction: sorting, column widths, rows, font size `[core]`
**Shall:** Tables shall support sorting, column sizing, row height/bold, frozen panes and font scaling with persistence.
**Details:**
- Tables in dialogs like structure-identifier management, component property configuration, terminal strip/plug editing allow manual change of column order and display; confirming records header positions and re-opening focuses the last edited cell (or first/last cell to edit if the order changed).
- Sort: double-click a header: ascending (arrow indicator) > descending > original order on the third double-click. Applies to message management, layer management, table editing and similar.
- Column width: double-click the right separator of a header to fit header and content (turns off automatic width if it was on); pop-up "Adjust column width" for all columns; "Column width automatic" (toggle with check mark) fits the table to the available area and follows dialog resizing; switching it off restores the last saved widths. Drag a separator with several columns selected to resize them together.
- Row height: pop-up "Customize row" opens a dialog with row height and Bold; available in tables such as the first tab of property dialogs and the parts management Properties tab. In terminal-strip, plug and multilingual-input dialogs the height applies to all rows (no bold); in the dictionary dialog the height is fixed at three lines.
- Font size: Ctrl + mouse wheel inside the table scales; pop-up "Font size 100%" (only shown when changed) resets.
- Row height, bold and widths are stored in dialog memory and exchangeable with user settings.
**Acceptance:** Double-click a header three times: asc, desc, original; Ctrl+wheel then "Font size 100%" resets.

### UI-032 Pop-up menu items for tables and fields `[core]`
**Shall:** Tables and input fields shall present context menus whose items depend on field type and selection/edit state.
**Details:**
- Table display: Freeze panes (fix rows above / columns left of the selection; the rest scrolls), Unfreeze panes, Adjust column width, Column width automatic, Font size 100%, Customize row, Expand all / Collapse all (only when a column contains trees), Configure (property dialogs only; opens configure properties), Configure representation (dialogs having table, tree or list).
- Value editing (also standard cut, copy, paste, delete): Paste properties/values (property tables; pastes properties copied from another object, updating the value if the property exists, else adding it to the table); Special characters (picker inserting at the caret); Line break; Multi-line input (dialog; Ctrl+Enter forces a break); Update selection list (fields with a stored selection list: adds missing entries and removes unused ones; entered values of some properties are kept in a list for reuse by objects of the same type).
- Multilingual texts: Translate (opens a dialog of dictionary hits, or a new-translation dialog if none), Remove translations (text becomes language-neutral), Mark text as "excluded from translation" (excluded from translation and missing-word output), Remove marking, Multilingual input dialog.
**Acceptance:** Freeze panes at row 3: scroll, rows 1-2 stay.

### UI-033 Workspaces `[core]`
**Shall:** Seized Schematic shall save, select, edit, import and export workspaces as named schemes.
**Details:**
- Definition of a workspace is in the Data model section. Switching to a workspace applies docking/positions, opens required dialogs and closes unneeded ones (e.g. one click switches to PLC editing).
- Predefined workspaces exist and can serve as templates; workspaces from versions older than the supported baseline are unusable.
- Create: Workspace button (top right of the ribbon) > "Edit workspace" > in the workspace dialog press New > name and description > OK > OK. The current layout is saved under the name.
- Select: the Workspace button lists workspaces; the current one has a check mark.
- Edit/save: the Save control in the workspace dialog stores the current layout into the selected workspace. "Edit" lets the user pick another workspace as a template that overwrites the current one; the description can be adjusted.
- Same dialog is reachable at File > Settings > User > Display > Workspace; it uses the scheme toolbar (create, copy, delete, import, export).
**Acceptance:** Arrange windows, save as "PLC"; change layout; select "PLC": layout restored.

### UI-034 Configuring list and tree representations `[core]`
**Shall:** Users shall configure the columns of list views and the displayed information of tree nodes, stored as schemes.
**Details:**
- List views (navigators, symbol selection, synchronisation data tables ...): pop-up "Configure representation" opens a dialog with Scheme selector and a Configuration list of the displayed properties. New adds properties via a property selection dialog (multi-select; appended at end), arrows reorder, pop-up "Select all". Some properties are mandatory and cannot be deleted (project name column when several or no project is open).
- Column widths are saved automatically when the navigator closes or Configure representation is invoked, restored when the scheme is reselected, and stored per user in dialog memory, so exchanged schemes keep each user's widths.
- Tree views (most navigators, parts dialogs): the configuration table has one row per displayable object type (project, page, device, function, structure identifier ...) with columns Object and Block format. "[...]" in Block format opens a Format dialog (same mechanism as block-property definition) to add format elements (properties, separators), order them and edit their format; cell shows a preview of the result. Some properties are always shown (project name in navigator trees).
- Typical uses: hide the page description in the page navigator; show function text or technical characteristics at device/function nodes; show pre-planning segment names; show part descriptions after part numbers; macro type and representation type in the macro navigator; page description after page macros; extra info in device-tag selection dialog; part designation, ERP/PDM numbers, type number in parts trees including accessory lists and drilling patterns.
**Acceptance:** Add the "Function text" property to the device navigator tree format: nodes show it.

### UI-035 Property configurations and the "Configure properties" dialogs `[core]`
**Shall:** Seized Schematic shall let users define which properties are shown, and in what order, for object property tables and compare/overview displays, using schemes.
**Details:**
- Where properties of an object are listed as a table (project, page, device ...), the category drop-down offers "User-defined"; its "Configure" opens the dialog; New scheme, edit properties (add/remove, reorder with arrows), Save or Export (to share). User-defined property schemes are project-dependent and saved with the project.
- Configure properties (simple form, from property tables): scheme selector with toolbar, list of properties with New and arrows, "Select all". In parts management (Properties tab for record types like accessory list, drilling pattern) additional Scheme and Description fields exist.
- Scheme-of-configurations form (property overview, compare parts, parts management Overview/Properties tab, insert-center columns, synchronisation compare): a table of configurations with columns Assignment (object kind), Name, Filter; New/Edit buttons. Different applications use their own schemes, except that the schemes made on the parts-management Properties tab are shared with the compare-parts dialog. The "Configure representation" variant is used for the insert center information area.
- Configuration edit dialog: Assignment (object kind, limited by call context, e.g. only "Part" in parts management), Name, Filter (set via a filter dialog, so the configuration applies only to e.g. a given product group or function definition), Properties (list depending on assignment).
**Acceptance:** Create a configuration assigned to "Function" filtered to one function definition: only matching objects show it in the property overview.

### UI-036 Search property scope configuration `[ext]`
**Shall:** Part-oriented dialogs shall let users define in which properties a search term is looked up.
**Details:**
- Opened with "[...]" next to the Find field in parts management, part selection, and part master data navigator.
- Scheme selector with toolbar; Configuration list of properties searched (New to add, arrows reorder, Select all).
- An empty scheme (no properties) or a scheme with all properties makes the search run across all properties.
**Acceptance:** Scheme with only "type number": a term in the description is not found.

### UI-037 Navigator tree structure settings `[core]`
**Shall:** Project settings shall define node structure and ordering of the navigator trees for devices and pages.
**Details:**
- Location: File > Settings > Projects > project > Display > tree structure (navigators) / (pages). They do not affect list views, which keep logical order, and are ignored during project settings import/export.
- Tree structure list: the structure identifiers and properties used as nodes; buttons above show/hide further ones and reorder.
- "Also show descriptive identifiers": off shows only identifying structure parts.
- "Detached representation of substructures": substructures of an identifier appear as separate nodes (identifier "New.2" yields level "New" with sublevel "2"; off yields one level "New.2").
- Pages dialog only: "Also use representation sequence for page outputs": when on, the page tree order is also used for scrolling pages in the graphical editor, printing, PDF export, DXF/DWG export, and the next/previous page properties; when off, the logical list-view order governs them (default behaviour).
**Acceptance:** Enable the page option, export PDF: page order equals the tree order.

### UI-038 Path variables `[core]`
**Shall:** File and directory fields shall accept path variables, with a picker dialog.
**Details:**
- Fields with a browse "[...]" button offer pop-up "Insert path variable"; the dialog tabs list available variables with current values; the offered variables depend on the field.
- Program variables: binary directory with program libraries; configuration directory; company, station and user configuration directories; top-level program directory; master data root; local date as YYYYMMDD; local time as HHMMSS; the master-data directories defined in user settings (documents ... XML); OS temporary directory.
- Project variables (tab only where meaningful): project document directory; project image directory; project directory; project name without path and extension; project path; any project property by its identifier.
- Environment variables tab: every OS environment variable as a variable of the form ENVVAR plus name.
- Uses: date/time variables allow automated output into per-day directories; project-property and environment variables allow custom variables, which an API may set and delete at run time.
**Acceptance:** Output path "date variable\\report.pdf" resolves to the current day's folder name.

### UI-039 Colour selection dialog `[core]`
**Shall:** A colour picker shall select colours from the CAD colour index palette.
**Details:**
- Called from the 2D graphical settings (colour group) and from property dialogs' Display/Format tabs.
- Palettes: reduced selection of 32 colours, expandable to the full 256-colour index. Tooltip shows the internal colour number and RGB.
- Buttons: "From symbol" (symbols use the colours defined in the symbol); "From layer" (for functions, components, graphical elements, texts: colour number follows the layer; changing the layer colour recolours the object); expand/reduce; background-dependent group (32 colours whose RGB depends on the screen background colour scheme: colour 0 is black on white, but the same number is green on a black scheme); special entries: background colour, inverse of background, watermark colour (computed from the OS).
- Extended: 256-colour palette independent of background, except indexes used for cross-references, macro boxes and structure boxes (three indices) that depend on the background to remain visible; 6 grays; 10 basic colours (channels fully on or off).
**Acceptance:** Switch scheme from White to Black: a rectangle with colour 0 changes colour as described.

### UI-040 Graphical preview `[core]`
**Shall:** A preview window shall display graphics for whatever is selected in related dialogs.
**Details:**
- Opened from Home > graphical preview. Shows pages as in the editor (all content, even outside the plot frame; plot frame and page size honoured), symbols, images, macros, forms, plot frames, parts' images.
- Source mapping: selected page(s) in the page navigator (several are tiled); function selected in a device-data navigator (shows its page and highlights its position); message selected in message management (page with the faulty function highlighted); device list entry (symbol or macro of the part, also after adding a part); part selected in device selection (part image); macro file in PLC schematic generation (the variants); selected plot frame / form / part in their selection dialogs; part with device-selection data on its function-templates tab, previewing the device; sections in the project-options navigator (several tiled).
- Tile minimum width (pixel) setting from the user interface settings applies to preview tiles in symbol selection and page navigator preview.
**Acceptance:** Select a message: preview shows its page with the function highlighted.

### UI-041 Schemes: concept, toolbar and procedures `[core]`
**Shall:** Schemes shall be creatable, savable, copyable, deletable, importable and exportable through a common toolbar.
**Details:**
- Shipped schemes (installed in a company-named scheme directory) cannot be edited; users create their own.
- Toolbar buttons next to the Scheme field: Edit (edit selected), New, Save, Copy, Delete, Export (one scheme), Import (one or several).
- New: dialog with Name, Description and (project open, navigator schemes only) "Save project-specifically"; then change settings and OK. Copy: dialog titled with the scheme name, Name, Description, same project-specific option.
- Export/import file names suggested as "Action.Scheme name.xml".
- Old-version schemes: exported in the old version (a whole settings section via the export in the settings tree toolbar, or single scheme via its toolbar), then imported in the new version for conversion.
**Acceptance:** Copy "Default", save project-specifically, open in another user's copy of the project: scheme available.

### UI-042 Settings dialog and settings search `[core]`
**Shall:** A central Settings dialog (File > Settings) shall edit all settings of all four layers.
**Details:**
- Tree of main categories, sub-categories and leaf pages; selecting a leaf shows its page at right.
- Find field: matching starts at the first typed character, case-insensitive, matches inside words ("space" finds "Workspace"), only in the current dialog language; searches texts, not values; no AND/OR or wildcards; clearing the field restores the tree and original selection; selecting a hit narrows the tree to pages containing it; hits also include texts in follow-up dialogs (a search term located in a nested cable-generation dialog lists the parent page). Pages hidden by licence or rights are not searched.
- Pop-up in tree: Export, Import, Go to default (see settings requirements). Tree toolbar also offers export/import for a whole area.
- Settings are edited with a project open (project layer needs an open project).
**Acceptance:** Search "space": the Workspace page appears.

### UI-043 Reset settings to defaults `[core]`
**Shall:** The user shall reset a single field or a whole settings area to default.
**Details:**
- Field: right-click field/checkbox > "Go to default". Area: select tree node > "Go to default"; includes all subordinate settings.
- For the User node and below, resetting also deletes the hidden property-configuration, dialog-memory and tree/list-configuration data.
**Acceptance:** Change a checkbox, use Go to default: value returns to program default.

### UI-044 Settings export, import and extend `[core]`
**Shall:** Settings areas shall be exportable to and importable from XML files, including extending an existing export file.
**Details:**
- Scope follows tree selection: a node includes all lower areas. Settings of several projects cannot be exported together.
- Suggested export file name: main category+sub-category+area .xml.
- Export dialogs: for User/Company: checkbox for the selected area (includes subordinates), "Other settings areas", Target file, Extend target file; for Project/Workstation: Target file (path variable insert available) and Extend target file only.
- Import dialogs: for User/Company: checkbox of the area to load plus Other settings areas and Source file; for Project/Workstation: only Source file (path variable insert available).
- Other (hidden) user areas: property configuration; dialog memory (size/position/screen resolution/min-max state, table column widths, row heights, bold flag), recommended to equalise screen resolutions across stations; current workspace; tree and list configurations; filters; shortcut keys; insert-center favourites; user-defined property schemes of parts management. Company: insert-center tags. Available choices depend on the selected node.
- Extend: pick an existing file (confirm replace prompt); with "Extend target file" on, selected areas are added; off, the file is overwritten. File name is not changed automatically; rename or use another directory. The extension option requires at least one more area selected.
- Project settings can also pass to new projects through basic projects: Project management > Extras > Create basic project (stores source project with its settings); New project > select basic project.
- Importing settings of project and workstation areas requires an open project for the project layer.
**Acceptance:** Export User>Display>General with dialog memory, then extend with shortcuts; import on another account: both restored.

### UI-045 Rights and exclusive access to settings `[core]`
**Shall:** Access to settings shall be governed by rights management and exclusive-edit locking for project settings.
**Details:**
- An administrator defines permission groups with rights on project settings; users only change areas their groups allow; read-only users can view but not edit locked data; only the administrator can always change settings.
- Locking: no two users can edit project settings at once, even with identical rights; opening a locked settings dialog shows a message. With several projects open by one user, only the project being modified is locked. Settings needing exclusive project access cannot be edited concurrently: a message names the other user who has the project open.
- Settings pages hidden by rights or licence must not appear in the tree.
**Acceptance:** User A edits project settings; user B opening the same page gets a locked message.

### UI-046 Project groups `[core]`
**Shall:** Projects shall be assignable to project groups carrying a colour and extra navigators.
**Details:**
- Group definition (User > Display > Project groups): five groups in total; the first two ("Schematic projects", "Macro projects") are predefined with fixed names; up to three more can be named (names shown after "Project group n:" in assignment). Table columns: Row, Name, Colour (picker), Colour activated (checkbox).
- If colour is activated for a group, projects of that group get a coloured edge in project data navigators and project settings, and a coloured border around their editors.
- Additional navigators: up to ten, table of Row, Type (navigator type), Project group; they are opened/closed under View > Navigators > Open > further navigators, in the given order; useful to see multiple differently filtered views of the same data simultaneously.
- Assignment (Projects > project > Display): drop-down to choose the group for the project; activates colour and extra navigators for it.
**Acceptance:** Define group 3 with red colour, assign: project node shows a red edge.

### UI-047 Display of properties in macro projects `[core]`
**Shall:** A project setting shall control how block properties and cross-references appear in macro projects.
**Details:**
- Table: Row, Name (property group), Display mode (hide; show name; show value). Block-property mode affects graphical editor and navigators.
- Schematic projects have no such setting; values are always shown.
- Legacy equivalents: "show property names" mirrors old behaviour for block properties; "hide" mirrors old behaviour for cross-references.
**Acceptance:** Set block properties to hidden in a macro project: not displayed in editor or navigator.

### UI-048 User interface settings page `[core]`
**Shall:** The user settings page "User interface" shall provide the following options.
**Details:**
- User interface design: Light, Dark, Automatic.
- Write-protected page / layout space colours: scheme for 2D (named by background colour) and two 3D shading background colours (picker). A page/layout space is write-protected by automatic or manual change protection or by read-only project open; the protection state is viewable in a configure-protection dialog on the Edit tab.
- Number of recently used projects (max 25), also applies to the pinned list (max 25). The two lists are managed separately and fill when opened/pinned in the backstage; raising the value does not retroactively fill them.
- Minimum tile width in preview (pixels; tile height at least this, so tiles are near-square; count per row computed from available width).
- Open most recent projects (on: restore at start; off: start without project).
- Open most recent page (only works if the previous option is on).
- Manage graphical editors per project: on = separate graphical/3D editor per project when working in several; off = switching to a page of another project closes the current page.
- Display identifying numbers: shows property numbers before names (in angle brackets) and for fixed values, a number for representation types, message numbers in message dialog titles, and command ids in ribbon tooltips (needed for API customisation). "Behind the name" puts the number after the text. Property numbering uses the internal numbering scheme but the exact identifiers are implementation specific.
- Reactivate suppressed messages: re-enables dialogs hidden through "do not show again".
- Show notification for system messages: popup notice (see status bar).
- Multilingual-field marker group: always show icons; only for editable fields; never.
**Acceptance:** Set recent list to 30: value clamped to 25.

### UI-049 Languages `[core]`
**Shall:** User settings shall select the dialog language and an alternative language.
**Details:**
- Dialog language: any installed UI language; change takes effect after restart.
- Alternative language: used when the project language has no dictionary language.
**Acceptance:** Change dialog language: after restart all UI texts switch.

### UI-050 Displayed units of measure `[core]`
**Shall:** The user shall choose the unit system for displayed lengths and weights.
**Details:**
- Length: mm or inch; change is reflected at once in the status bar. Weight: kg or lb (affects parts management weights, converting stored values).
- Decimal places: 0 to 8, applying to both lengths and weights.
**Acceptance:** Switch to inch with 3 decimals: a 25.4 mm length shows 1.000.

### UI-051 Graphics memory and rendering quality `[ext]`
**Shall:** A workstation setting shall control the graphics quality / memory trade-off.
**Details:**
- Slider "Available graphics performance": Low = 1 sample, Medium = 2, High = 4, Very high = 8 multisampling samples.
- Checkbox "Increase detail of 3D models" (tessellation smoothing of curved surfaces) available only at Very high; tessellation data is built in the background.
- Layout spaces must be reopened for changes to take effect.
**Acceptance:** Set Very high: tessellation checkbox becomes enabled; lower it: checkbox disabled.

### UI-052 Remote access setting `[later]`
**Shall:** A workstation setting shall enable remote control of the application via a client.
**Details:**
- Checkbox "Allow remote access", off by default for security. The application listens on the local computer only unless another interface is set; every call needs a token (ADR-0223).
**Acceptance:** Off by default; a remote call is refused until enabled.

### UI-053 SQL Server database driver selection `[later]`
**Shall:** A workstation setting shall choose the ODBC driver used for SQL Server databases.
**Details:**
- Needed when parts management, project management or the dictionary use SQL databases. Shows the installed driver; drop-down only if several are installed.
**Acceptance:** With two drivers installed, both are listed.

### UI-054 Add-on registration and management `[ext]`
**Shall:** Seized Schematic shall support registering extension add-ons manually and automatically.
**Details:**
- An add-on extends a product with functions or data; shipped add-ons register automatically.
- Manage dialog (File > Extras > Extensions > Interfaces > Add-ons > Manage): table of installed add-ons (vendor and user ones). Toolbar: New (select the add-on's install descriptor file), Delete (only for unregistered, non-vendor add-ons). A "Registered" checkbox per add-on activates it. Ribbon commands of registered add-ons appear in a user-defined command group; menu entries from legacy add-ons appear in a generated Extensions tab that is not editable via customisation.
- Manual: have the add-on and descriptor locally, add via New, tick Registered, confirm.
- Automatic: Company > Management > Add-ons setting "file path for automatic registration" (path variable insert allowed); the server directory is scanned at every start and new or newer add-ons are registered.
**Acceptance:** Put a descriptor in the server folder: after restart the add-on is registered.

### UI-055 Settings layers and storage `[core]`
**Shall:** Seized Schematic shall keep separate project, user, workstation and company settings, each in its own store, editable from one central place.
**Details:**
- Project settings define the properties of a project (graphical representation of electrical functions, default device-tag format, ...) and are grouped by function; they are saved with the project, loaded whenever anyone opens it on any workstation, and start from program-supplied defaults. A single dialog edits all project settings even across modules.
- User settings define the working environment; the program reads the OS user name at start and loads that user's store from any workstation; several users of one workstation each see only their own.
- Workstation settings describe the computer (e.g. file location for system messages); read from OS identity; stored on the workstation; every user of it may change them.
- Company settings give defaults and conventions for all workstations; the company name comes from the OS, falling back to a generic "Basic" company.
- Store naming follows (layer, program version, and where relevant user / station / company name); each store has an access file; stores reside in the shared configuration directory (local or server).
- Module-specific settings dialogs are allowed, but values set there are local and override project-wide values.
**Acceptance:** Two OS users on one machine have independent user settings; the same user on another machine sees the same ones.
