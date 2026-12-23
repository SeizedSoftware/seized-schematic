# Macros, Placeholder Objects and Project Options

## Overview
This area covers reusable schematic building blocks (macros), the authoring environment for them (macro projects, macro boxes, the macro navigator, automatic macro generation and update), parameterisation of macros through placeholder objects with value sets, and project options, which let one project carry several machine variants that are switched on and off as groups. Macros let a designer capture a schematic cut-out, a set of pages or a 3D arrangement once and reuse it with different data, parts and standards. Project options let a single master project be tailored to a concrete order without redrawing. Both features sit on top of the graphical editor, the page/layout-space model, the navigator framework, the parts database, reporting and revision control.

## Concepts and data model

### Macro kinds and files
| Kind | Content | Default file extension | Notes |
|---|---|---|---|
| Window macro | A rectangular cut-out of a page (objects and graphics) | `.opwm` | Default when a name has no extension |
| Symbol macro | Same capture mechanism, flagged as a symbol-style macro | `.opsm` | Requested by giving the extension explicitly |
| Page macro | One or more whole pages | `.oppm` | No macro box; data held in page properties |
| 3D macro | Content of a layout space (3D mounting layout) | `.opwm` / `.opsm` | Prepared in a layout space; representation type is 3D mounting layout |

- A macro file may contain several **representation types** and, per representation type, up to 26 **variants** (designated by letters, default "A").
- A macro stores: name, version, source project, description, source/reference. Source project is set automatically to the project where the macro was authored; version and source/reference are editable only in a macro project and stay empty for macros made directly in a schematic project.
- Every macro also holds page data so a window/symbol macro can be inserted as a page macro; if a macro is inserted as a cut-out into an existing page, the stored page is ignored.
- Function definitions, symbols, parts, forms and plot frames are **not** embedded; only references (source and number/name) are stored. If a referenced item is missing in the target project the macro may not render; the user can synchronise/complete project master data from the central master data.
- An image preview is stored with each macro.
- A macro has a **handle**: the point that is attached to the cursor during insertion (default: top-left of the captured area).

### Representation types (macro classification)
Multi-line, Multi-line fluid power, Overview, Pair cross-reference, Single-line, Topology, P&I diagram, Functional (operational sequence), Graphic (only graphic components; excluded from reports, check runs, cross-reference creation and not usable as targets), Part placement (mounting panel), Panel layout, 3D mounting layout, Pre-planning, Function overview (fluid power). The representation type is organisational only (sorting, filtering, grouping in navigators); functions inside a macro keep their own representation types. When a function exists in several representation types with differing common properties, the representation-type order decides which values reports and global editing use.

### Macro box
A rectangle (or polyline) on a project page of a macro project that delimits the objects of one prepared macro and carries its metadata.

| Attribute | Type / values | Notes |
|---|---|---|
| Type of usage | enum: Not specified, Defining, Referencing, Subordinate | Controls whether generate and/or update are allowed |
| Name | text with optional path and extension | Becomes the macro file name; mandatory for generation |
| Representation type | enum (above) | Default derived from content |
| Variant | letter A..Z | Default A |
| Version | free text | Customer-defined; not an application version |
| Source project | text | Auto-filled at generation |
| Source / reference | free text | e.g. origin catalogue |
| Description | text | Shown as comment on insertion |
| Manual object assignment | bool | Objects explicitly assigned instead of spatial containment |
| Generate protected group on insertion | bool | |
| Also insert macro box | enum: Yes / No / From project settings | |
| Take connection point designations into account | enum: Yes / No / From user settings | |
| Handle active, X, Y | bool, coordinates | |
| Ignore macro box when inserting on mounting panel | bool (read-only transfer property) | |
| Company standard / Standard | text (set at generation) | Macro-box properties usable as columns |

Type of usage semantics:
| Value | Generate | Update | Typical use |
|---|---|---|---|
| Not specified | yes | yes | Legacy/compatibility |
| Defining | yes | no | Prepared macro in a macro project |
| Referencing | no | yes | Placed macro in a schematic (or inner box of nested macro) |
| Subordinate | no | no | Deeply nested inner boxes |

### Placeholder object
A named parameter holder, drawn as an "anchor" symbol on a page (or an invisible anchor element in a layout space), that references a set of objects (functions, part placements, graphics, and also the page/layout space and the project) and a chosen set of their properties. Properties are bound to **variables**; the placeholder stores one or more **value sets** assigning a value to every variable.
- Name: identifying, not multilingual. Description: multilingual.
- Variable token syntax: `<name>`; several tokens and literal text may be concatenated (`A<X>:<Y>B`). Literal `<` or `>` are written doubled. Names may not contain these characters; recommended: letters/underscore first, then digits.
- Optional width suffix inside the token: `<name [n]>` inserts a line break at n characters; `<name [n,0]>` hard break after n characters; `<name [n,1]>` break after n characters at the next word end.
- Syntax is validated on entry; malformed tokens are reported.
- Layers are addressed internally by numeric ID (standard layers carry the ID in their name; user layers start at 1000), usable when assigning layers through placeholders.

