# Check Runs, Message Management, Reports and Manufacturing/Labeling Export

## Overview
This area covers three related ways Seized Schematic turns project data into feedback and deliverables. First, logic checks scan the project for inconsistencies (incomplete definitions, duplicate devices, short circuits, broken cross-references) and collect the findings in a message store that the user browses, filters and navigates. Second, the reporting engine generates documentation (tables of contents, parts lists, terminal diagrams, cable overviews and so on) as ordinary project pages or as blocks embedded in a page, using forms with placeholders, and keeps them current. Third, the manufacturing data export / labeling function writes project data to text, spreadsheet or XML files for labels, signs, wire-fabrication machines and external reports. All three rely on shared services: schemes (filter, sort, page-break, numbering), the page structure with structure identifiers, forms, translation languages and the parts database.

## Concepts and data model

### Check run messages
| Entity / attribute | Description |
|---|---|
| Message number | Six digits. First three = message class, last three = sequence inside the class. Unique project-wide. |
| Message class | Area of the problem: terminals, plugs, cables, PLC/bus, connections, devices, foreign languages, cross-references, interruption points, 2D panel layout, parts data, macro, reports, device boxes, device tag, project comparison, placeholder objects, other, fluid power, project settings, 3D mounting layout, topology, pre-planning, pre-planning depth, subprojects, drilling pattern, wire harness, part master data. |
| Category | error, warning or note. User-assignable per message; stored in the check scheme so it travels with the project. |
| Type of check | no, offline, online/offline, prevent errors, module-specific (see RPT-004). |
| Trade filter | Per-message scheme of trades (electrical engineering, process engineering, fluid power, mechanics, general = not trade-bound, e.g. translation or parts messages). |
| Message record | number, category, page, layout space, device tag, message text (localized at display time), source and target device tags, completed flag, generator (built-in or API-defined), X/Y position (rounded to integers), generating check type (offline/online), connection point designation with plug designation, part number and part variant (legacy). |
| Check scheme | Named set of (message -> category, type of check, trade filter). Stored in the project, exportable/importable as a file; several ready-made schemes ship with the product. |

Invariants: message text is not stored translated; it is rendered in the current dialog language. A message whose source object was deleted stays listed with a "source no longer exists" marker. At most 10,000 offline messages are kept.

### Reports
| Entity | Description |
|---|---|
| Report type | Predefined (not user-creatable) group of related data. Three behaviors: function-related, overview, graphical. |
| Form | Page layout with placeholders filled during reporting; one default form per report type, overridable. |
| Report block | Logically coherent set of report pages (or one embedded report). Unit of update, delete and freeze. One block exists per page-sorting combination. |
| Report page | Project page of a report page type, sorted into the page structure. |
| Embedded report | Report manually placed on an existing page; creates no pages. |
| Report template | Saved settings of a report (type, schemes, form, start page, page sorting, source project, project filter, ...). Exportable as XML. |
| Source project | Project from which data is read; the open project is then the report project. |
| Frozen report page | Report page excluded from updates; its block definition is removed. |

### Manufacturing data export / labeling
| Entity | Description |
|---|---|
| Export / labeling scheme | Bound permanently to one report type. Holds file settings, header/label/footer format elements, label layout, parts settings, filters. Predefined and user-defined schemes exist; also managed in user settings. |
| Format element | Building block of the output: property, separator, line break, page break, page break on device tag change, calculation, action. |
| Output file | One or more pages, each with header, label area (rows of labels, each row with N labels side by side) and footer. |

## Requirements

### RPT-001 Message numbering, classes and categories `[core]`
**Shall:** Seized Schematic shall identify every check message by a six-digit number whose first three digits give the message class and last three the sequence within the class, and shall classify each message as error, warning or note.
**Details:**
- Class list as in the data model; class numbers are stable identifiers used by filters and schemes.
- Each category has its own icon; critical messages are recognizable at a glance even in an unsorted, unfiltered table.
- Category of each message is user-definable and persisted in the check scheme inside the project, so categorization survives project transfer.
- Message text is rendered in the active dialog language at display time; changing the dialog language and reopening shows existing messages in the new language without regeneration or retranslation.
- Every message has a help entry with a fuller description and correction suggestion, reachable from the message row (F1).
**Acceptance:** Change a message's category to note in a scheme, run the check, observe the note icon; switch dialog language, reopen, and see the same message text localized.

### RPT-002 Check scheme and Messages-and-checks settings `[core]`
**Shall:** Seized Schematic shall let the user create, select, edit, save and export/import check schemes that assign category, type of check and trade filter to each message.
**Details:**
- Scheme selector with toolbar (new, copy, delete, rename, import/export of scheme files). Ready-made schemes are delivered with the application.
- Left list: message classes (ID / class). Selecting a class fills the right table with its messages.
- Table columns: number, message text, category (drop-down error/warning/note), type of check (drop-down, see RPT-004; not every type is allowed for every message), filter (opens the trade filter dialog; choose an existing filter scheme or define one, e.g. all trades or electrical engineering only), generated by (built-in or API-defined custom message), licensed (check mark if the check belongs to the available feature set; unlicensed checks are read-only/not configurable).
- Generic table context menu (sort, copy, edit values) applies.
- Reachable from the Run check dialog, from the project setting for message management, and from the parts management (where only the part master data class is shown and only "offline" and "no" are allowed).
- OK persists the changes into the selected scheme.
**UI:** Dialog with scheme combo + toolbar, class list, message table as above.
**Acceptance:** Set one message to "no" in a user scheme, run a check with that scheme, verify the message is never produced; export the scheme and import it into another project.

