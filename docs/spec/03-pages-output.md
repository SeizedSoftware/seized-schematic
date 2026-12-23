# Pages, Page Navigator, DXF/DWG, PDF, Image Export and Printing

## Overview
A project in Seized Schematic is a collection of pages: schematics, terminal and cable diagrams, reports, text descriptions, drawings, photos and references to outside documents. This area covers how pages are named, typed, listed, filtered, created, copied, renumbered and structured in the Page Navigator, and how pages leave the application as DXF/DWG files, image files, a PDF document or paper. Typical projects hold a few hundred pages; large ones hold tens of thousands, usually split into sub-projects, so list handling and filtering must scale. Master data (forms, symbol libraries, macros) is not shown in the page navigator; it is handled in project/master-data management.

## Concepts and data model

### Page
| Attribute | Type / rule |
|---|---|
| Page name | Alphanumeric string, max 32 characters (including any separator and subpage part); contains no structure identifiers |
| Subpage | Optional suffix after the first period of the page name; max 16 characters; the numbering logic offers 4 characters; the separator is the leftmost period |
| Full page name | Structure identifiers (identifying and describing) plus page name |
| Identifying page name | Identifying structure identifiers plus page name |
| Page type | One of the page types below |
| Page description | Multilingual text, may contain line breaks, printable, shown in navigator |
| Sheet number | Supplementary text field; unique per structure identifier; may contain gaps/duplicates (not guaranteed sequential) |
| Scale | Optional dimension scale for any page type |
| Grid | Length with unit; default depends on page type (see PAGE-024) |
| Plot frame | Page-level setting overrides the project default; stored in the project; defines paper format and orientation |
| Form | Form name stored per page, any page type |
| Automatic modification date, Last editor | Read-only, set by the system on every edit or report regeneration |
| Manual modification date | User-entered date, display format from project date settings |
| Creator | Current user code, written when a page is created |
| External document reference | Only for the external-document type: path or file name |

Invariants: the full page name is unique in a project; names longer than the limits may not sort correctly and must be rejected or warned about. Page order drives reports, output and page-by-page browsing (see PAGE-009).

### Page types
Every page has exactly one type, set at creation and changeable later (changing the type keeps all other properties; only evaluation/reporting changes). Exception: the external-document type can neither be assigned to an existing page nor changed once created. Types are either interactive (user-drawn, e.g. schematic multi-line, schematic single-line, fluid power schematic, overview, function overview, panel layout, graphic, P&I diagram, title page, external document) or automatic (generated reports such as table of contents, parts list, terminal diagram, cable diagram). Dialogs list types alphabetically with an "(I)" or "(A)" marker. Logic pages evaluate device data, report it and generate auto-connecting lines (not on panel layout, overview and pre-planning pages); graphical pages only display data or carry drawings.

### Scheme
A named, saved bundle of settings for an export (DXF/DWG: per user; image: per company; PDF: per user). A scheme can be created, saved, copied, deleted, imported and exported. A page filter can be stored in a scheme.

## Requirements

### PAGE-001 Page navigator scope and capabilities `[core]`
**Shall:** Seized Schematic shall provide a page navigator that lists all open projects with their structure identifiers and pages and offers page-level management commands.
**Details:**
- Shows every open project simultaneously, each with its own page structure.
- Supports: filtering, opening pages in the graphical editor, creating/copying/deleting pages, viewing/editing properties, importing/exporting pages, and batch operations (backup, numbering, printing) on one or many pages.
- Editing commands (copy, delete, change properties) depend on user rights and only work when all selected pages belong to the same project; selections spanning projects allow only open/print.
- On start-up the last active page (remembered per user) is selected; if it does not exist in the open project, the first page is selected.
- Master data overviews are intentionally absent from this navigator.
- Must remain responsive for projects with tens of thousands of pages.
**UI:** Dialog titled "Pages - <project name>" with a Tree tab, a List tab, a filter drop-down with a button opening the filter manager, and a quick-input area. It is opened from the Home tab (Page group, Navigator) or, while another editor is active, from the View tab navigator list.
**Acceptance:** Open two projects; both appear in the navigator; selecting pages of both and invoking Delete is refused or disabled.

### PAGE-002 Page naming rules `[core]`
**Shall:** Seized Schematic shall name pages with a main name, an optional subpage and optional structure identifiers according to fixed length and separator rules.
**Details:**
- Names may combine digits and letters freely.
- Limit: 32 characters for page name, 16 characters for subpage name; exceeding them can misplace the page in the sort order, so the UI must validate.
- Subpage is separated by a period; with several periods the leftmost is the separator.
- Full page name = identifiers + page name; identifying page name = identifying identifiers + page name; the complete page name is shown in all dialogs.
- Creating a page whose full name already exists shows a message and lets the user choose another name.
- After a rename or structure edit the page is re-sorted into its correct position.
**Acceptance:** Entering a 33-character page name is flagged; entering "5.a" produces main page 5, subpage a.

### PAGE-003 Page types and logic/graphical behavior `[core]`
**Shall:** Seized Schematic shall assign each page a type that determines whether it is logical or graphical, interactive or automatic, and how it is reported.
**Details:**
- See Concepts for the type list and behaviors.
- Type is chosen at creation (interactive types from a drop-down; automatic types via a separate "add page type" selection dialog) and may be changed later without altering other properties.
- External-document type is immutable (see PAGE-011).
- All types behave identically in the navigator; the type only governs reporting, auto-connect and which pages can be skipped during reporting.
- Tree icons differ for graphical, logical and report pages and tool-tips name the type.
**Acceptance:** Change a schematic page to a graphic page; its properties are unchanged and it no longer produces auto-connecting lines.