### Project option structure
Project options group (optional, exclusive set) > Project option (switchable) > Section (selection of objects) > Placeholder objects (visible under active options). Group and option names are single-language identifiers; descriptions are multilingual and shown in parentheses after the name by default. A section holds either pages or functions/layout objects, never both. Groupings (device groups etc.) are included in a section only if fully selected.

## Requirements

### MAC-001 Macro kinds, files and variants `[core]`
**Shall:** Seized Schematic shall support window, symbol, page and 3D macros as files that can hold multiple representation types and up to 26 variants each.
**Details:**
- Extensions: window `.opwm`, symbol `.opsm`, page `.oppm`; 3D macros use `.opwm`/`.opsm` and get representation type "3D mounting layout" automatically.
- Variants are designated by letters A to Z, default A; angle or other variants are not derived automatically, the user builds each on project pages and saves them under the same name with different variant letters.
- Saving an existing name+variant asks for overwrite confirmation.
- The representation-type list in the data model is available for window/symbol macros; page and pre-planning macros have no selectable representation type or variant.
- A macro carries name, version, source project, description, source/reference, an embedded preview image, a handle position and page data (so window/symbol macros can also be inserted as page macros).
- Referenced master data (function definitions, symbols, parts, forms, plot frames) is stored by reference only; missing items in the target project must be resolvable by synchronising/completing the project's master data from central master data.
**Acceptance:** Save a window macro as variants A and B under one name; the file lists both; re-saving variant A prompts for overwrite.

### MAC-002 Macro projects `[core]`
**Shall:** Seized Schematic shall provide a project type "macro project" used to author and automatically generate macros, distinct from a schematic project.
**Details:**
- The project type is a project property (values: schematic project, macro project); it can be changed on an existing project, converting a schematic project holding prepared cut-outs into a macro project and back.
- Macro-project-only functions: group device, drilling-pattern frames, insert macro box, generate macros, prepare macros for automatic generation, create drilling patterns/outlines from graphic pages, assign all macro objects to a placeholder object. Schematic-project-only: delete placement, global editing.
- Reduced logic: no cross-page connections, no unplaced-function generation, no global editing.
- Connections are generated only where source and target lie on the same page; interruption points count as targets; bundle and net connections are not generated. Auto-connecting lines and potential tracking are highlighted in the configured colours; connections refresh automatically when switching project type.
- Project-specific display setting "representation in macro projects" controls separately for block properties and cross-references whether they are hidden or shown as name or value. Recommend hiding them when macros have multiple variants.
- Project setting "Insert macros referencing": when on, existing window/symbol macros inserted into a macro project are inserted as references (updatable, little editable; intended for nested boxes); when off they are inserted unchanged and remain freely editable.
**Acceptance:** Switch a project's type to macro project; the insert-macro-box command appears and bundle connections stop being generated.

### MAC-003 Macro box principle and type of usage `[core]`
**Shall:** Seized Schematic shall let users define macro boxes in macro projects that delimit the content and metadata of macros to be generated, with a type of usage controlling generation and update.
**Details:**
- Macro boxes cannot be inserted manually in a schematic project, but a box is stored in macros generated from a cut-out and can be inserted along with the macro (see MAC-006).
- Page macros have no macro box; their name/description/version etc. live in page properties (Page and Macro definition tabs, category "Macro"); the Macro definition tab is hidden in schematic projects.
- Type of usage defaults to Defining when a box is created in a macro project; automatic generation stores it so that generated macros, once inserted into a schematic or macro project, become Referencing. No further automatic change occurs (not even when the project type changes).
- Nested boxes: insert the finished inner macro (it becomes Referencing) and draw the outer box (Defining). For deeper nesting use Subordinate; Subordinate boxes are ignored by automatic generation and by update of outer boxes. A Subordinate box selected explicitly can still be updated manually after a confirmation query.
- Page and 3D macros get the usage automatically: Defining in macro projects, Referencing in schematic projects.
- Conversion of legacy projects: prepared macros in macro projects become Defining, inserted macros in schematic projects become Referencing; nested boxes are interpreted from geometry (schematic: inner = Subordinate; macro project: outer Defining, inner Referencing, deeper Subordinate). Ambiguous geometry (overlapping outlines) may mis-assign.
- Boxes live on different layers by usage (one for Subordinate/Not specified, one for Defining, one for Referencing) so they can be styled separately.
- A check-run message verifies correct use of the type of usage.
- Macros with the same type of usage are grouped under one hierarchy level in the macro navigator, each with its own icon.
**Acceptance:** Draw an outer box around an inserted macro with "Insert macros referencing" on; inner = Referencing, outer = Defining; generating the outer macro skips nothing, while marking inner as Subordinate excludes it from update-all.