### RPT-003 Project setting: message management `[core]`
**Shall:** Seized Schematic shall provide a project setting page that selects the default check scheme and bounds the number of stored offline messages.
**Details:**
- Field "check-related settings": scheme drop-down plus button opening the Messages-and-checks dialog.
- Field "max. number of check run messages": integer 1..10,000 (hard internal cap 10,000). Empty or out of range blocks closing the page with OK and shows a prompt.
- The limit also determines whether selection synchronization works (see RPT-011).
**Acceptance:** Enter 0 or leave empty and confirm that OK is refused with a prompt; enter 500 and confirm no more than 500 offline messages are stored after a check.

### RPT-004 Types of check `[core]`
**Shall:** Seized Schematic shall support five types of check per message: no, offline, online/offline, prevent errors, and module-specific.
**Details:**
- No: check not performed, no message.
- Offline: messages are written to the store only at the end of an explicit project check. If connection-related checks are active in the scheme, connections are brought up to date automatically before the offline run (for single pages and for whole project).
- Online/offline: message is written immediately when the condition arises (the message dialog does not have to be open); the same check also runs offline. Resolved messages are never removed automatically; they disappear only on the next offline check run. For overview the user can mark messages completed and filter on that.
- Prevent errors: an edit that violates the criterion is rolled back after the data are applied; the user is told the check text plus page, device tag and position of the offending item.
- Module-specific: checks executed by other functional modules (automatic cable selection, PLC address assignment, ...) and reported into the same store. Their type is preset and cannot be changed to another active type; the scheme listing shows them as module-specific, and selecting "no" disables such a check.
- Allowed types depend on the individual message; parts-management checks allow only offline and no.
**Acceptance:** With a message set to "prevent errors", perform a violating edit and confirm it is reverted with a text naming page, device tag and position.

### RPT-005 Run check dialog and offline project check `[core]`
**Shall:** Seized Schematic shall run an offline check over the whole project, any subset of the page structure, or selected pages, using a chosen scheme, and replace earlier results with the new ones.
**Details:**
- Scope is taken from the selection in the page navigator (project, structure nodes, pages) or from the open page in the graphical editor.
- Dialog fields: scheme drop-down with button to the scheme editor; check box "apply to entire project" (disabled and forced on when the project node itself is selected; also offered when the dialog is opened via a "repeat check run" command from the graphic editor); check box "check only completed messages".
- Full-project offline run additionally checks: unplaced functions, interruption points, devices, part references, pre-planning objects.
- Scope examples: selecting a location-designation node checks all its pages; selecting a function-designation node checks every location designation beneath it; selecting a page checks only that page. Result count scales with scope.
- On start, results of the previous check run are removed from the store (except behavior of "check only completed", RPT-009).
- If checks could not be executed, entries are added to the system message log and the user is notified.
- Only offline types run in a project check; projects cannot be checked "online" through this dialog.
- Result store limited per RPT-003.
**UI:** Dialog "Run check" as described. Command is under the review group of the tools tab.
**Acceptance:** Select one page, run with a scheme, verify only that page's messages appear; tick "apply to entire project" and verify more are found.

### RPT-006 Online checking `[core]`
**Shall:** Seized Schematic shall evaluate messages whose type is online/offline (or prevent errors) while the user edits, writing findings to the store immediately.
**Details:**
- Applies to edits such as copying or moving devices or changing device properties in a schematic page.
- New messages appear in the message dialog at once if it is open and are persisted in the store regardless.
- Needs a scheme with the relevant checks set to online before editing.
**Acceptance:** Copy a device to create a duplicate tag with an online check enabled and see the message appear without starting a check run.

### RPT-007 Message management dialog `[core]`
**Shall:** Seized Schematic shall provide a dialog listing the messages of the currently selected project in a configurable table.
**Details:**
- Title shows project name; the list refreshes when another project is selected in the page navigator while the dialog is open.
- Columns (configurable): status icon, category, number, page, layout space, device tag (for connections: source and target tags in brackets; a placeholder text when the source object is gone), message text, source, target, completed (check box), generated by, X / Y (rounded, no decimals), generating check type, connection point designation combined with automatic plug designation, plus optionally part number and part variant.
- Sorting by column header double-click; repeated clicks toggle ascending/descending.
- Filter field with button to the filter dialog and an "active" check box that turns the filter on.
- "Selection" check box restricting the list to messages of the object selected in a navigator, page navigator (all objects on selected pages) or graphical editor (current component, connection definition points, interruption points).
- Faulty functions get an exclamation marker in the navigators after a check.
- With the graphical preview open, the page of the selected message is shown with the faulty function highlighted.
- Opening the dialog on project open/switch shows the current project-wide state, subject to active filters.
- Reachable from the review group and from the navigators drop-down in any editor.
**Acceptance:** Sort by number twice and verify ascending then descending; tick "Selection" with a page selected and verify only its messages remain.