### PAGE-004 Page property set `[core]`
**Shall:** Seized Schematic shall store and expose the page properties listed in the data model and allow viewing them in the navigator and in the graphical editor.
**Details:**
- Page description is multilingual, may include line breaks and is usable in reports and printouts.
- Scale is available on every page and is required for dimensioning and for correct scaling of graphical macros on insertion.
- Grid: default taken from the plot frame when a page is created; entry field with unit and a drop-down of standard grids; default values per page type are configured in project page settings (PAGE-024).
- Paper format and orientation come only from the assigned plot frame; changing the plot frame changes the format. Shrinking the format (e.g. A2 to A4) may leave content outside the sheet; the user must fix this manually.
- Plot frame and form can be set on any page type; page value overrides project default; form is chosen via a file dialog with preview and description, or typed.
- Automatic modification date and last editor update on every graphical or property change and whenever report pages are generated; neither is manually editable.
- Manual modification date is free; its format (several numeric and abbreviated-month styles are offered) comes from project display settings.
**Acceptance:** Edit a symbol on a page; automatic modification date and last editor change; the field is read-only in the properties dialog.

### PAGE-005 Subpage character and name padding `[core]`
**Shall:** Seized Schematic shall support project settings that control how subpages are suggested and how page names are padded.
**Details:**
- Setting "Subpage character": no subpages (names like 1 2 3 A B 11 AA), lower-case letters (series like 1, 1.a, 1.b, 2), upper-case letters (series like 1.A, 1.B), or numbers (series like 1, 1.1, 1.2). Default: lower-case letters.
- Changing the setting in an existing project does not reorder existing pages or alter cross-reference logic.
- Setting "Min. length of page name": number of characters to which page names are left-padded with zeros in reports; 0 (default) means no padding. When non-zero, manually typed leading zeros are suppressed.
- When suggesting a name for a new page: empty project suggests "1"; otherwise the next free name; for DIN-style structured projects numbers are allocated per group; with a subnumber on the current page the suggestion continues the subpage series (numbers mode: 4 gives 5; lower-case mode: 5.a gives 5.b).
**Acceptance:** With lower-case mode and current page 5.a, New page proposes 5.b.

### PAGE-006 Sheet number and page counting properties `[core]`
**Shall:** Seized Schematic shall provide a sheet-number supplementary field, a sequential page counter, and per-property page counting.
**Details:**
- Sheet number: appears at most once per page per structure identifier; free alphanumeric; visible as a list column; needs a start number so report pages can be auto-assigned incrementing values per report type. Because it can be set manually and automatically, gaps or duplicates can occur.
- A separate counter-page-number property (insertable as special text in editors, forms and reports) provides a gap-free sequence.
- A counting command (assignable to a custom ribbon group; named after the per-property page count and page-name listing) compares pages by a project-configured property and writes three page properties: number of pages with the same value (including the current), list of their names, and the page's counter within that group.
- Optionally this command runs automatically before a table of contents is generated.
**Acceptance:** Three pages share the same compared value; each gets count 3, the three names, and counters 1,2,3.

### PAGE-007 Tree view `[core]`
**Shall:** Seized Schematic shall show pages in a hierarchical tree grouped by project, optional page type and structure identifiers.
**Details:**
- Level 1 = projects; below them pages follow the project's page structure. By default only identifying identifier blocks that are in use are shown; describing and unused ones are hidden. Per project, the display settings choose which identifier blocks are shown and whether page type is added.
- When the page-type level is enabled top-level entries are ordered by type as follows: (1) title page/cover, (2) table of contents, (3) single-line schematic, (4) multi-line schematic, (5) fluid power schematic, (6) overview, (7) fluid function overview, (8) panel layout, (9) graphic, (10) external document, (11) P&I diagram, (12) reports, sorted alphanumerically by report name.
- Sub-identifiers (main.sub, separated by a period) always follow main identifiers or predefined auxiliary identifiers; a project setting chooses single-level or nested display.
- Multi-select; different icons for page kinds and structure levels; opened pages are bold; page name is editable in place.
- When a filter hides all pages of an identifier block, that block disappears from the tree.
**Acceptance:** Enable page type display; a title page is listed above the table of contents.

### PAGE-008 List view `[core]`
**Shall:** Seized Schematic shall show pages in a flat, configurable, sortable table.
**Details:**
- Always shows at least the tree information; any page property can be a column; column content and order are user-configurable.
- Clicking a header sorts ascending/descending; multi-select; same commands as tree.
- Some columns (page description, drawing number, etc.) are editable in place.
- For large projects the user is advised to show few columns because many columns slow display.
- List actions "Select in tree" and "List with preselection" (list opens with an automatic filter equal to the current tree selection) exist.
**Acceptance:** Sort by page description descending; edit a description in the cell and see it persisted.

### PAGE-009 Page output order `[core]`
**Shall:** Seized Schematic shall use one defined page order for printing, PDF export and next/previous page navigation, with an option to follow the tree order.
**Details:**
- Default: the list-view sequence is the basis for all page outputs and for paging in the graphical editor.
- A project option (to use the tree sequence for outputs too) makes these functions follow the tree order instead.
**Acceptance:** With the setting on, PDF page order matches the tree; off, it matches the list.

### PAGE-010 Page filter `[core]`
**Shall:** Seized Schematic shall let users define field-based filters on pages that limit what the navigator shows and what navigation, property editing, printing and export operate on.
**Details:**
- Filters are saved as schemes and chosen from a drop-down; "- Not activated -" shows everything. The filter applies to tree and list at once and to all open projects at once, so a change may hide every page of a project.
- Criteria: page properties; presence in a search-results list (page-filter only); properties of functions placed on the page (structure identifiers, representation type, trade) and function definition ("function on page"). Result: pages containing at least one function matching.
- Each criterion row has active flag, negation flag, criterion, operator, value. Example: pages containing PE terminals of a given definition; pages containing functions with location designation B4.
- Newly created pages (new, copy, DXF import, API) show if they match; with no filter, all show.
- Page up/down in the editor skips filtered-out pages; multi-page property edits and plot frame assignment apply only to visible pages.
- Print: choose the "marked" scope with the project selected to print only filtered pages; "entire project" ignores the filter. Export dialogs: leave "apply to entire project" off.
- A user-specific filter persists across restarts; a project-specific filter is replaced after restart by the top user-specific scheme. Other navigators do not persist filter selection.
- Filter drop-down context menu: Deactivate (when active) and Activate <last filter> (when none) for toggling. Quick input rows allow changing the value of each criterion without opening the filter dialog. A manage button opens the filter manager (create, edit, delete, copy, import, export).
**Acceptance:** Activate a filter by function definition; only matching pages show and Page Down skips others.