### MAC-004 Inserting macro boxes with macros and protected groups `[core]`
**Shall:** Seized Schematic shall allow macro boxes and protected groups to be controlled per macro and per project when macros are inserted.
**Details:**
- Per-box "Also insert macro box" (Yes/No/From project settings); the project setting "Also insert macro boxes" applies only when the box says "From project settings". The box-level value takes precedence. The setting also applies when a device with a stored macro is inserted.
- Macro boxes must be present in a schematic for the macro navigator to list and update inserted macros.
- Project compression offers removal of all inserted macro boxes (under removing placed functions) and removal of protected groups (grouping removed, contents kept).
- Protected group: on insertion the macro is created as a group whose components keep editable properties but cannot be graphically changed or ungrouped. Generated at insertion if "Generate protected group during insertion" is set on the box; configurable only when the type of usage is Defining or Not specified. Unlike element/device groups, the group cannot be bypassed temporarily with a modifier key or by turning off "consider groupings".
**Acceptance:** Insert a macro prepared with protected group; attempt to move one symbol: refused; compress with remove protected groups: symbols remain, grouping gone.

### MAC-005 Macro box tab `[core]`
**Shall:** Seized Schematic shall provide a "Macro box" property tab for editing a macro box's identity and metadata.
**Details:**
- Fields: Type of usage; Name (with optional path, extension chooses window vs symbol; popup "Insert path variable" opens a path-variable chooser); Representation type; Variant (default A); Version; Source project (pre-filled at generation); Source / reference; Description; Manual object assignment checkbox (when cleared, the original spatial assignment is restored; when set, the user must assign objects explicitly via the box command).
- Variant creation from a macro project: create each variant on project pages, give each its own box with identical Name and different Variant.
- Most fields are editable only in a macro project when type of usage is Defining or Not specified; in schematic projects, or for Referencing/Subordinate, they are display-only.
- Name and Description of the first row of the Macro definition tab are kept synchronised with these fields.
- A macro cannot be generated without a name.
**Acceptance:** Set Subordinate on a box: all fields except type of usage become read-only.

### MAC-006 Macro box Settings tab and handle `[core]`
**Shall:** Seized Schematic shall provide per-box insertion settings and a configurable handle.
**Details:**
- Generate protected group during insertion (checkbox).
- Also insert macro box (Yes / No / From project settings).
- Take connection point designations into account (Yes / No / From user settings): decides if connection point designations must match in addition to function definitions when assigning functions to a device (e.g. complex devices). Also governs updates: Yes copies designations from the macro file into placed macros; No keeps those in the schematic. The "Keep device tag only" update option overrides it (all logical data except device tags is transferred regardless).
- Handle group: "Active" checkbox enables X and Y fields (initialised to default top-left position) and shows a handle symbol on the page; clearing it hides the handle and disables entry; re-activating resets to default position. In schematic projects only the handle can be set.
- Handle can be repositioned graphically ("Move handle": pick the point with a click); the position is stored in generated macros.
**Acceptance:** Activate handle, set X/Y, generate macro, insert it: cursor holds the macro at that point.

### MAC-007 Macro definition tab (one box, many macros) `[core]`
**Shall:** Seized Schematic shall let one macro box, page or layout space be assigned to several macro names so identical content is stored in several macros.
**Details:**
- Table columns: Macro name (optional path, picker, path variable insertion) and Macro description.
- Row 1 is the primary macro and is synchronised with the box's name/description (or page properties).
- An extension is needed only to request `.opsm`; defaults are `.opwm` (window and 3D) and `.oppm` (page).
- Tab hidden for Referencing/Subordinate boxes and in schematic projects.
**Acceptance:** Two rows with different names generate two files with identical content.