### RPT-008 Message dialog actions `[core]`
**Shall:** Seized Schematic shall offer navigation and maintenance commands on selected messages.
**Details:**
- Delete display: empties the list view; after that, only messages newly raised by later edits show up until a project-wide check refreshes the store.
- Run check: opens the Run check dialog.
- Check only completed messages: runs immediately without the dialog.
- Go to (cross-referenced): fills and opens the go-to list with cross-referenced functions.
- Go to (all representation types): lists every representation (schematic, overview, report page...) of the function.
- Go to (graphic): jumps to the first placed object that references the function; double-click on a message does the same, selecting the object and putting the cursor at its insertion point.
- Go to 2nd coordinate: moves the cursor to the insertion point of the faulty object so its properties can be opened by double-click.
- Synchronize selection: selects the offending object in open navigators.
- Configure representation: choose displayed columns/properties.
- Edit in table: tabular property editing of the functions.
- Properties / Properties (global): open the function or device property dialogs.
- Typical fix loop: go to, edit properties, re-run check, list refreshes.
**Acceptance:** Double-click a message and verify that the object is selected in the editor and the cursor sits on its insertion point.

### RPT-009 Completed flag and re-check of completed messages `[core]`
**Shall:** Seized Schematic shall let users flag messages as completed, filter on that flag and re-verify only those messages.
**Details:**
- "Completed" is a per-message check box.
- Filtering can hide completed messages (default) or show them.
- Option "check only completed messages" (in Run check dialog and as a dialog command) re-evaluates only flagged messages; non-flagged messages stay unchanged in the store; settings and selection of scope are ignored and the scheme and "entire project" controls are disabled. Messages that are now fixed disappear; others remain.
- In the parts management the same option applies to the messages tab of the parts.
**Acceptance:** Flag two messages completed, fix one cause, run "check only completed" and verify only the fixed one disappears and the others stay untouched.

### RPT-010 Message filter dialog `[core]`
**Shall:** Seized Schematic shall provide a filter for the message list by class, trade, category and completion state, remembered across dialog sessions.
**Details:**
- Table of classes: selection check box, ID (last three digits), class name; unticked classes are hidden.
- Trade check boxes: electrical engineering, process engineering, fluid power, mechanics, and "general" (messages without a trade, e.g. translation or parts management).
- Category check boxes: errors, warnings, notes; they override the category settings of the project for display.
- "Completed messages" check box: show already-resolved messages if ticked.
- Last filter remains in effect after closing and when the dialog is reopened; applied only while the "active" box in the message dialog is ticked.
**Acceptance:** Untick the plug class and warnings, activate the filter, and confirm that no plug messages or warnings are listed.

### RPT-011 Selection synchronization limit `[core]`
**Shall:** Seized Schematic shall synchronize the message list with navigator/editor selection only when the store holds at most 1,000 messages.
**Details:**
- Above 1,000 messages the Selection check box has no synchronizing effect; the user is expected to lower the project's message limit.
**Acceptance:** With 1,500 stored messages the selection check box does not narrow the list; after reducing to 800 it does.

### RPT-012 Message text shown in the graphical editor `[ext]`
**Shall:** Seized Schematic shall optionally display a component's check message text directly beside the component.
**Details:**
- Requires checks of type online/offline and the layer for message text placement made visible in the layer management.
- Per component (or symbol variant), add the "Message text" property to its display properties, define its display settings, and optionally save the arrangement as a named property arrangement set as default for other components with the same symbol variant.
- When a faulty edit occurs the text appears online. Text is not removed after correction; only a subsequent offline check clears it (as with completed messages).
**Acceptance:** Enable the layer, add the property to a device, create an error and see the text; fix the error and see the text remain until an offline run.