### PAGE-011 External document pages `[core]`
**Shall:** Seized Schematic shall support a page type that references an external file (e.g. word-processor or PDF document) and manages it like a page.
**Details:**
- One type for all file kinds; navigator icon uses the OS icon for the file type, or the application icon for unknown types.
- The reference is a path or file name; without a path the file lies in the project directory. Choosing a file inside the project directory stores just the name; elsewhere the full path. A path-variable insertion menu is available.
- Behaves like other pages for sorting, numbering, plot frame assignment (frame ignored in view and print but used in PDF export), but dimension-type properties are unusable. Appears as a single entry in the table of contents regardless of its page count.
- Opened by double-click, launching the associated program; cannot be reached by next/previous paging.
- Copy between projects copies the file into the target project directory if it was in the source project directory.
- On creation the user is asked whether to copy the file to the project's document folder (so it is included in backups).
- Excluded from path numbering.
- Printing: see PAGE-056.
**Acceptance:** Create an external document page for a file outside the project, choose to copy; file appears in the project DOC folder.

### PAGE-012 Creating pages `[core]`
**Shall:** Seized Schematic shall create one or several pages through a New page dialog, pre-filled from the current selection.
**Details:**
- Pre-fill: properties of the selected page, or of the first page below a selected structure level; only the plot-frame grid is adopted. "Clear fields" empties data fields but keeps page type, suggested page name, scale and grid.
- Page name can be edited, or the full page name dialog used to pick/enter structure identifiers (new ones may be typed).
- Choose interactive page type from a drop-down, or an automatic one via a selection dialog; give a description.
- "Apply" creates a page and keeps the dialog open for more; "OK" creates the last page. Creator is set to the current user code.
- If path numbering is project-wide or per structure identifier, the user is asked to update path designations.
- Duplicate name check as in PAGE-002. After creation the last new page opens in the editor.
- Also available from the navigator context menu on any page or structure level.
**Acceptance:** Press Apply three times; three pages exist with auto-incremented names.

### PAGE-013 Page properties / full page name dialogs `[core]`
**Shall:** Seized Schematic shall provide a dialog to view and edit page properties and a sub-dialog for the full page name.
**Details:**
- Page properties dialog (same as New page): fields Full page name (with browse button), Page type (changing keeps other properties), Page description, and a property table; Clear fields only in create mode. Multiple pages can be edited at once. Reachable from context menu "Properties".
- Full page name dialog: table of Structure (identifier blocks with prefix signs) and Value (editable; browse button picks from identifiers existing in the project); Page name field. Saving re-sorts the page.
**Acceptance:** Select ten pages, set the same plot frame, confirm all ten changed.

### PAGE-014 Deleting pages `[core]`
**Shall:** Seized Schematic shall delete selected pages or all pages of a project after confirmation.
**Details:**
- Items placed on a deleted page are removed with it; unplaced items stay because they belong to no page.
- Selecting the project node deletes all pages.
- The currently open page can be marked via a shortcut and deleted without the navigator being open.
**Acceptance:** Delete a page with placed devices; the placements vanish; unplaced devices remain.

### PAGE-015 Opening and closing pages `[core]`
**Shall:** Seized Schematic shall open pages in the graphical editor, in tabs or new windows, with single-writer locking.
**Details:**
- Open by context menu or double-click; the page name shows as a tab; tabs switch between open pages. "Open in new window" opens another editor window. Close closes the foreground page.
- User setting decides, with several projects open, whether each project gets its own graphical editor/3D view or opening a page in another project closes the current page.
- Locking: a schematic page is edited by one user; a second user opens read-only and gets a message with the first user's OS sign-in name and full name.
- Next/previous page commands (and page up/down keys, toolbar buttons) page through project pages in output order (PAGE-009) and respect filters; when focus is in the navigator, the keys move to the last/first visible tree element instead.
- Changes are saved automatically when switching pages or closing the project.
**Acceptance:** Second session opening a locked page is read-only and sees the first user's names.

### PAGE-016 Graphical preview `[core]`
**Shall:** Seized Schematic shall provide a preview panel that tiles thumbnails of the selected pages or objects.
**Details:**
- Toggled from the Home tab; shows selected pages, or objects on several pages, tiled. Also previews whatever is selected in selection dialogs (form, part, etc.).
- Double-click a thumbnail opens that page in the editor while the preview stays open; Shift+double-click opens it in a new window.
**Acceptance:** Select 4 pages; four thumbnails appear; double-click opens one.

### PAGE-017 Copying pages within a project `[core]`
**Shall:** Seized Schematic shall copy/cut and paste pages inside a project, with structure adaptation before insertion.
**Details:**
- Copy from navigator (blocks of pages allowed) or the open page in the editor, via clipboard commands or menu; with multiple clipboards enabled a description is requested on copy and a choice on paste.
- On paste the structure adaptation dialog opens (PAGE-019); Overwrite is optional and prompts for confirmation.
- If device-tag numbering mode "with prompt" is set, an insertion-mode dialog asks how device tags on the copies are numbered.
- Drag and drop moves; Ctrl+drag copies. Cut removes the source pages and places them on the clipboard.
**Acceptance:** Copy page 3, paste, change name to 30, the copy appears as page 30.