### MAC-008 Automatic macro generation `[core]`
**Shall:** Seized Schematic shall generate macro files in batch from prepared macros in a macro project.
**Details:**
- Window/symbol: insert boxes (repeatable until cancelled), set Name (required) and other box data, run "Generate automatically". Boxes may be drawn as polylines using a dedicated symbol, finishing with a "complete polyline" action.
- Page macros: set the macro name (and version etc.) in the properties of one or more pages; pages sharing the same macro name form a multi-page macro.
- Dialog option "Overwrite existing macros" for files already in the target directory. Files go to the configured macro directory; results appear in the system messages.
- The navigator popup can generate only the current selection.
- Per-project "Standard for generating schematic macros" values are stored on each generated schematic macro (see MAC-012).
- Prepare for automatic generation (dialog): "Group macro boxes and associated objects" (creates a device group when the content qualifies), "Group page macros", "Activate handles" (sets default handle where missing, preventing unwanted shifting after later graphic changes). Applies to selection of project, page macros or prepared macros.
**Acceptance:** Two boxes, "a" for a window macro and "b" for a symbol macro, yield a window macro file a and a symbol macro file b in the directory; running again without overwrite leaves existing files untouched and logs it.

### MAC-009 Macro box context actions `[core]`
**Shall:** Seized Schematic shall offer context actions on macro boxes to re-save, select, reassign and re-handle macros.
**Details:**
- **Create macro:** after editing placed macro objects (symbol swap, data change, new value set), re-save the macro from its box; the Save as dialog opens with name and variant preset; overwrite must be confirmed twice (dialog and variant-exists prompt).
- **Select associated objects:** selects all objects belonging to the box, allowing copy, move or table editing.
- **Assign objects to macro box:** selected objects (inside or outside the outline, with some inside excluded) become the box's content; sets Manual object assignment. **Discard manual assignment** (also on multi-selection) or clearing the checkbox restores spatial assignment.
- **Move handle:** see MAC-006.
**Acceptance:** Assign an outside object to a box; "select associated objects" includes it; discard restores the earlier set.

### MAC-010 Update macros and exchange macro variant `[core]`
**Shall:** Seized Schematic shall update placed macros from their macro files and swap a placed macro for another variant of the same macro.
**Details:**
- Update: allowed for boxes with usage Referencing or Not specified; from a single box (popup) or from the navigator for a whole project or multiple macros. The macro file is looked up in the macro directory; the variant/representation type is resolved and the placed macro updated per the chosen scheme. Errors go to system messages. Subordinate boxes are skipped in bulk operations.
- Properties transferred from the revised macro box: name, representation type, variant, version, source project, source/reference, description, manual object assignment, and the "ignore macro box when inserting on mounting panel" flag.
- Exchange variant: requires Referencing/Not specified and at least two variants; dialog has a scheme selector and Variant drop-down with live graphic preview; the chosen variant replaces the placed one with objects re-mapped.
- Re-mapping uses function definitions by default or position when "graphical assignment" is on. A unique "Macro ID" property on objects gives deterministic mapping (essential on P&I pages with many similar valves/loops).
- Settings schemes (dialog "Settings: Update macros / Exchange macro variant", also in project settings): scheme selector with toolbar for create/edit/delete; options: *Perform assignment preferably graphically* (match by position; allows swapping e.g. terminal for plug while keeping device tag; falls back to nearest graphical suitable function), *Keep DT only* (also transfers connection point designations, symbols, parts; only device tags including those of interruption points survive; default transfers graphics/formatting/property arrangements but keeps logical data), *Assign value sets again* (re-applies the last-selected value sets from the project when the previous ones cannot be retained).
**Acceptance:** Exchange variant A for B on a placed macro; device tags unchanged, symbols follow variant B; with a unique Macro ID the mapping is stable.

### MAC-011 Macro navigator `[core]`
**Shall:** Seized Schematic shall provide a macro navigator listing macros of a project in a tree and a list.
**Details:**
- Macro project: shows all representation types and variants to be written for each prepared macro. Schematic project: only inserted representation types/variants (requires macro boxes to be inserted).
- Tree: project (top level, shown only when several projects are open) > type-of-usage group > directory folders per the macro path > macro > representation type (page type for page macros, layout space for 3D macros, with representation type "3D mounting layout") > variant > placeholder objects (graphical order; small anchor icon for placeholders in inner boxes). Macros without a name sit under "Without name" (separate node for pages that have neither name nor box). Icons distinguish directory, usage kinds, window/symbol/page macro, representation type, 3D, variant, placeholder, project.
- List: columns macro type, name, representation type, variant, description, file name; blockwise editing in macro projects only (read-only in schematic projects); placeholders are not listed (one-object editing). Extra column "Macro: Directory" is editable (F2, copy/paste to many rows).
- Selecting a macro shows its page/layout space in the preview; selection can be synchronised with the editor.
- Filter drop-down (create/edit/delete/copy/export/import via filter dialog; "not activated" entry; popup Deactivate/Activate last filter), quick-input rows per filter criterion.
- Popup actions: New (macro project, tree only): page macro (new page), 3D macro (new layout space), window macro on new page, window macro on current page (data inherited from the selected level); Delete (selected, or whole subtree in tree); Generate macros automatically (macro projects); Update macros; Exchange macro variant (Referencing/Not specified); Assign value set (tree); Select associated objects (tree); Go to (graphic); Insert into search results list; List with preselection (tree); Select in tree (list); Edit in table; Properties (opens the matching dialog, e.g. macro box dialog).
- Open via Master data tab or View > Navigators.
**Acceptance:** In a macro project, a macro with variants A and B shows two variant nodes; setting a filter on representation type limits both tree and list and generation of "selection".