### RPT-013 Part master data checks `[ext]`
**Shall:** Seized Schematic shall run offline checks on parts-database master data from the parts management and show results in that module's own messages tab.
**Details:**
- Class "part master data" (the separate-numbered class for the parts database); available only offline or off; uses the same Run check and scheme dialogs, restricted to this class.
- Results are not placed in the project message store.
- Check coverage includes missing/obsolete references (macros, images, documents, function definitions, drilling and connection point patterns, outlines, accessories, modules' parts), empty mandatory properties (type number, order number, designation, product group levels, trade, PLC identifiers), uniqueness (ERP number, PLC device identification), inconsistent dimensions vs. macro within tolerance, layer/grouping issues in macros, mismatch of connection data between function templates and patterns, symbol library absent in project, bus port issues, standard mismatch, value outside the data-standard range, leading/trailing blanks in part number, undefined user properties, invalid channel designation or conductor placement reference.
- Legacy: older projects may carry messages from the retired project-specific part class. On opening such a project the user is offered removal; if kept they stay visible, can be flagged completed, and "Properties" branches into the parts management. Their number and variant may be shown as extra columns. Correction hints are looked up in the help of the current class entry with matching last three digits.
**Acceptance:** Run a check on a part lacking an order number and see the message in the parts messages tab only.

### RPT-014 System messages log `[core]`
**Shall:** Seized Schematic shall record every runtime event in a system message log with a viewer.
**Details:**
- Messages carry a six-digit number (three-digit module, three-digit sequence) plus timestamp.
- Categories: note (function done, program normal), warning (works but may cause later problems), error (function unavailable, restart advised), fatal error (undefined state, restart immediately).
- Viewer: hierarchical list, one node per session (session and process number, editor name, workstation number) with child messages; messages may nest multiple levels (expandable); full text of selection in a text box under the list; default shows only the current session, a "display all sessions" option lists all stored.
- New error since last opening: error icon at the status bar's right edge opens the viewer; icon disappears once viewed. Optional user setting shows a timed notification with a hyperlink on new messages.
- Persisted in a database file; when it exceeds 30 MB it is renamed to a backup file on next start and a fresh one begins; the previous backup is discarded. Path is a workstation setting, effective after restart.
- Viewer can open any other log database (e.g. archived), and export to CSV; a standalone converter turns a log file opened from the file manager into CSV and opens it in the associated application without the main program.
- Also reachable from the parts management.
**Acceptance:** Trigger an error, see the status-bar icon, open the viewer, export CSV.

### RPT-015 Report types and behaviors `[core]`
**Shall:** Seized Schematic shall provide a fixed set of report types, each with a reporting behavior (function-related, overview, or graphical) and a matching form type.
**Details:**
- Report types are predefined; users cannot add new ones. A form must be assigned to a type before reporting.
- Function-related types (device in header, its functions in the data area; one per device in the project): cut-out legend, device-connection diagram, cable-connection diagram, cable diagram, terminal-connection diagram, terminal line-up diagram, terminal diagram, enclosure legend, PLC diagram, pin-connection diagram, plug diagram, symbol overview, conduit/line plan, routing path diagram, and pre-planning plans (planning object plan, segment template plan, structure segment plan).
- Overview types (may occur several times, e.g. two parts lists with different manufacturer filters): assembly/module overview, parts list, summarized parts list, device tag list, forms documentation, manufacturer/supplier list, table of contents, cable assignment diagram, cable overview, terminal-strip overview, mounting list, plot frame documentation, placeholder object overview, potential overview, project options overview, revision overview, piping overview, PLC address overview, PLC card overview, plug overview, structure identifier overview, title page, routing path list, routed cables/connections, connection list, and pre-planning overviews (structure segment, planning object, segment template, pipe class, substance).
- Graphical type: functional diagram (operational sequence sheet), may occur several times; supports text-based property placements or symbol-based diagrams.
- If no suitable objects exist or filters exclude everything, an empty report page is still generated.
**Acceptance:** List all types; attempt to generate each with its form and verify behavior class.

### RPT-016 Report type content definitions `[core]`
**Shall:** Seized Schematic shall give each report type the content described here.
**Details:**
- Symbol overview: symbols of libraries in the project. Terminal line-up diagram: terminals per strip as a list. Enclosure legend: part placements linked to bill-of-materials position and panel object, numbered sequentially, output as pages or as free placements on a panel layout page. Cut-out legend: drill holes of the 2D drilling view with X/Y, drill type, diameter, item description. PLC diagram: reportable connection points per PLC card. Conduit/line plan: properties of conduit, pipe and hose definitions.
- Connection diagrams to the next device: cable diagram (cable properties and its connections), terminal diagram (per strip, structure and wiring), plug diagram (per plug, pins and wiring), routing path diagram (connections/cables per path), pre-planning plans (per segment or planning object with direct sub-segments and entered data; segment template data).
- Multi-device connection diagrams (follow targets across devices): device-connection (connection points, sorted by device), cable-connection (sorted by cable), terminal-connection (order of strip terminals, targets shown), pin-connection (order of pins).
- Overviews: table of contents; title page; revision overview; device tag list (all devices); forms documentation and plot frame documentation (stored forms/frames); cable, terminal-strip, plug, PLC-card (addressing), PLC-address (addresses and assigned planning objects) overviews; potential overview; piping overview; structure identifier overview; parts list (every part individually, including part definition points and placements without parts; zero-quantity items appear unless filtered); summarized parts list (identical parts merged; same zero-quantity caution); manufacturer/supplier list; mounting list (3D placements of a layout space); assembly/module overview; routing path list (paths with data and points or topology functions); connection list; cable assignment diagram (cable structure with end equipment and use); project options overview; placeholder object overview; routed cables/connections; pre-planning overviews (structure segments with required effort, planning objects with effort, segment templates, pipe classes, substances).
**Acceptance:** Generate a summarized parts list with a part present twice and verify a single row with quantity 2.

### RPT-017 Output formats: report pages and embedded reports `[core]`
**Shall:** Seized Schematic shall output a report either as generated report pages or as an embedded report manually placed on an existing page.
**Details:**
- Page output: pages are inserted into the page structure; report pages have their own page types (e.g. terminal diagram) and are identifiable as such.
- Manual placement: only available while a page is being edited in the graphical editor. The block follows the pointer until the user clicks; it is listed as an embedded report in the report overview; no report page is created. Embedded reports update with other reports.
- Copying devices together with their function-related embedded report keeps the relationship; the same applies to macros containing one; pasting updates the report immediately.
- An embedded report can only be deleted directly from its page (the report block goes; report pages elsewhere stay).
- A comprehensive ("total") report only can be placed manually, even if page sorting is structure-based.
- Optional "current page" restriction for manual placement limits data to the current page.
**Acceptance:** Place a terminal diagram manually on a page; copy a terminal strip with it to another page; verify the pasted report belongs to the pasted strip.

### RPT-018 Report page sorting and blocks `[core]`
**Shall:** Seized Schematic shall split a report into report blocks according to a per-report-type page sorting and sort the blocks into the page structure.
**Details:**
- Sorting modes: from settings (templates only), total (one block for the whole project), structure identifier (one block per combination of selected identifier blocks, at least one must be selected; per block a depth: full, main identifier, sub-identifier where applicable), output group (new block whenever the output group component property changes; cannot be combined with other options), object identifier (standard-conformant structuring where documents belong to objects; only document type applies).
- Total can be combined with identifier blocks: one overall block plus one per combination. For function-related reports, identifier-block settings are unavailable and Total is disabled when identifier sorting is on.
- Options "use source/target" (cable diagram, cable overview, cable-connection diagram, connection list): sort cables by the structure identifiers of their ends, so one cable appears under several identifiers; "use placement": use the page's structure identifiers instead of the device's.
- Available modes depend on the type (e.g. forms documentation: total only).
- A block's pages can be 1..n; updates, deletion and freezing operate on the whole block. Settings apply per block.
- Page sorting editable in project settings, in the Output-to-pages dialog and per template.
**Acceptance:** Table of contents with function-designation sorting yields one block per function designation placed under that designation.

### RPT-019 Start page of report block `[core]`
**Shall:** Seized Schematic shall let the user choose, for each report block, the start page within the page structure.
**Details:**
- Table of structure identifiers: type directly or pick via a selection dialog; the page name field shows the suggested name; supplementary field sheet no.; page navigator panel to choose a level (fills identifiers).
- If the chosen start page is taken, the next free page name is used.
- "Automatic page description" uses the form's page-description format (translated to configured translation languages at generation time, not translated by project translation); otherwise a manual page description can be typed.
- "Apply start to all structure identifiers": use the same rule for all further blocks without prompting each.
- "Append to end" (templates): page name cleared; pages are added after the last existing page of the level, ignoring reserved gaps.
**Acceptance:** Choose a taken start page and verify that generation uses the next free name.

### RPT-020 Output-to-pages settings `[core]`
**Shall:** Seized Schematic shall provide project-wide settings per report type for form, page sorting, ordering and page numbering.
**Details:**
- Columns: report type; form (browse form directory, file type matches the type); page sorting; partial-output form (only some types, e.g. table of contents, cable overview: a total output uses the main form and sub-outputs, e.g. per function designation, use this form); combine (dynamic forms: lines of several functions share a page); minimum rows on page (with combine: minimal lines of one function per page, influences page breaks); subpage; character; blank pages; round; hide structure identifier if identical; synchronize (form kept synchronized with master data pool when project opens, if that project setting is on).
- Row order is editable; it is the generation order for multi-report updates and decides page placement when start pages collide (example: two reports with the same start page: the first generated takes it, the second takes the next free). Table of contents is always generated last. When reordering overview types for terminal strips, plugs, cables ensure start page settings or turn off subpage.
- Subpage: extra page-name level. First page of a block is a main page, later pages are subpages; a one-page block gets no subpage unless "from first page". Character options: alphabetical lower (1.a), upper (1.A), numeric (1.1), and the three "from first page" variants where the block starts directly on a subpage (2.a, 2.b, 2.c). Without subpage every page gets a main page name, next free (e.g. 1, 5, 6, 7, 8); with numeric subpage: 1, 1.1, 5, 6, 6.1. Grouped (combined) reports with subpages form a single block.
- Blank pages and round: leave N pages free after the last used page and round up to a multiple (blank 4, round 10: last page 47 -> report starts at 60; last 45 -> 50).
- Hide structure identifier if identical: no / check against page (omit identifiers equal to page's; show only differing parts, e.g. ".C+.2-X1") / check against header object (function-related) / check all against page including header data.
**Acceptance:** Generate a terminal diagram with numeric subpage for three strips (two, one and two pages) and verify page names 1, 1.1, 5, 6, 6.1.

### RPT-021 Display / output settings `[core]`
**Shall:** Seized Schematic shall provide project settings controlling repeated text, output thresholds and connection-source display in reports.
**Details:**
- Replace identical texts by: a character that replaces repeated identical function texts stacked in successive rows; enabled per placeholder text through a "replace identical text" option in the form.
- Replace variable values with text (summarized parts list only): when a function is tied to a placeholder object with several value sets, print this fixed (multi-line, translatable) text instead of the active value set; applies only if the form property is on (costly: all placeholder texts scanned).
- Start page offset for output group: increment applied to start page names from the second output group on (numeric page names only; requires "fill identifier block with output group" = no).
- Fill identifier block with output group: no or one identifier block that takes the output group value; one structure identifier per value, report sorted beneath (used with output-group sorting; e.g. location designations AB, CD, EF).
- Restrict output of cables / terminal strips / plugs: tick to output only items with at least a given number of connections / terminals / male pins.
- Apply source/target of cable connections from connections: show each connection's own ends; otherwise the cable's ends.
- Use for individual connections / cable connections: show a replacement character in terminal or plug diagram cells for individual or cable connections (individual needs the "display all connections" placement option of the placeholder text).
**Acceptance:** Tick restrict terminal strips with minimum 3 and verify a 2-terminal strip yields no page.

### RPT-022 Reports dialog: Reports tab `[core]`
**Shall:** Seized Schematic shall provide a Reports dialog tab that lists generated reports as a tree and manages them.
**Details:**
- Tree levels: project (current project on top; source projects as separate nodes), report type (function-related or overview), report block, report page/placed report, embedded reports. Distinct icons per level.
- Commands (menu and toolbar): new (opens Select report), update (re-analyse selected blocks completely), delete report block (embedded reports must be deleted on their page), freeze report pages (not for embedded reports), create report template from block, open page (closes dialog).
- Property/value grid for the selection; settings menu opens Output-to-pages, Parts, Display/output dialogs.
- When a function has several representation types with differing data, the configured representation-type order decides which data is reported.
**Acceptance:** Select a block and update; verify the pages refresh and the grid shows the block's creator and date.

### RPT-023 Select report dialog `[core]`
**Shall:** Seized Schematic shall present a dialog for choosing output format, source project and report type for a new report or template.
**Details:**
- Output format: page, or manual placement (enabled only while a page is being edited in the graphical editor).
- Source project field with project picker; default current project.
- Report type list.
- Current page check box (manual placement, some types).
- Manual selection check box (function-related types only): opens the manual selection dialog; not available for overview types.
- For wiring-diagram variants of device/terminal/pin connection diagrams with manual placement and manual selection, the mounting-panel dialog follows (RPT-026).
**Acceptance:** Select an overview type and verify the manual-selection box is disabled.

### RPT-024 Report settings: filter, sorting, page break and form override `[core]`
**Shall:** Seized Schematic shall let each report apply filter, sorting and page-break schemes and an alternative form at creation time.
**Details:**
- Overview types: one set (filter on project or parts data, sorting, new page when property value changes). Example: a table-of-contents filter on function designation = FB3 and location designation = FT1 limits pages to that structure.
- Function-related types: two groups. Device group (only if manual selection is off): filter/sorting for devices (terminal strips, symbol libraries, ...). Functions group: filter, sorting, new-page scheme for the contained functions (terminals, symbols). Filters apply to manually selected devices too.
- Schemes are per user and stored with the generated report. Selecting a scheme activates it; entry "not activated" disables.
- Form (deviating from settings): list of project forms plus browse (file type matched).
**Acceptance:** Terminal diagram with function-definition filter "PE terminal with four targets" lists only such terminals.

### RPT-025 Sorting, page-break and numbering schemes `[core]`
**Shall:** Seized Schematic shall let users manage ordered criteria schemes for sorting, page breaks and item numbering restarts.
**Details:**
- Scheme selector with toolbar; criteria list built by adding properties (ordered; first is primary key).
- Sorting: ordered properties, e.g. function designation, device-tag identifier, location designation.
- Page break: whenever the value of the property changes a new page begins (e.g. designation change EB1 -> FB1).
- Numbering restart: item numbering (bill of materials position numbering) restarts at the start value when the property value changes.
- Function definition is usable as a sort key even for the non-function-related parts list, summarized parts list and device tag list.
**Acceptance:** Page-break scheme on function designation yields a new page at the first device after the change.

### RPT-026 Manual selection and mounting-panel selection `[core]`
**Shall:** Seized Schematic shall let users pick explicit devices, parts or symbol libraries for a function-related report and, for wiring diagrams, a mounting panel.
**Details:**
- Manual selection: Available list, Selected list, move arrows, category selector narrowing the property grid, property grid of the marked items, sort button (alphanumeric sort of Selected).
- Mounting panel dialog: appears only if the project has mounting panels; choose a panel; devices are listed in panel order (coordinates and sizes irrelevant); option "hide devices already reported" (if a device box with identical tag exists) removes already-reported devices from the offer. If manual placement/manual selection are not set, a prompt offers to switch them.
**Acceptance:** Choose two terminal strips manually and verify only those are reported.

### RPT-027 Creating reports without a template `[core]`
**Shall:** Seized Schematic shall generate overview and function-related reports interactively, then place the pages.
**Details:**
- Preconditions: form assigned, settings set.
- Steps: set page sorting for the type; New report, output format page, check source project, select type (manual selection for function-related, optional), choose devices if manual, set filter/sort/page-break schemes, set start page identifiers and descriptions, optionally apply to all identifiers, confirm; pages are produced.
- The structure identifiers offered depend on the type's page sorting.
**Acceptance:** Produce a cable overview with function-designation sorting and observe separate blocks.

### RPT-028 Forms assignment and deviating forms `[core]`
**Shall:** Seized Schematic shall assign a default form to each report type and allow deviation per report block.
**Details:**
- Default form in Output-to-pages settings via browse in the form directory.
- Deviating form at creation sets the report block's form property and its "update using this form" flag on; both are editable on any block; the flag enables the form property for change.
- Updating uses the block form when the flag is on.
- A template created from such a block stores the form.
- Generating from templates overwrites the forms on matching blocks, regardless of whether the template's form is explicit or from settings.
- Project reporting: embedded reports are only updated (form kept); report pages follow templates, so deviating-form pages persist only if no template exists for the type or a template carries that form.
- Forms stored at main functions (cable, terminal strip, plug definitions ...) beat every other source.
**Acceptance:** Set a function-level form on a terminal strip and verify it wins over template and settings.

### RPT-029 Report templates `[core]`
**Shall:** Seized Schematic shall store report settings in templates reusable for later generation.
**Details:**
- Create from scratch (Templates tab, new, type, schemes, start page) or from a report block.
- Default name is a running number (0001...). Creating another template of the same type asks whether to overwrite; answering no yields duplicates that must be renamed.
- Generating from a template deletes the existing report and recreates it. Generating from any template of a type generates all templates of that type (otherwise they would overwrite each other).
- Template properties: name; start page of block; sheet number; source project; filter, sort and page-break schemes (device level and function level for function-related); manual/automatic page description; page sorting (from settings or own; clearing returns to from settings); form (empty = type default); partial-output form (empty = from settings); project filter; template active; action (extension hook, if any). Reports additionally show creator, creation date, device(s) (single device, all devices when combined, first/last for overview), update-using-this-form, and a supplementary field (plug diagram: kind of pins reported: male, female, both).
- Parts-related properties (parts list and summarized parts list): break up assemblies, break up modules, include supplemental parts of each; levels; and inclusion of devices without part number etc. up to pre-planning parts (also partly for the device tag list). Default "from settings" using the parts settings; individual assembly/module setting overrides all.
- Tree grouped by source project and type; toolbar/menu: new, generate report, delete, export, import, source project select/remove, generate report project.
**Acceptance:** Create two templates of the same type, generate from one, and verify both ran.

### RPT-030 Conditional reports `[ext]`
**Shall:** Seized Schematic shall generate a report from a template only if the current project satisfies the template's project filter.
**Details:**
- Project filter set via the property editor; filter criteria are project properties.
- "Template active" is set automatically: on when no filter or all criteria met, off otherwise; inactive templates are skipped by both generate-report and generate-project-reports.
- Use case: a shared base project with title-page templates per variant; each derived project gets only its matching one.
**Acceptance:** Two title-page templates with differing filters; only the matching one produces a page.

### RPT-031 Template export and import `[core]`
**Shall:** Seized Schematic shall export selected templates to XML and import them into other projects.
**Details:**
- File dialog opens in the configured scheme directory; descriptive file name required for export.
- Import picks an XML file; templates join the Templates tab.
**Acceptance:** Export, then import into another project and confirm the same settings.

### RPT-032 Generate project reports, update and automatic update `[core]`
**Shall:** Seized Schematic shall regenerate all reports of a project in one step and update individual reports manually or on page open.
**Details:**
- Generate project reports: needs project selected; creates reports from all active templates and updates every existing report; if a template is missing a notice lets the report be deleted.
- Manual update: any selected structure level in the page navigator (all report pages and embedded reports beneath), or a node in the Reports tab (everything at and under it). A block is always updated entirely.
- Automatic update: user setting "update reports when opening pages"; slows page opening; when the option is off, opening a page does not update it.
- Modification date of a report changes only when content (data or form) changed, so a filter on modification date >= a chosen date in the page navigator shows exactly changed report pages. Filter scheme creation: criteria on property "modification date".
**Acceptance:** Update with no data change and verify modification dates stay; change a device and verify the affected pages show newer dates.

### RPT-033 Freezing, deleting and frozen-page filters `[core]`
**Shall:** Seized Schematic shall allow freezing and deleting report blocks and filtering frozen pages.
**Details:**
- Freeze: block removed from the report list, pages remain and are no longer updated (placeholder texts keep old values); icon differs from live report pages; not possible for embedded reports.
- To regenerate: delete the frozen pages manually first, else additional pages are created.
- Delete report block: removes all pages of the block.
- Statistics view of the project shows the number of frozen report pages per page type.
- Page navigator filter on the "frozen report page" criterion shows only frozen pages.
**Acceptance:** Freeze a block, change data, update; frozen pages unchanged; filter shows only them.

### RPT-034 Source projects and report projects `[ext]`
**Shall:** Seized Schematic shall generate reports in one project from data of another.
**Details:**
- Source project set on new report (Select report dialog), per template (property), for all templates under a project node (select source project command) or removed per tree level. Tree groups by source project; current project on top.
- Source opened read-only in the background only during generation, so others can keep editing it.
- Report project uses its own master data (forms, symbol libraries) and settings.
- Connections are updated automatically before a connection list in a normal project, but not for a report project: they must be updated in the source beforehand.
- Page property "source project" is filled automatically on generated pages.
- Generate report project (from the project report command or from selected templates): copies header data of the source, creates a project without pages with source set in all (or the selected) templates, then reports. Existing project can be picked and overwritten after confirmation. An existing source in templates is retained, which allows a source that is also a report project.
**Acceptance:** Generate a report project from a schematic project and verify the schematic stays unlocked.

### RPT-035 Complex devices in reports `[ext]`
**Shall:** Seized Schematic shall support complex (e.g. medium-voltage) devices modelled as macros with internal circuitry in the device tag list.
**Details:**
- Property placements at connection points inside the macro are converted to placeholder texts in the device tag list, enabling jumps to the page and connection point.
**Acceptance:** Place a macro with connection point placements; device tag list shows jump-capable placeholders.

### RPT-036 Manufacturing data export / labeling overview and schemes `[core]`
**Shall:** Seized Schematic shall export identification and descriptive data of components and connections to files for labels and external reports using reusable schemes.
**Details:**
- Output forms: text, spreadsheet (with or without macros), XML. Each scheme can name a spreadsheet template used immediately; the file is opened afterwards in the associated application. Output language selectable.
- Predefined schemes ship and are customizable; user schemes can be created via a new-scheme command: choose report type (permanent; cannot be changed later; report types equal form types), then name and description. Schemes are managed from the export dialog and from user settings (interfaces).
- Procedure: scheme, header/label/footer, file settings, output run.
- Same function serves external reports (project data to an external report file in the same manner).
**Acceptance:** Create a scheme for terminal diagram; reopen and verify the report type is fixed.

### RPT-037 Export file structure and format elements `[core]`
**Shall:** Seized Schematic shall structure the output into pages of header, label area and footer built from format elements.
**Details:**
- Header at top, footer at bottom; each outputs once (first page) or repeats on every page.
- Label area has rows; a row has one or more labels side by side.
- Format elements: property (project data; header, label, footer), separator (all three), line break (all three), page break (footer only), page break at device-tag change (footer only), calculation (label only), action (label only, hook for customer extension).
- Available elements depend on report type.
**Acceptance:** Footer with page-break-on-device-tag-change produces a new page per tag.

### RPT-038 Header, footer and label tabs `[core]`
**Shall:** Seized Schematic shall let users compose header, footer and label from available format elements.
**Details:**
- Available vs selected lists with move buttons. Selected list columns: element name, symbol (abbreviation, all shown in the preview), settings (abbreviations and values).
- Header/footer: "use for all pages" check box; disabled when output is spreadsheet (formatting done there).
- Label tab: number of adjacent labels; separator between adjacent labels (e.g. ';' gives "K1 ANL1;K2 ANL2"); rows of labels per page (1 = one page per part; maximum 1,048,500; after reaching the number a new sheet starts). In spreadsheet output: without template, properties produce columns per label (all properties of label 1, then label 2, ...); with template, one placeholder column per property per adjacent label (3 properties x 3 labels = 9 placeholders).
**Acceptance:** Set adjacent labels 2, separator comma, and verify two labels per row.

### RPT-039 Property element and separator dialogs `[core]`
**Shall:** Seized Schematic shall let each property element define formatting of its text.
**Details:**
- Category selector and a search box (matches property names and values; no AND/OR or wildcards; clearing the box restores the list).
- Format settings: length mode (unlimited / limited, truncated at N characters / fixed N characters), number of characters (limited or fixed), right-align (fixed only), apply line breaks (each paragraph marker in property text becomes a line break), separator for index 0.
- Index 0 placeholder: parent element (e.g. all terminal parts of a strip) containing children [1]..[10]; the separator is placed between values.
- Value/unit level: displayed property as placed. Summation in one line (summarized parts list only): output the total of a property, e.g. both count and total cable length.
- Separator dialog: blank, tab, line break, or other characters (any count; number of characters displayed for verification).
**Acceptance:** Fixed length 6, right-aligned, on text "ab" gives four leading blanks.

### RPT-040 Calculation format element `[core]`
**Shall:** Seized Schematic shall let a label element compute a value from properties and numbers.
**Details:**
- Operands: placeholder text (opens placeholder selection for the report type), number constant (dialog), operators + - * /, parentheses.
- Result formatting: minimum digits before the decimal point padded with the filler character (4 and "0" -> 0001), decimal places (rounded if too many, padded with filler if too few), "decimal places, variable" (never pad, still round), length mode (unlimited/limited/fixed with number of characters, right-align if fixed), separator for index 0.
- Example: total purchase price * (100 - discount) / 100 for a discounted total in the summarized parts list.
**Acceptance:** Price 200, discount 10 gives 180.

### RPT-041 Export file settings (file tab, text, spreadsheet, XML) `[core]`
**Shall:** Seized Schematic shall configure the output file type, target and options per scheme.
**Details:**
- File type: text, spreadsheet (xlsx, xlsm; template field), XML.
- Target file with path variable insertion.
- Options button: text export settings (character set, including an ANSI choice for Windows applications; allow umlauts; application to open) or spreadsheet export settings.
- Spreadsheet: pick existing file or name a new one; template selected from file dialog.
**Acceptance:** Select the xlsx type, choose a template and verify the template field is active.

### RPT-042 Spreadsheet templates `[core]`
**Shall:** Seized Schematic shall fill spreadsheet templates through placeholders for header, label and footer.
**Details:**
- Markers: header cell marker, label cell marker, footer cell marker; each used element group requires its marker to appear exactly once.
- Values are written top to bottom, left to right according to the scheme; columns auto-fit width afterward.
- Footer element "page break at device-tag change" starts a new worksheet and names the tab with the tag.
- Language handling: sheet whose name equals the language code (e.g. en_US) receives that language's data; otherwise fall back to the dialog language, alternate language, then first sheet.
- Result editable in the spreadsheet application or compatible ones.
**Acceptance:** Template with five language-named sheets; choose one and verify only that sheet filled.

### RPT-043 Parts settings tab of the scheme `[core]`
**Shall:** Seized Schematic shall let a scheme control how assemblies and parts are resolved.
**Details:**
- Part assemblies (parts list and summarized parts list only): break up assemblies; include supplemental parts (assemblies); break up modules; include supplemental parts (modules); up to level (editable only if a break-up box is on); combine parts of a device (parts list: terminal parts merged per strip, cable connection parts per cable; example 25 terminals and 10 sleeves vs. 25 and 5 listed individually since sleeves come in pairs).
- Per-assembly/module "break up" setting in parts management overrides.
- Setting/value grid: project- and function-filter and sorting criteria, per-project choice; action entry shows and edits the extension name.
- Include parts: tick the part groups whose data are output for parts list, summarized parts list, manufacturer/supplier list (devices without part number, terminal strip, terminal, cable, plug, pin, busbar, busbar connection point parts also apply to device tag list). Pre-planning parts are evaluated only when the planning object has no main function or part placement.
**Acceptance:** Tick break up modules with level 1 and verify module parts appear.

### RPT-044 Export dialog (run) `[core]`
**Shall:** Seized Schematic shall run a scheme over the selection with language, repetitions and start option.
**Details:**
- Scope is the selection in the page navigator (project, pages, functions, structure layers).
- Fields: settings (scheme drop-down + edit button), report type (read-only), language (all translation languages of the project; "all displayed languages" gives multilingual output; or one language), target file with path variable insertion, repetitions per label, repetitions of total output, output type (export only / export and start application).
- Part-related reports depend on selection: selected terminals give terminal parts; selected strips give terminal and strip parts; strips plus terminals output terminal parts once; same for cables and connections; subject to part-group settings.
**Acceptance:** Repetitions per label 3 repeats each label text three times.

### RPT-045 Wire-fabrication label format dialog `[later]`
**Shall:** Seized Schematic shall let the user compose the label text sent to a wire-fabrication machine integration from format elements.
**Details:**
- Dialog reachable from the machine's settings (Komax Zeta) labeling tab.
- Available and selected format element lists with move button; live preview.
**Acceptance:** Move two elements and see their combined preview.