### PAGE-018 Copying pages between projects `[core]`
**Shall:** Seized Schematic shall provide a copy dialog with source and target project trees.
**Details:**
- Command (assignable to custom ribbon group). Two trees: left "selected project" (source; any open or unopened project via file selection), right "current project" (target). Initially both show the current project.
- Source filter drop-down with the same filter semantics; selecting a structure level selects its pages; a property table shows the first selected page; optional preview with at most 12 pages shown.
- Arrow buttons transfer; then structure adaptation (PAGE-019), overwrite prompt and device-tag insertion-mode as in PAGE-017.
**Acceptance:** Copy two pages from project B into A; both appear with the adapted identifiers.

### PAGE-019 Adapting structure on insert (pages, DT tab, edit structures) `[core]`
**Shall:** Seized Schematic shall let users revise structure identifiers, page numbers and descriptions before pages or page macros are inserted.
**Details:**
- Pages tab: table with source columns (read-only: each identifier block with its sign such as "=" or "+", page number, sheet number, description) and target columns (default = source, editable; cells deviating from the current value are highlighted yellow). Identifier cells have a picker listing identifiers in the target project.
- Overwrite check box: if checked, same-named target pages are replaced (preselected automatically when they exist); a confirmation appears; "No" returns to the dialog.
- Automatic page name: suggests the next higher page number within the target structure.
- Number button opens the numbering dialog (PAGE-020); Reset restores source structure (useful for multi-page macros).
- Extras > Edit structures: table with identifier blocks and full source identifiers (read-only) plus Main identifier and Sub-identifier 1..9 cells for bulk edit; clipboard copy/paste between cells works.
- DT tab: shows source object, displayed device tag, placement; target displayed DT editable (changes highlighted); new identifiers are added to the identifier table either alphabetically or at the end per user setting; Reset restores originals; Extras > Edit structures also here.
- Copy into a project with fewer structure levels: identifiers of levels that are "not available" in the target are dropped; "describing" levels are retained. Examples: into sequentially numbered project all identifiers are removed; into a project lacking location designation, that identifier is removed. If an identifying level becomes descriptive, page names may stop being unique, so the user should renumber.
**Acceptance:** Paste a page from a two-level project into a one-level one; the missing identifier is cleared.

### PAGE-020 Numbering pages `[core]`
**Shall:** Seized Schematic shall renumber selected pages by start number and increment, moving them in the project.
**Details:**
- Command from Home tab Page group or the Number button in structure adaptation.
- Fields: structure-oriented numbering (per structure identifier in DIN-type projects; inactive for sequentially numbered projects; off = continuous numbering), starting number, increment, keep interval (keeps the original spacing of selected pages, shifting them as a block; increment then disabled; e.g. pages 1,2,3,8 with start 2 become 2,3,4,9), keep text (do not overwrite alphabetic part of names, subpages too; off deletes the text part), subpages mode (retain; consecutive numbering restarting at 1 under each main page using the subpage character setting; convert to main pages and renumber), preview-of-result check box.
- Suggestion defaults: next free number, subpages auto incremented, group-wise in DIN projects.
- If no collision, renumber immediately; if collisions with existing pages occur, the preview dialog opens (PAGE-021).
**Acceptance:** Pages 1,2,3,8 with keep interval and start 2 become 2,3,4,9.

### PAGE-021 Numbering preview `[core]`
**Shall:** Seized Schematic shall display a side-by-side original/target table before applying a renumbering.
**Details:**
- Columns show original and target names with identifiers; target cells are editable.
- Cells whose values differ from the original are yellow; targets that would overwrite an existing page are marked with an asterisk and red background.
- OK is only accepted when no asterisks remain; otherwise edit or cancel and change start/increment or create subpages. Standard table context menu applies.
**Acceptance:** A colliding target shows red/asterisk and OK is refused.

### PAGE-022 Renaming pages `[core]`
**Shall:** Seized Schematic shall rename a single page in place from the tree.
**Details:** Context menu Rename; Enter confirms; description is unchanged. The navigator's Rename affects the page name only. Description and drawing number can also be edited directly in the list view.
**Acceptance:** Rename page 4 to 40; description is unchanged.

### PAGE-023 Editing page properties `[core]`
**Shall:** Seized Schematic shall edit properties of one or many selected pages through the properties dialog or list cells.
**Details:** When an identifying property such as function designation changes, all device tags on the page carrying that function designation are renamed accordingly. Multi-selection edits set the same value on all.
**Acceptance:** Change a page's function designation; device tags on it follow.

### PAGE-024 Project page settings `[core]`
**Shall:** Seized Schematic shall provide per-project defaults for page naming, plot frame, path numbering, default grids and page counting.
**Details:**
- Subpage character, min. length of page name (PAGE-005); default plot frame with a browse option for any directory.
- Path numbering (path areas of the plot frame; external-document pages never counted): page by page (restart at start value on every page); project by project (continuing across logic pages only); per structure identifier (grouped; inactive in sequential projects). With the latter two, adding pages prompts whether to renumber paths automatically. Extra options: only logic pages (others numbered per page), consider missing page numbers (reserve missing pages x paths in standard plot frame, e.g. 2 missing pages x 10 paths = 20 skipped designations), generate subnumbers for subpages (pages 1,1.A,2,2.A with 10 paths: 0..9, 0.A..9.A, 10..19, 10.A..19.A).
- Default grid per page-type group: electrical schematics 4 mm, fluid power schematic 2 mm, P&I diagram 2.5 mm, others 1 mm; used when creating a page with no page of the same type selected.
- Property used for "Number of pages / Page name per property" and the auto-run check box before table of contents (PAGE-006).
**Acceptance:** Project-by-project with 10 paths per page: page 2 starts at path 10.