### MAC-012 Standard-aware schematic macros `[core]`
**Shall:** Seized Schematic shall select among several schematic macros stored on a part according to preferred company standard or standard.
**Details:**
- Parts carry separate schematic-macro references for: GB/CCC, GOST, IEC, NFPA (inch), NFPA (mm), company standard, plus a general schematic macro.
- Project setting "Preferred standards for inserting schematic macros" (company standard and/or standard). Resolution order on insert/placement (insert center, navigators placing devices): company-standard macro, then standard macro, then general macro. Does not apply to placing mechanical devices in 2D panel layout / 3D mounting layout.
- Insert center filtering: with a preferred (company) standard set, show macros of that standard plus those with no standard; with none set, show all. Active filter is flagged in the title bar by a percent sign and the standard name.
- Project setting "Standard for generating schematic macros" writes the standard/company standard to every generated schematic macro box (properties "Macro: Company standard" / "Macro: Standard"), usable as columns in macro navigator, insert center, or property arrangements; empty or "No standard" in macro projects until generation.
**Acceptance:** Part with IEC and NFPA-inch macros, preferred standard NFPA inch: placing the part inserts the NFPA macro; with none set the general one.

### MAC-013 Creating macros manually (Save as) `[core]`
**Shall:** Seized Schematic shall save selected objects, an area or pages as a macro through a Save as dialog.
**Details:**
- Window/symbol: selection by rectangle or Ctrl-click, or choose the command first and select afterwards. Page macros: from the page navigator (non-consecutive pages allowed) or the open page (consecutive pages only).
- Fields: Directory (default shown); File name (the last used name, directory, variant etc. preset for the same macro type); Representation type (not for page/pre-planning macros; preset from selection); Variant (not for page/pre-planning; default A; overwrite prompt); Description; To page scale (not for page/pre-planning): when on, the macro keeps its apparent size on pages of any scale; when off it is scaled by the page scale; Number of pages (page macros: default 1, editable only when at most one page was selected; pages are written starting at the selected one); Extras menu: Define handle (dialog hides, click point, dialog returns; may be repeated, handle shown by a symbol) and Assign parts data.
- File `<name>.opwm` / `.opsm` / `.oppm`. Existing name asks overwrite. A box matching the cut-out is stored. Pre-planning macros can be created from the pre-planning module with the same dialog.
- Drag and drop of selected pages (with Shift) to the file manager creates a page macro.
**Acceptance:** Save pages 1-3 as a page macro with number of pages 3; inserting yields three pages.

### MAC-014 Parts data assignment for macros `[core]`
**Shall:** Seized Schematic shall let users bind part data or formatted values to properties of macro objects at macro creation or in a macro box.
**Details:**
- Available from Save as > Extras > Assign parts data, and as a "Parts data assignment" tab on macro boxes.
- On inserting a device with an assigned macro, part properties (including free properties) are copied into object properties; entering a part number selects and stores the part but its data is not re-copied onto the function. If both a placeholder variable and a parts-data assignment target the same property, the parts-data assignment wins when inserting a device.
- Controls: Category drop-down (property class); tree table Property (object > property), Current value, Assignment (editable; "..." opens the Format dialog to build the value from format elements; cut/copy/paste checked for property compatibility; Delete clears entry); Delete object removes an object and all its assignments after confirmation; checkbox "Only display properties with value in Assignment column".
- Format sub-dialog for a parts-data element: Category (lists properties not yet formatted), Minimum number of digits (positive integer; shorter values left-padded with the filler; 0 = variable width), Filler character.
**Acceptance:** Assign part description to a function's text; inserting the device fills the text from the part; a placeholder variable on the same property is overridden.

### MAC-015 Inserting macros `[core]`
**Shall:** Seized Schematic shall insert window, symbol and page macros from the insert center, file picker or drag and drop.
**Details:**
- Window/symbol: choose from folder tree; variants appear as tiles (variant icon on the macro tile). Macro attaches to the cursor, repeated clicks insert repeatedly, Esc/cancel ends. Axis lock: Y key = horizontal move only, X key = vertical only, both = fixed at origin; holding Ctrl and circling the cursor cycles variants; last used macro is preselected next time.
- Macros are broken up into ordinary objects on insertion; data stays changeable through placeholder objects.
- If the macro has value sets and the user setting is on, the Select value set dialog opens (per placeholder). If device tags are present and project numbering "on insertion of macros and copies" is "with prompt", the insertion-mode dialog opens.
- Macro box inserted along per MAC-004.
- Page macros: command from page menu or page navigator; file picker supports multi-select and filtering on page/window/symbol macro types; for each macro an "adapt structure" dialog places the new pages in the structure (then behaves like page copying: create or overwrite pages). Picker preview shows source project, description (first page only if multiple), page count. Value set dialog opens for page-macro placeholders when the corresponding user setting is on. Page property "Macro: inserted by" records the user for manual insertion.
- Drag and drop of macro files into editor or page navigator inserts them (multi-select for page macros).
**Acceptance:** Drag three .oppm files onto the page navigator: three adapt-structure prompts, three page sets created.

### MAC-016 Macros from DXF / DWG `[ext]`
**Shall:** Seized Schematic shall convert DXF and DWG files into window macros.
**Details:**
- Select one or more files, then in an import dialog choose an import scheme and target directory (default: the company-code subfolder of the macro directory).
- Output is `<original_name>.opwm`; the insert preview labels the source kind ("DXF" or "DWG").
**Acceptance:** Importing part.dxf yields a window macro "part" listed with a DXF label.

### MAC-017 Placeholder object model and variable syntax `[core]`
**Shall:** Seized Schematic shall support placeholder objects whose property values are driven by validated variables.
**Details:** See the data model for token grammar, doubling of angle brackets, optional width and break mode, free literal text between tokens, name validation, and layer-ID addressing. Fixed values may also be entered instead of variables.
**Acceptance:** `A<P1>:<P2>B` with P1=11, P2=22 evaluates to `A11:22B`; `<Text [5,1]>` wraps at word ends near 5 chars; an unbalanced `<` raises an error.

### MAC-018 Creating placeholder objects `[core]`
**Shall:** Seized Schematic shall create placeholder objects on pages or in layout spaces from a selected set of objects.
**Details:**
- Command available in graphical editor and layout space; select an area; a properties dialog with Placeholder object and Settings tabs opens.
- Flow: name it; on Assignment tab the table first lists objects without properties; with an object selected, add properties via the "New" button; optional "Hide objects without selected properties"; on Values tab create variables (by popup "New variable", with name validation) and value sets ("New value set"; name in the second row, values below; Modifiable flag per variable); back on Assignment, bind a variable to a property with "Select variable" (inserted as `<name>`). A variable can alternatively be typed directly in the Variable column and then appears as a column on the Values tab.
- Result: anchor symbol placed top-left of the selected area on pages (visibility controlled through a layer setting); in layout spaces an invisible element shown in the layout-space navigator with an anchor icon, optionally shown or hidden in graphics.
- Value selection: where a property has predefined values (part numbers 1-50, function definition category/group/definition, connection colour/number, structure identifiers) the Values cell offers a drop-down or selection dialog.
- Multi-selection block edit is possible when all selected placeholders share the same variable names and value-set names (edit name, description, variables and value sets together; new variable/value set added to all); otherwise only name and description are editable.
- Compression can remove placeholder objects (under removing placed functions).
**Acceptance:** Create a placeholder with variable `<Txt>` bound to a text property and two value sets; both sets appear on the Values tab and anchor appears on the page.

### MAC-019 Placeholder object tab: Assignment and Values `[core]`
**Shall:** Seized Schematic shall provide a Placeholder object tab with Assignment and Values sub-tabs for configuring assignments and value sets.
**Details:**
- Header: Name (identifying, not multilingual), Description (multilingual; the navigator displays "name (description)"), "Enlarge section" checkbox for the preview (anchor in red, associated objects belonging to the selected row in black).
- Assignment: tree table Property (objects then properties; tree opens to the selected property), Current value, Variable (variables or fixed values). Selecting rows updates the preview. Popup: Select variable, Adopt variables (scans current values for valid `<...>` tokens and copies them into Variable), Delete object (with confirmation, removes object with its properties/values/variables). "Hide objects without selected properties" (default off, not persisted). Pasting values into Variable wraps them in `<>` and creates the variable (not for multilingual fields).
- Placeholder scope includes the page/layout space and the project itself, so project and page properties can be parameterised.
- Format properties of graphics (line thickness, colour, invisible, line type) and of structure/device boxes and cable definition lines (via their graphic sub-level) can be bound to variables, enabling value sets that hide shapes or recolour them. The symbol property of functions can be bound; its value cell opens symbol selection so a value set can swap symbols.
- Values: table with Variable column, one column per value set (name in second header row, defaults to a running number), Modifiable column. Buttons: new/delete variable or value set; arrows reorder. Automatic sort by header double-click disables manual moving until "Save sorting" (restored next open); the value-set-name row is unaffected by sorting.
- Popup: New variable, Delete unused variables (confirm), New value set, Delete value set (confirm, when a set is selected), Read in current values (copies the Assignment tab current values into the selected set), Assign value set (applies it to the objects), Save sorting.
**Acceptance:** Delete unused variables removes only variables not bound on Assignment; Read in current values fills a new set from live data.