### PAGE-025 Navigator context menu `[core]`
**Shall:** Seized Schematic shall offer a context menu on navigator items.
**Details:** Items: New; Open (tree); Open in new window; Close; Cut (tree; removes pages and copies to clipboard); Copy; Paste; Delete (with confirmation); Rename (tree); Number; Create page macro (saves selected pages as page macros); Insert page macro (choose macro; opens structure adaptation); List with preselection (tree); Select in tree (list); Edit in table (tabular editing of page and device properties); Properties (page dialog for pages, project properties for a project, own dialog for symbol/form/plot frame/outline); Project submenu (create, rename, open, close projects). Plus generic table menu entries by field type.
**Acceptance:** Right-click a page and see all items listed with tree/list restrictions.

### PAGE-026 Referenced file storage dialog `[ext]`
**Shall:** Seized Schematic shall let users copy files referenced by a project into the project folder.
**Details:**
- Reachable from master-data synchronisation ("store documents") and from the backup dialog.
- Table columns: file (external-document pages, hyperlinks, images used in project or master data such as symbols/forms/plot frames), reference type (document, stored under the project's DOC folder; image file, stored under its Images folder), modification date of the reference, modification date of the stored copy (empty if not stored), storage type (not stored / manually copied / automatically copied; read-only), and a copy check box.
- Copying a "not stored" or "automatically copied" file switches it to manually copied; copying a manually copied file asks to overwrite (updates it).
- Context menu: select all, deselect all.
**Acceptance:** Tick a not-stored image; it is copied to Images and becomes "manually copied".

### PAGE-027 DXF/DWG interface scope `[core]`
**Shall:** Seized Schematic shall exchange 2D drawing geometry with other CAD systems in DXF and DWG formats, without transferring electrical logic.
**Details:**
- Operations: export pages or whole project; import DXF/DWG files as graphics pages; insert a DXF/DWG drawing into an existing page (also in symbol, form and plot frame editors); create window macros from DXF/DWG files.
- Logic (device tags, cross-reference capability, symbol intelligence) is lost in the exchange; only graphics move. Optionally symbols, plot frames and standard forms are exported as CAD blocks carrying Seized Schematic properties as block attributes, or as flat graphics (PAGE-039).
- Elements not available in the supported CAD format versions are ignored; supported versions are selectable in the scheme (export tab).
- Export writes one file per page; inserted images are referenced, not embedded; external-document pages cannot be exported.
- Import is limited to two-dimensional content; one graphics page per file; referenced images are imported if the format is supported and the file exists.
- Drag and drop of files from the OS file manager onto the navigator imports pages; onto the editor inserts the graphic.
**Acceptance:** Export a page, re-import it; geometry matches and devices are plain graphics.

### PAGE-028 Exporting pages to DXF/DWG `[core]`
**Shall:** Seized Schematic shall export selected pages or the entire project to DXF or DWG files using a scheme.
**Details:**
- Start from File > Export > page > DXF/DWG with pages or the project selected.
- Dialog fields: source (read-only; project name or full page names), scheme (+ button to edit schemes), output directory (with path variable insertion), file name (only for a single page; if empty, derived from the scheme's naming mode), apply to entire project (extend a page selection to all pages).
- Multiple pages: names cannot be chosen; derived as consecutive numbers (next free number if files exist), page names, or composed properties.
- File type (DXF vs DWG) is part of the scheme.
**Acceptance:** Export 3 pages with "from page names" scheme; three files named after pages result.

### PAGE-029 Importing DXF/DWG as pages `[core]`
**Shall:** Seized Schematic shall import selected DXF/DWG files as new graphics pages.
**Details:**
- File chooser filters DXF, DWG, or both; multi-select; then import dialog (source, scheme), then the assign-pages dialog, then optionally the formatting dialog, then pages are created.
- Assign pages: per new page a row with Overwrite check box, identifier pickers, page name (editable; default from start page and increment), sheet number, and Number button for automatic naming.
- File order: as delivered by the chooser unless the scheme sorts numerically (non-numeric names appended alphanumerically) or alphanumerically (ASCII).
- Imported content goes onto a "graphics" page type in the project layer.
**Acceptance:** Import 3 files with start page 10, increment 5: pages 10, 15, 20.

### PAGE-030 Inserting DXF/DWG into pages and creating macros `[core]`
**Shall:** Seized Schematic shall place a DXF/DWG drawing into an open page or convert it to window macros.
**Details:**
- Insert into page: Insert tab > external > DXF/DWG; single file; scheme selection; optional formatting dialog; user positions the graphic with the mouse. Same in symbol and form/plot frame editors.
- Macro creation (master data > macros > generate automatically > from DXF/DWG): choose one or more files; the import dialog adds a Target directory field (path variables allowed); each file is stored as a window macro named after the original file.
- Import dialog fields: source (file name), scheme, target (macros only).
**Acceptance:** Create macros from two files; two window macros named after them exist in the target.

### PAGE-031 Import formatting `[core]`
**Shall:** Seized Schematic shall let users review and adjust scaling, position and drawing limits before DXF/DWG content is placed.
**Details:**
- Shown only if the scheme's "scaling dialog" option is on.
- Scaling mode: Automatic (factor computed whenever the drawing exceeds the plot frame; fields read-only), Manual (editable horizontal/vertical factors), None (factor 1, fixed).
- Position mode: Center (in plot frame), Bottom left (lower left at the plot frame's grid offset X/Y, normally its origin), Manual (lower-left coordinates typed).
- Fields: horizontal/vertical scaling, horizontal/vertical position, width/height (result values; typing them updates the scaling factors), drawing limits option (override automatic limits), keep aspect ratio (on: same factor both axes, edits to one limit adjust others; off: independent, distortion allowed), preview graphic in the chosen plot frame.
**Acceptance:** Switching to Manual and doubling scale doubles width and height shown.

### PAGE-032 DXF/DWG settings and schemes `[core]`
**Shall:** Seized Schematic shall store DXF/DWG options as named schemes edited in a tabbed dialog.
**Details:**
- Reachable from user settings (interfaces) and from the scheme button in export/import dialogs; a standard scheme exists. Scheme chooser plus toolbar to create/save/copy/delete schemes.
- Tabs: Export, Import, Layers, Colors, Fonts, Line types, Block definition, Block attribute. Layers, Colors, Fonts and Line types apply to both directions; Export/Import tabs hold direction-specific options; Block definition and Block attribute apply to export only.
**Acceptance:** Create a scheme, change line type map, reopen: it persists.

### PAGE-033 DXF/DWG export options tab `[core]`
**Shall:** Seized Schematic shall provide export options for filtering, naming, folders and AutoCAD resources.
**Details:**
- Page filter: pick a saved navigator filter; stored in the scheme; if it was deleted the export aborts with a message; "- Not activated -" disables.
- Output directory (path variables allowed).
- Generate file names: consecutive number (`<n>.dxf|dwg`), page names, or from properties (format dialog mixing page/project properties and free separators).
- Generate subdirectories: none (still creates a project-specific folder to avoid overwriting older exports), from page tree (a folder per structure identifier e.g. =A1), from properties (format dialog, with a directory-separator element for nesting).
- Line type file (AutoCAD pattern file, e.g. acad.lin, supplied by the user's CAD) and plot style file (named plot style table, user-supplied; colour-table files are not stored with a full path, so must be in the CAD's plot style folder; choosing a monochrome table only affects CAD display/print, not export colours).
- Copy image files to output directory: copies images into an Images subfolder and references them relatively; off: absolute paths.
- Also selects the target format version and DXF/DWG type.
**Acceptance:** "From page tree" export of =A1 pages produces an =A1 subfolder.

### PAGE-034 DXF/DWG import options tab `[core]`
**Shall:** Seized Schematic shall provide import options for sorting, page generation, frozen layers and scaling.
**Details:**
- Initial directory (path variables).
- Sorting for page assignment: numeric or alphanumeric.
- Generate pages: start page (1..99,999) and increment.
- Ignore frozen layers: on = elements on frozen layers are skipped; off = imported but the layers are hidden and locked.
- Scaling group: "Scaling dialog" option (show formatting dialog; specify how limits are found: from drawing header, from all coordinates (min/max), or from largest element after taking header); "Fixed scaling" option with horizontal/vertical factor (default 1) and lower-left position (default 0.00).
- Adapt page scale: for very large drawings (site plans); imports at 1:1 without scaling, centres in the plot frame, and sets the page scale to fit so line widths and dimensions are right. On by default in the standard scheme; must not be used when inserting into an existing page (scale cannot be changed); pages created this way should not be exported and re-imported because scalable text becomes too large.
**Acceptance:** Import a large site plan with adapt page scale; page scale changes and the plot frame holds it.

### PAGE-035 Layer mapping `[core]`
**Shall:** Seized Schematic shall map internal layers to CAD layer names for export and import.
**Details:**
- Table columns: internal layer name (chosen from layer management), description (read-only for standard layers), CAD name (defaults to the internal name, editable), and visible/print/locked flags copied from layer management (changes here do not affect an open project).
- An add-all button appends all project layers without overwriting existing mappings.
- Layers not listed pass through unchanged with an attempt to keep their properties (line width, font size...).
- Logical element recognition on import needs the DXF file to already use distinct layers.
**Acceptance:** Map symbol layer to "SYM"; exported file uses layer SYM.

### PAGE-036 Colour mapping `[core]`
**Shall:** Seized Schematic shall map internal colours to CAD colour numbers.
**Details:** Two-column table: internal colour (picked from palette) and CAD colour (e.g. black to 250). Unmapped colours use a default conversion; users should add an explicit row if the result is unsatisfactory.
**Acceptance:** Map black to 250; exported black elements carry colour 250.

### PAGE-037 Font mapping `[core]`
**Shall:** Seized Schematic shall map internal fonts to CAD fonts with a scaling factor.
**Details:** Columns: internal font (from the project's graphical font list), CAD font, scaling (e.g. font "0" to "Default" with 100).
**Acceptance:** Mapping applies scale factor in exported text height.

### PAGE-038 Line type mapping `[core]`
**Shall:** Seized Schematic shall map internal line types to CAD line types.
**Details:** Two columns (e.g. solid to Continuous). Line widths show correctly in the CAD only if its line-weight display is enabled.
**Acceptance:** Dashed lines export with the mapped CAD line type name.

### PAGE-039 Block definition on export `[ext]`
**Shall:** Seized Schematic shall control which objects become CAD blocks on export.
**Details:**
- Dynamic report areas of forms (dynamic and conditional) are exported as blocks; per area a name prefix is set (e.g. HEADER).
- Options: export invisible attributes; one block per placed symbol (off = flat graphics); block for plot frames; block for standard forms.
- In block mode Seized Schematic properties become extended block attributes.
**Acceptance:** With "block per symbol" off, no block references appear in the file.

### PAGE-040 Block attributes mapping `[ext]`
**Shall:** Seized Schematic shall let users rename exported attributes and give them input prompts.
**Details:**
- Left list of available properties (by element, grouped by category in the definition dialog); selecting one and moving it right opens the attribute definition dialog: category drop-down, attribute designation (name in CAD), command prompt.
- Right table columns: element, property, designation, command prompt.
- Properties not listed are still exported with default naming (all properties are exported).
**Acceptance:** Define designation "TAG" for device tag; exported attribute is named TAG.

### PAGE-041 Image export `[core]`
**Shall:** Seized Schematic shall render pages to raster image files.
**Details:**
- Formats: BMP, GIF, JPG, PNG, TIFF. One file per page; existing files are overwritten silently.
- Start from File > Export > page > Image file with pages/project selected (or the open page).
- Dialog: source (read-only), scheme (+ button), target directory (default from scheme, path variables), file name (single page only; else name = full page name e.g. =EB3+ET1/1.bmp), black-and-white output (all elements except images black on white; images keep colours; if off, "colour on white" scheme), invert white graphical elements (only with b/w; the five near-white palette entries 8, 255, 263, 264, 266 become black).
- Project export puts files in a sub-folder named after the project; this is also applied when no file name is given.
- Gray-scaling of embedded colour images requires a b/w printer driver (not an export function).
**Acceptance:** Export a project as TIFF; folder named after project with one TIFF per page.

### PAGE-042 Image export schemes `[core]`
**Shall:** Seized Schematic shall keep image export settings as company-wide schemes.
**Details:** Fields: scheme (create/save/copy/delete/import/export), description, target directory (path variables), file type, compression (levels depend on type), colour depth (bits per pixel: 1 = 2 colours, 4 = 16, 8 = 256 ...), width in pixels (height from the page aspect ratio, so all pages share the same width regardless of paper size). Settings in company settings and from the export dialog.
**Acceptance:** Set width 1000; A0 and A4 pages both export 1000 px wide.

### PAGE-043 PDF export concept and navigation `[core]`
**Shall:** Seized Schematic shall export projects to PDF while preserving bookmarks and logical links.
**Details:**
- One PDF per export regardless of page count; bookmarks jump to pages; links between related elements.
- Jumps: from reports (e.g. parts list) to the main function in the schematic by clicking the middle of the device tag; between device pages and schematic: click the full DT in a device page header to reach the main function; click the middle of a main function on a schematic to reach its device page; the References area of device pages links onward (e.g. to auxiliary functions).
- "Three-way" jumps (default) at each component: middle area on a main function goes to the device page; middle area on a cross-referenced auxiliary function goes to the main function; left area advances in the device's jump sequence; right area goes back. The sequence contains all representation types, placements and report entries in the order shown in the References area. Holding the mouse button temporarily shows the jump area.
- Jump targets blink in a short red frame; no frame if PDF/A or read-only is chosen.
- A reader of at least version 10 is required.
**Acceptance:** Click left area of a component; viewer moves to the next placement.

### PAGE-044 PDF device tree and device pages `[ext]`
**Shall:** Seized Schematic shall optionally generate device pages and a device tree in the PDF.
**Details:**
- Device tree mirrors the device navigator: bottom level are functions (click shows placement on the schematic); between function and displayed DT a representation-type level (multi-line, overview, ...). With "generate device pages" on, clicking a DT or representation type jumps to its device data page.
- Device page layout: header with full DT; then three areas: properties, part properties, references (representation types, placements, reports).
- Bookmark and fixed texts are multilingual.
**Acceptance:** Export with device pages; a device in the tree opens its page with all three areas.

### PAGE-045 PDF export procedure and dialog `[core]`
**Shall:** Seized Schematic shall provide a PDF export dialog that produces one file from selected pages and optionally 3D models.
**Details:**
- Fields: source (read-only), scheme (+ button), PDF file (path+name; initial default is the project's DOC folder with project name), output directory (path variables), output colour mode (colour = colour on white; black and white = all except images black; grayscale from white-scheme colours; invert white graphical elements when b/w), use print margins, 3D-model output option and its counterpart that adds pages carrying model views, apply to entire project, Settings menu (output languages, output size, print margins).
- 3D handling: "output 3D model" appears when invoked from the navigator or an open page; with model views on a page, linked 3D models are appended as extra document pages at the end; off = pages only. "Output pages with model views" appears when invoked from a 3D view or layout space navigator; adds pages showing views of the chosen models. Apply-to-project: pages selection extends to all pages; models selection to all models; to get both, the 3D check box must also be on.
- Large imported pages exported at original size can fail; break up inserted DXF blocks first so the page can be scaled.
**Acceptance:** Export 2 pages; one PDF with two pages and bookmarks.

### PAGE-046 PDF scheme: Export tab `[core]`
**Shall:** Seized Schematic shall store PDF export defaults in a scheme tab.
**Details:** Page filter (aborts if stored filter vanished), output directory, generate file names (from page names `<name>.PDF`, or from properties incl. layout space), generate subdirectories (none, from page tree, from properties with directory separator element), output mode colour / black-and-white / grayscale, use print margins (blank border produced; off may leave no punch-hole margin).
**Acceptance:** Scheme with "from page tree" yields folder per top structure identifier.

### PAGE-047 PDF scheme: General tab `[core]`
**Shall:** Seized Schematic shall provide general PDF behavior options.
**Details:**
- Use zoom + zoom level (mm height of the shown section, e.g. 20 mm = strong magnification; off = whole page shown on jump).
- Simplified jump function (only simple jumps, smaller file; off = three-way jumps).
- Quick web display (linearised; first page displays while loading).
- Read-only (non-editable PDF; no red jump frames); disabled when PDF/A is on.
- Copy externally linked documents to the output directory (documents outside project and default document folder; off = ignored).
- Archiving format PDF/A-1b (long-term storage; models and linked documents ignored; no red frame, no jump tooltips); disabled when read-only is on.
- Page tree sorted by structure identifier or by page type.
- Texts-in-PDF table: names of bookmark labels and fixed terms (page type names, area names), editable in the name column, multilingual; output in the PDF output language, falling back to the first available language.
**Acceptance:** Enable PDF/A; read-only option is disabled.

### PAGE-048 PDF scheme: Device pages tab `[ext]`
**Shall:** Seized Schematic shall configure device page generation.
**Details:** Generate device pages (off = tree only); device filter table on object properties, rows AND-combined, to include/exclude devices (e.g. only cables); areas table (device properties, part properties, references) each with enable box and move up/down ordering; options to output references to function representations and to reports.
**Acceptance:** Disable part properties area; PDF device pages omit it.

### PAGE-049 PDF scheme: Device/Part properties tabs `[ext]`
**Shall:** Seized Schematic shall let users choose and name the properties printed on device pages.
**Details:** Available only when device pages are on. Table of property and editable multilingual name, in output order. Empty, zero-valued or inapplicable properties are omitted. Part properties tab only: break up assemblies and break up modules (each with include-supplemental-parts), and "up to level" number of hierarchy levels to resolve.
**Acceptance:** A device with empty comment omits that line.

### PAGE-050 PDF output languages `[ext]`
**Shall:** Seized Schematic shall choose which languages are output in the PDF.
**Details:** Options: project (display) languages, or alternative languages chosen from the project's translation languages (display setting then ignored). List toolbar: new, delete, move up/down for order. Empty alternative list falls back to the project display language. Available as project setting and from the export dialog.
**Acceptance:** Alternative list [German, English] outputs texts in that order.

### PAGE-051 Print margins (print and PDF) `[core]`
**Shall:** Seized Schematic shall provide shared margin settings used by printing and PDF export.
**Details:** Left/right/top/bottom no-print zones (mm or inch per project units) and print position (drop-down). Edits in the PDF dialog also update the print settings and vice versa.
**Acceptance:** Set left margin 20 mm in PDF dialog; print settings show 20 mm.

### PAGE-052 PDF output size and paper formats `[core]`
**Shall:** Seized Schematic shall output PDF pages at original size or scaled to a chosen paper format.
**Details:**
- Original size (default): paper format from the page's plot frame.
- Scale to page: keeps aspect ratio, no rotation; width/height shown in the user's unit and overridable; a format chooser sets them. A portrait target with a landscape page scales the page down (A4 portrait target, A4 landscape page -> effectively A5).
- Formats: A0 841x1189, A1 594x841, A2 420x594, A3 297x420, A4 210x297, A5 148x210 mm; ANSI A 8.5x11, B 11x17, C 17x22, D 22x34, E 34x44 in (mm: 216x279, 279x432, 432x559, 559x864, 864x1118).
- Also in workstation graphical-editing settings.
**Acceptance:** Scale to A3 on an A4 page doubles linear size to fit.

### PAGE-053 Printing principles `[core]`
**Shall:** Seized Schematic shall print through the operating system printer drivers with settings to normalise output.
**Details:**
- Differences between printers (fonts, printable margins) are expected; settings and preview compensate.
- A common failure is printing a larger-format frame on smaller paper, shifting punch holes; also terminal diagrams may print upside down; preview shows paper size, printable area and positioning.
- Reverse print order is implemented internally because not all printers support it.
- Scaling to the printer's output format with optional aspect-ratio retention, or disabled for exact scale (graphics, mounting drawings).
- Colour: default black and white (all but images black on white); colour mode uses "colour on white" regardless of screen scheme; colour printed to a b/w printer is grayed by the driver.
- External documents: see PAGE-056.
**Acceptance:** Preview shows margins and offset consistent with output.

### PAGE-054 Print dialog `[core]`
**Shall:** Seized Schematic shall print project pages, and also libraries of symbols, macro projects, plot frames and forms, from a print view with preview.
**Details:**
- Printer group: choose installed printer (status, type, location, comment from OS), Properties opens the OS printer dialog.
- Pages: current page (from editor), marked (selected in navigator; if project is selected with an active filter only filtered pages), entire project (ignores filter), changed pages only (pages with automatic modification date newer than last print date; unchanged ones are excluded from preview).
- Copies: quantity, collate (only with >1 copy; sets one after another), reverse print order, print to file (produces a .PRN file for later printing or PDF creation).
- Scope of printing (see PAGE-056), Settings button (PAGE-055).
- Preview: right pane matches output including paper position, uses colour or b/w as set, shows only printed pages, total page count, current page name, and a field to browse or jump.
- Printing can run in the background while another application instance works on another project.
**Acceptance:** Select "changed pages only" after editing one page; only that page is previewed.

### PAGE-055 Print settings `[core]`
**Shall:** Seized Schematic shall provide print size, margins, position and colour options.
**Details:**
- Print size: print to scale 1:1 (uses plot frame scale; oversize content is cropped) with sub-option "to page scale" (honour each page's scale) and horizontal/vertical adjustment factors (default 1, e.g. a 200 mm line printing 199 mm needs 200/199 = 1.00502); scale to page (fill paper) with keep aspect ratio (off = stretch to cover).
- Print margins: left/right/top/bottom no-print area in project units (mm/in); they apply to the printer's printable area, not the physical paper edge. Print position drop-down.
- Print in black and white (default on; images keep original colours) and invert white graphical elements (only with b/w; same five near-white palette entries to black).
- Also reachable from workstation settings.
**Acceptance:** Factor 1.00502 vertically brings a 199 mm line to 200 mm.

### PAGE-056 External and attached document printing `[core]`
**Shall:** Seized Schematic shall print external-document pages and linked (attached) documents.
**Details:**
- External-document pages: the associated application is launched with a print command; reverse order, copies and collate have no effect; no plot frame; page numbers not advanced; not in preview; always printed last as separate jobs, after all other documents even across projects.
- Attached documents are files linked by hyperlinks on schematic pages or entered at parts; must be on an accessible local or network drive. They print only when scope includes them.
- Scope: only project/page; only attached documents (those linked on the selected pages); project/page and attached documents.
- "Select attached documents" dialog lists every linked document with columns document (path), page/part (page names or part numbers, comma-separated if multiple), print check box (all on by default). Not considered: external-document pages (printed as pages), documents linked on report pages (already covered via parts), http-linked documents. Context menu as standard tables.
- Procedure: choose scope, open selection dialog, untick unwanted, OK, choose printer, number of copies, Print.
**Acceptance:** Scope "only attached documents" prints the ticked files and ignores http links.