### MAC-020 Extending placeholder objects `[core]`
**Shall:** Seized Schematic shall allow additional objects to be added to an existing placeholder object.
**Details:**
- "Select associated objects" then Ctrl-select more objects and "Assign objects to placeholder object" to (re)assign.
- In macro projects, "Assign all the objects of the macro to the placeholder object" adds everything belonging to the same Defining macro box or prepared page macro (including all pages of a page macro); a message appears if no such box or page macro is found.
**Acceptance:** Placeholder created on a partial selection; the all-objects action extends it to every object of its Defining box.

### MAC-021 Assigning and selecting value sets `[core]`
**Shall:** Seized Schematic shall apply a value set of a placeholder object to the bound properties.
**Details:**
- Entry points: anchor symbol popup "Assign value set" (and via navigators or the Values tab popup).
- Dialog: Filter field (limits the Value set drop-down to sets whose name or any value contains the text; clear button), Value set drop-down, table (Row number, Variable, value column) where only Modifiable variables are editable; editing creates a user-defined set named with the prefix "user-defined" plus the original name, automatically discarded when the original is re-selected; checkbox "Show variables for project and page properties" (enabled only if some project/page property is bound; when on, values are written to the project/pages); "Enlarge section" preview.
- Properties bound to variables receive the set's values.
**Acceptance:** Select set 2, edit a modifiable value: a "user-defined ..." set appears; reselect set 2: it vanishes.

### MAC-022 Placeholder Settings tab `[ext]`
**Shall:** Seized Schematic shall store per-placeholder flags controlling use in schematic-generation and pre-planning workflows.
**Details:**
- "Use placeholder object in generation modules" (configurator/schematic-generation modules): when on, values entered there appear at the placeholder on generated pages; when off, the placeholder stays unchanged and a value set can be assigned afterwards.
- "Remove placeholder object after generation": only enabled when the previous flag is on; deletes the placeholder after generation.
- "Consider placeholder object in the pre-planning": when on, the placeholder's values are editable in the macro tab of the planning object and carried to the detailed planning; when off, it is hidden there and appears unchanged. After generation the placeholder is always available for manual value-set assignment.
**Acceptance:** With remove-after-generation set, the generated page has no anchor.

### MAC-023 Placeholder objects navigator and reporting `[core]`
**Shall:** Seized Schematic shall provide a navigator listing all placeholder objects in the project and report data for them.
**Details:**
- Tree grouped by name then placement (description), same-name placeholders combined so one value set can be assigned to all. List columns: name, description, placement, last selected value set; configurable.
- Filter and quick-input as in MAC-011. Popup: Select all, Adjust column width, Assign value set, Select associated objects, Edit/Delete revision marker (only for changed objects in a revision), Go to (graphic), Configure representation, Properties.
- Reports: placeholder object overview with properties name, last selected value set, placement; placeholders of a section can be filtered out. Data usable also in manufacturing data export and labelling.
**Acceptance:** Two placeholders both named "Motor" show under one node; assigning a set applies to both.

### MAC-024 User settings for macros `[core]`
**Shall:** Seized Schematic shall provide user settings for macro graphical editing.
**Details:**
- Include nested macro boxes when inserting: on keeps the original path/file name in the "Macro" property of inner functions; off writes the outer box name there (relevant to fluid power schematics).
- Open value set selection dialog: when inserting window macros (also applies to copy/paste of placeholders and macros with placeholders); when inserting page macros (does not apply to copy/paste of pages).
**Acceptance:** Turning the page-macro option off suppresses the dialog when inserting a page macro with value sets.

### MAC-025 Clipboard behaviour and display settings `[core]`
**Shall:** Seized Schematic shall support multiple named clipboards and a set of general display/update user settings.
**Details:**
- "Use one clipboard only": on = single clipboard; off = several, and Paste then opens a chooser when two or more items exist. Separate clipboards for objects and for pages (determined by cursor in page navigator vs page).
- "Do not show description dialog": off = Clipboard dialog asks for a description on copy/cut.
- Paste dialog table: Description, Type, Date/time, delete button; "Preview" checkbox. Clipboard dialog: single Description field.
- Other settings: update reports when opening pages; update reports when printing/exporting (also generates templates); update connections when switching pages (affects opened pages and pages reached via interruption points; connections within a page updated after each edit; no project-wide update); update connections during routing; update connections throughout project when manually updating (otherwise only selection); always update cross-references (rebuilds view after each step; otherwise redraw manually); synchronise navigators upon opening; retain revision data and markers on insert (data go to the revision with the same internal revision number, visible after a matching revision exists, markers visible when marker display is on).
**Acceptance:** With one clipboard off, copy twice with descriptions; Paste shows both rows.

### MAC-026 Project options model `[core]`
**Shall:** Seized Schematic shall support project options that switch groups of objects on and off to represent machine variants within one project.
**Details:**
- Hierarchy and rules per the data model; groups optional; within a group at most one option is on (switching one on turns the others off), several groups can be independently on; all options may be off.
- Options contain one or more sections of schematic areas, pages, unplaced functions/connections or layout-space objects; a section's objects are switched together.
- Deleting a group, option or section: objects of currently-on options remain, objects of off options are deleted.
- Switching does not change positions or numbering; consistency is the user's job. After connection-relevant switching, regenerate connections for the whole project.
- Off options are included or excluded from reports. Only usable in the graphical editor, not in master data editors.
- Placeholder objects inside an option are visible in the navigator only while it is on; shown after sections.
**Acceptance:** Option O1 on, switch O2 on in same group: O1 off, O2 on, O1's objects absent from reports.

### MAC-027 Managing groups and options `[core]`
**Shall:** Seized Schematic shall provide create, edit and delete for project options groups and project options.
**Details:**
- Stored in the project. Group dialog: Name, Description (multilingual). Option dialog: group box (Name drop-down of existing groups or new typed name; empty = no group; Description editable only for a new group), Name, Description.
- Creating a new option switches it on and switches off others in its group; new group names typed are created.
- Edit via Properties; delete after confirmation (groups delete their options and sections).
**Acceptance:** Typing a new group name while creating an option creates the group.

### MAC-028 Sections `[core]`
**Shall:** Seized Schematic shall create, edit and delete sections linked to project options.
**Details:**
- Create from a selection (editor section, pages in page navigator, functions in navigators, layout-space objects) via command or via the navigator popup; reverse order also supported. Dialog: Project options group (Name, Description), Project option (Name, Description read-only for existing, editable for new), Section Name, Description. New names create group/option; section is attached and its option switched on.
- Edit properties (including moving to another option/group; the option becomes on and its group peers off). Modify content: "Assign objects to the section" with selection; section of pages accepts only pages, of functions only functions; inapplicable objects produce a message and cancel; otherwise prompt whether to remove unselected old content (Yes = replace, No = extend).
- Graphical preview shows section content. Delete after confirmation.
**Acceptance:** Assigning functions to a page section is refused with a message.

### MAC-029 Toggling, transparency and search `[core]`
**Shall:** Seized Schematic shall toggle options, show deactivated options transparently or hidden, and optionally search hidden content.
**Details:**
- Toggle from popup on option or section, or by clicking the status icon (green check = on). Missing page for a section blocks switching on; a page hidden by another option yields a message naming the option to enable first.
- Make transparent (on/off): deactivated options appear lighter instead of hidden; construction aid only, no effect on reporting; entire pages and unplaced functions can only be hidden.
- Find: hidden-option objects are searched when displayed transparently or when "Hidden project options" is selected in the search location; a hit opens the Section dialog naming hidden option and section rather than the object's properties.
**Acceptance:** Search for a part number in a hidden option finds it only with the search-location box ticked.

### MAC-030 Project options navigator `[core]`
**Shall:** Seized Schematic shall provide a navigator for groups, options, sections and placeholder objects.
**Details:**
- Tree (groups > options > sections > placeholders) and List (name, description, active; configurable); description shown in parentheses; icons show state. Filter and quick input as in MAC-011.
- Popup: Select all, Adjust column width, New (group, option, section), Delete, Assign value set, Select associated objects, Assign objects to the section, Toggle, Make transparent, Edit/Delete revision marker, Go to (graphic), List with preselection, Select in tree, Configure representation, Edit in table (properties of contained functions), Properties.
**Acceptance:** Select an option; "Select associated objects" selects its objects in the editor.

### MAC-031 Reporting on project options `[core]`
**Shall:** Seized Schematic shall report project options and placeholders.
**Details:**
- Project options overview report (optionally only active) with properties: group name and description; option name, description, active (yes/no); section name and description (indexed); placeholder name, last selected value set, placement (indexed). Output also to manufacturing data export and labelling.
- Reports of removed options/placeholders (e.g. after compression) must not be updated; automatic update stops when none exist.
**Acceptance:** Report with active filter lists only switched-on options.
