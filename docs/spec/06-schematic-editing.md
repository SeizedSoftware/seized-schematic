# Cross-references, Boxes, Find/Replace, Block and Table Editing, Properties, Global Editing

## Overview
This area covers the features that keep a distributed schematic project coherent and let the engineer edit it efficiently: automatic cross-references between the several placements of a device, the box objects (device box, structure box) that group components and drive device-tag nesting, project-wide find/replace with result lists and navigation, simultaneous editing of many objects (block editing, table editing), block properties and user-defined properties, global editing of all representations of a function, and the correction/synchronization runs that remove inconsistencies. These features operate on the central project database (functions, connections, pages, parts) and surface through the graphical editor, the navigators, report pages and property dialogs.

## Concepts and data model

**Function, device, representation.** A device consists of one or more functions that share one device tag (DT). Exactly one function of a device is the *main function*; all others are *auxiliary functions*. The same function can appear in several *representation types* (multi-line, single-line, overview, pair cross-reference, additional representation for multi-line / fluid power / P&I, P&I diagram, topology, panel layout, detailed panel layout, 3D mounting layout, functional, fluid function overview), and can appear several times within one representation type (for example a PLC box drawn on two pages).

**Device tag (DT).** A DT has a *displayed DT* (what is written on the component, possibly empty when the DT is adopted from a neighbour or box) and a *full DT* (structure identifiers of the surrounding environment plus the displayed DT). A DT has two nesting levels at most that all features can evaluate fully. For subdivision it is split into partial DT 1, partial DT 2, prefix, identifier, counter, subcounter.

**Cross-reference.** A generated text on a component that tells where its counterpart placements are: full or abbreviated DT, page, column and/or row of the plot frame, with configurable separators and prefixes. Types: device, contact image, pair, additional-representation, interruption point (star or chain), PLC, device-tag-list, panel-layout (mounting panel), manual, and external (subproject).

**Boxes.** Device box, PLC box, structure box, macro box and drilling-pattern frame are rectangular (or polygonal) containers. Membership of a component in a box is decided by the component's insertion point; when boxes overlap, the box whose insertion point is nearest and which contains the component wins.

**Properties.** Direct properties belong to an object; indirect properties are reached through relations (project, page, main function, connected targets, parts, connections). Block properties compose several direct/indirect properties into one text. User-defined properties extend the property set per project or per parts database.

**Selection/list objects.** Search result list (accumulating) and Go-to list (cleared every fill); entries carry index (graphical order), object type, object name with first connection point designation, property, value.

**Invariants.**
- A device has one main function; surplus main functions are corrected to auxiliary functions.
- Cross-reference generation is automatic ("online") during editing for device, contact and interruption-point cross-references.
- Settings precedence: component-level settings override project-level settings.
- Global (device-level) edits propagate only into non-empty target fields, except Boolean properties which are treated as set when set in any representation.

## Requirements

### EDT-001 Plot-frame based cross-reference addressing `[core]`
**Shall:** Seized Schematic shall derive cross-reference positions from the division of the plot frame of a page into horizontal sections (rows) and vertical sections (columns).
**Details:**
- Row and column numbering sequences may each be numeric or alphabetic, chosen independently for the horizontal and the vertical division.
- A cross-reference always contains at least the page designation; column and row are optional orientation aids.
- The purpose of a cross-reference is to locate a component or information among many pages quickly.
- Components placed outside the plot frame carry no column information. A cross-reference generated at an outside component towards an inside component is complete (page and column), whereas the inside component cannot show a valid column for the outside counterpart.
- The cross-reference appearance depends on plot frame structure/layout and on settings made at project level or at the individual device.
**Acceptance:** A contact placed in column 8 of page 2 is referenced from its coil as page 2 plus column 8; a counterpart placed outside the frame yields a reference without column.

### EDT-002 Per-component cross-reference display mode `[core]`
**Shall:** Seized Schematic shall let each component choose whether its cross-reference is shown automatically, never or always.
**Details:**
- Automatic: shown only when the displayed DT of the component is not empty.
- Never: never shown.
- Always: shown regardless of whether the displayed DT is empty.
- Number of rows/columns for the cross-reference layout is also a per-component property.
**Acceptance:** A component with empty displayed DT shows no reference in automatic mode and shows one in always mode.

### EDT-003 Device cross-references between distributed functions `[core]`
**Shall:** Seized Schematic shall automatically create cross-references between all functions that carry the same DT and function-definition-based identification.
**Details:**
- The main function refers to every auxiliary function; every auxiliary function refers to the main function.
- Ordering of auxiliary functions in the main function's reference: first the auxiliary functions defined by the device definition (main function of each as defined there), then auxiliary functions placed outside the device definition; where connection point designations exist, numeric ones come before alphanumeric ones, and alphanumeric ones are sorted taking character count into account (shorter first).
- Creation workflow: select several functions with different DTs (for example from the device navigator), open properties, enter the common displayed DT, confirm; references appear on all of them according to the display settings.
- Cross-references are created and refreshed online during schematic editing.
**Acceptance:** Giving a coil and two NO contacts on different pages the same DT makes the coil list both contacts and each contact list the coil.

### EDT-004 Cross-references between multi-line and single-line representations `[core]`
**Shall:** Seized Schematic shall support device cross-references between functions on multi-line pages and on single-line pages.
**Details:**
- Disabled by default; enabled in the project cross-reference display settings (multi-line to single-line and the reverse are separate table cells).
- Requires the same DT on both functions; both directions are displayed once enabled.
- Pair cross-references to single-line representations are not possible; what matters is the representation type of the main function, which must be multi-line (page type single-line does not itself matter).
**Acceptance:** Switch -Q1 on a multi-line page and -Q1 on a single-line page reference each other only after the setting is enabled.

### EDT-005 Pair cross-references `[core]`
**Shall:** Seized Schematic shall support pair cross-references that tie a contact drawn beside the main function (the pair cross-reference contact) to the same contact drawn wired elsewhere.
**Details:**
- Typical use: auxiliary contacts of motor protection circuit breakers and power circuit breakers, shown next to the main function as a complete unit.
- The pair cross-reference contact is placed to the right of the main function at the same position; it needs no DT of its own because it adopts that of the main element to its left. Its representation type must be set manually to "pair cross-reference". The second, wired placement may be anywhere and receives the main function DT and is marked as an auxiliary function.
- Preconditions for the pairing to work: both on multi-line pages; same function definition; same displayed DT; identical connection point designations; one has the pair-cross-reference representation type, the other the auxiliary-function property.
- Behavioral change on creation: the wired contact then refers to the pair contact instead of the main function; the pair contact refers to the wired contact; the main function stops referring to that contact but still refers to other auxiliary contacts (e.g. Q1:23;24).
- For references between different page types (multi-line, fluid power, P&I) use the additional representation types (EDT-006).
**Acceptance:** With Q1 main, contacts 13;14 and 23;24, inserting a pair contact for 13;14 removes the main-to-13;14 reference and creates the pair link.

### EDT-006 Additional representation types for cross-page-type references `[ext]`
**Shall:** Seized Schematic shall provide three additional representation types (additional multi-line, additional fluid power, additional P&I) that cross-reference a function placed again on a page of a different page type.
**Details:**
- Typical use in pre-planning: showing a valve's position contacts across multi-line, P&I and fluid power pages.
- Always require activation in the project display settings; the display table has three extra columns besides the pair-cross-reference column, each cell offering a drop-down of target representation types. Example: select "additional representation: P&I diagram" in the multi-line column so multi-line functions show a reference to the P&I counterpart; select "multi-line" in the additional-P&I column for the reverse.
- A pair-style reference appears only if an exact counterpart exists (same function definition and connection point designations); otherwise nothing is shown. The referenced function must be of type multi-line, fluid multi-line, single-line, P&I diagram or fluid function overview; references to other types (e.g. overview) produce an ordinary device cross-reference instead.
- Unlike the normal pair cross-reference they do not take part in device groups and have no macro representation type.
- Each has its own prefix entry in the page type/prefix table.
- They participate in global editing directly after the pair cross-reference in the editing order (EDT-060).
- A separate colour for these symbols can be set in user-specific graphical editor colour settings; default equals the colour of pair-cross-reference symbols.
**Acceptance:** With the P&I option enabled, a multi-line valve and a matching additional-P&I placement reference each other; with no exact counterpart no reference appears.

### EDT-007 Contact image and cross-reference list `[core]`
**Shall:** Seized Schematic shall display, per device, either a cross-reference list or a contact image listing all placed and unplaced functions of the device.
**Details:**
- The choice is made in the device's display properties (contact image tab). Selecting an alignment "in path" or "on component" creates a contact image whose settings are editable in a property/assignment table; with no alignment only a cross-reference list is shown. Coils and motor protection circuit breakers get the right entry automatically on insertion.
- Ordering of connection point designations in the contact image and list: numeric first, then alphanumeric, then empty. If a device definition exists the image is sorted by it, with uncovered designations appended in the above order; empty or duplicate designations are sorted by schematic position.
- Component-level contact image settings override project defaults (see EDT-019).
**Acceptance:** A contactor with designations 13,14,A1,(empty) lists 13,14 before A1, with the empty one last.

### EDT-008 Interruption point cross-references `[core]`
**Shall:** Seized Schematic shall create cross-references between interruption points that share the same full DT, as star or chain references.
**Details:**
- Star: one interruption point is the star source; all others refer to it, and the source shows a formattable list of references to all others (how many references per row/column is configurable).
- Chain: the first points to the second, the third to the fourth, etc., page by page. The first arrow of a chain can additionally list references to all other arrows (one per page, configurable and formatted like a star source).
- Switching: ticking "star source" in the interruption point properties makes it the source; clearing it returns the group to chain behavior.
- Display options in EDT-016.
**Acceptance:** Three interruption points named L1: marking one as star source makes the other two point to it and it list both.

### EDT-009 PLC cross-references `[core]`
**Shall:** Seized Schematic shall cross-reference PLC connection points in the schematic with those on PLC card overview pages, in both directions.
**Details:**
- A PLC card may be drawn distributed over several pages as several PLC boxes with the same DT; the overview page (page type "overview") shows the physical card with used/free inputs and outputs, connected actuators/sensors and page of use.
- Matching keys: DT of the PLC card, function definition, plug designation (for bus ports bus interface name plus plug designation) and connection point designation. The PLC address is irrelevant for matching.
- Connection points inherit the DT of the PLC box they lie in.
- Needs the overview-reference options (EDT-018) enabled.
**Acceptance:** Connection point -A1:1 on a schematic page and on the overview page reference each other regardless of different addresses.

### EDT-010 Device tag list and mounting panel cross-references `[core]`
**Shall:** Seized Schematic shall create cross-references from main functions to their entry in a device tag list report and to their part placed on a mounting panel on a panel layout page, and the reverse.
**Details:**
- Both must be enabled per page-type pair in the display settings.
- Device tag list references: shown at main functions; the main function property for cross-reference display must be "always" for the individual device. An optional setting lets the auxiliary functions of a distributed device point to the device tag list too. A marker character per page type (prefix) distinguishes them; screen refresh needed after changing.
- Mounting panel references: a part with width/height mounting data is placed on a drawn mounting panel (2D); on placing, a reference is created from the schematic main function to the placed part and back. A marker character for the panel layout page type highlights these references.
**Acceptance:** After generating a device tag list, each main function shows a reference with the configured marker to its list entry and the list entry references it.

### EDT-011 Cross-reference prefixes and markers `[core]`
**Shall:** Seized Schematic shall allow a project-specific prefix string per cross-reference type and per page type.
**Details:**
- Table "page type / prefix": any character or string; shown at each main function reference of that type.
- Separate prefix for the external cross-reference type created while editing subprojects (all functions/interruption points of a subproject that point to the original project).
- Marker for panel layout references and for device tag list references are entered in the same settings.
**Acceptance:** Entering ">" for page type device tag list makes those references start with ">".

### EDT-012 Form-based contact images `[ext]`
**Shall:** Seized Schematic shall allow contact images of contactors and motor protection circuit breakers to be rendered through embedded forms of the distributed-device-list type.
**Details:**
- Table structure (e.g. line colour) is user-definable; different contact image tables can coexist in a project; adaptable to the standard in use.
- References in the image behave as hyperlinks to the counterpart placements.
- The same forms can be used for reports.
- Selected via the "embedded form" option in the contact image settings (EDT-017).
**Acceptance:** Selecting an embedded form changes the contact image into that form's table and clicking a reference jumps to the counterpart.

### EDT-013 Manual cross-references `[core]`
**Shall:** Seized Schematic shall let the user attach free multi-line text as a manual cross-reference to any component.
**Details:**
- Added as the property "manual cross-reference" in the function category tab; value editable with forced line breaks and a multi-line input dialog.
- Displayed together with, and positioned before, the automatic cross-reference.
**Acceptance:** A manual reference text of two lines appears above the generated reference.

### EDT-014 Cross-reference display optimisation `[core]`
**Shall:** Seized Schematic shall abbreviate cross-references by omitting parts identical to the referencing environment.
**Details:**
- Format is [separator]page[separator]column[separator]row, page/column/row only shown when an identifying element (e.g. function designation block) differs from the superior level (the current page only; structure boxes are not considered).
- Identical identifier blocks can be suppressed; when every identifying element matches, the page number may be dropped as well. The page+row form is never hidden. A reference with only column (row) means same page.
- Optional: apply the abbreviation rules to the full DT as well; suppress identical page.
**Acceptance:** A contact on the same page as its coil shows only the column part when "suppress identical page" is on.

### EDT-015 Project settings: cross-reference general `[core]`
**Shall:** Seized Schematic shall provide a project settings page "general" for cross-reference and contact image appearance.
**Details:** Fields:
- Display: by row / by column; number per row/column (default 1; above 1 gives a matrix: by row with 3 fills 0 1 2 / 3 4 5 / 6, by column fills 0 3 6 / 1 4 / 2 5).
- Separators: ahead of the page; between page and column; between row and column (row values and separator only used when the plot frame has a matching division).
- Contact image table: labels for normally open/closed (headers when tabular form is active); maximum width/height (ignored when tabular with variable-length table cross is on).
- Page type / prefix table; prefix for external cross-reference; markers for panel layout.
- Display full structure identifier in cross-reference (e.g. "=AA1+BC1/2.5" instead of "2.5").
- Apply abbreviation rules to DTs (only changeable when full structure identifier is off).
- Without page number (always suppress page).
- Suppress identical page; always display separator before page (controls separator when page suppressed: on keeps it, off drops it).
- Put cross-reference in parentheses (for a Russian national standard).
- Option so that auxiliary functions point to the device tag list as well.
- Suppress document type separator.
- Swap row and column information (page/column/row becomes page/row/column).
**Acceptance:** Enabling "swap" changes "20.1.A" to "20.A.1".

### EDT-016 Project settings: interruption point cross-references `[core]`
**Shall:** Seized Schematic shall provide interruption-point specific cross-reference settings.
**Details:**
- By row / by column and number per row/column (matrix, as EDT-015).
- Display cross-reference (master switch; the next options depend on it).
- Page names only (e.g. "7.8/L-" becomes "7/L-").
- Full structure identifier.
- Display target at pair, at star, and below the cross-reference; separator between name and cross-reference.
**Acceptance:** With "page names only" the star list shows pages without column/row.

### EDT-017 Project and component settings: contact image on component / in path `[core]`
**Shall:** Seized Schematic shall provide default settings for contact images on components and in paths, identically structured.
**Details:**
- Own cross-reference shown; display as symbol image (main function suppressed by default).
- Option "default" enables the individual options; option "embedded form" with form selection greys them out.
- Individual options: arrange vertically; vertical reference texts; underline NC and change-over references; shrink texts and designations; show symbols instead of entries; references on the left; hide left/right designation; tabular form (page+column in table, headers from EDT-015); table cross with variable length; rotation angle (default vertical beneath device); positions of first/second part number and part type (centered, multi-line).
**Acceptance:** Enabling tabular form shows NO/NC headers from the label setting.

### EDT-018 Project settings: cross-reference display matrix `[core]`
**Shall:** Seized Schematic shall let the user define, per representation type, which other representation types/reports receive cross-references.
**Details:**
- Table "display device cross-references": columns are representation types; each cell chooses the target (overview, panel layout, device tag list, multi-line, single-line, additional types...).
- "Only show first cross-reference of each representation type" collapses lists to the first entry.
- Overview group: from overview to schematic; from schematic to overview; at supply connection points.
**Acceptance:** Selecting "device tag list" in the multi-line column creates list references.

### EDT-019 Procedure: configuring display and contact image `[core]`
**Shall:** Seized Schematic shall apply settings at project level and allow component overrides.
**Details:**
- Project: General settings (table labels, width/height), then "contact image on component" and "in path" defaults.
- Component: in the display tab, new/edit/delete a contact image, alignment chosen in a dialog; "align automatically" places it vertically below the main function, otherwise X/Y offsets; "user-defined" check box turns off project defaults for that device. Component settings beat project settings.
- Interruption point and general display settings per EDT-015/016/018.
**Acceptance:** Ticking user-defined on a device ignores project defaults for it.

### EDT-020 Device box purposes `[core]`
**Shall:** Seized Schematic shall provide device boxes to represent devices that have no suitable symbol.
**Details:** Uses: devices/assemblies absent or incomplete in the symbol library (e.g. missing PE/PEN points); PLC assemblies; complex devices (frequency converters) spread over pages with cross-references; several symbols under one DT (motor with brake); spare cable cores (otherwise an error about cable connection without cable); nesting several DTs (device -A1 with strips -X1, -X2 giving -A1-X1, -A1-X2); giving a DT to terminals without moving the terminal DT; special protection devices needing a contact image. Application styles: black box with device connection points and logic; box containing symbols without DT (connection point view); nesting groups into units (possibly nested; nesting can be disabled per function group such as all devices or only terminals).
**Acceptance:** A box -A1 containing terminal strip -X1 yields DT -A1-X1.

### EDT-021 Device box membership and DT adoption `[core]`
**Shall:** Seized Schematic shall assign components to a device box by position, by entered DT, or by adoption from the left/above.
**Details:**
- A component without DT inside a box takes the box DT; pulled out it becomes DT-less. A lamp -H1 inserted in box -U1 becomes -U1-H1 (not a connection point of the box). A lamp -H2 in -U1 is cross-referenced with lamp -U1-H2 outside (nesting on).
- Without an entered DT, the DT comes from the symbol to the left (or above, per plot frame orientation) with the same insertion height; devices outside the box left of it are ignored.
- Property text scaling follows page scale on schematic pages, but is not scaled on panel layout pages.
- Search direction for adoption is configurable (see numbering/DT area).
**Acceptance:** A DT-less symbol moved into box -U1 shows -U1 as full DT.

### EDT-022 Device box nesting `[core]`
**Shall:** Seized Schematic shall nest DTs of components within boxes up to two analysable levels.
**Details:**
- Front DT stands alone; further levels are stored in the second part, keyed right to left so numeric part and identifier of the last stay identifiable.
- Only components inside the box with an explicitly entered DT are nested. Moving lamp -U1-H2:5/6 into box -U1 gives -U1-U1-H2:5/6; shrinking the box so it lies outside restores -H2:5/6 internally.
- Inside/outside is decided by insertion point; for overlapping boxes the nearest containing box wins; ambiguous overlaps raise a message. A box inside a box is nested too (-U1-U2).
- Not nestable: interruption points, potential connection points, structure boxes. Everything else may nest by DT acquisition or by boxes.
- Nesting can be disabled in project structure settings (inheritance tab) but only affects components with own DT inside a box; DT-less ones stay allocated. After changing, all DTs inside boxes are recalculated. Only editable in single-user mode.
**Acceptance:** Lamp -H4 in -U4 (and geometrically in -U3 without U3's insertion point inside U4) becomes -U4-H4 and a message is logged.

### EDT-023 Device connection point DT entry `[core]`
**Shall:** Seized Schematic shall parse a device connection point's displayed DT entry into DT and connection point designation.
**Details:** "-H4" is a DT without designation; "-H4:1" puts text after the first colon in the connection point designation field. The full DT never contains the designation. Connection points also have description etc. like other functions.
**Acceptance:** Entering -H4:1 sets designation 1 and DT -H4.

### EDT-024 Inserting device boxes `[core]`
**Shall:** Seized Schematic shall let the user draw a rectangular device box and enter its data.
**Details:** Draw rectangle; fill the box-specific properties dialog; DT assigned on creation; with snap to grid the box sits exactly on grid, otherwise free. A box holds graphic elements inside its rectangle.
**Acceptance:** Drawing a box with grid snapping aligns its corners to grid points.

### EDT-025 Inserting and editing device connection points `[core]`
**Shall:** Seized Schematic shall provide one-sided and two-sided device connection points.
**Details:**
- Variants cycle with a modifier key during placement; properties dialog on placement.
- Two-sided: one shared designation (like terminals); symbol distinguishes outside and inside; four symbol variations; function definition: potential transfers to input, no target tracking to input; one direct connection point (inside) and one general connection point (outside).
- Single-point connection points: connection point logic fields greyed out (no relation to others).
- Inside a box without own DT: always auxiliary, never shows a cross-reference (the box reference suffices). Outside a box: cross-referenced; main function may be a connection point or a box.
**Acceptance:** A connection point inside a box shows no cross-reference.

### EDT-026 Polygonal boxes `[core]`
**Shall:** Seized Schematic shall allow structure, device, fluid device, PLC and (in macro projects) macro boxes and drilling pattern frames to be drawn as polylines.
**Details:** Select the polyline variant of the box symbol; click points; finish with a "complete polyline" action; then fill properties. Polyline boxes have only one property arrangement relative to the insertion point = leftmost corner (topmost if several). Grid snapping as for rectangles. A quick way is to start the normal insert-box command and switch symbol selection with the symbols pre-filtered by category.
**Acceptance:** A five-point polygon device box is created and its insertion point is its leftmost vertex.

### EDT-027 Device box / container properties tab `[core]`
**Shall:** Seized Schematic shall provide a device box (and P&I container) properties tab with these fields.
**Details:**
- Displayed DT (auto-suggested if automatic numbering is on; popup/button to create or pick); full DT (with a dialog to edit structure identifiers, e.g. mounting location); technical characteristics; function text (plus automatic function text = manual text or else path function text, line breaks removed when shown on page; and common function text = automatic text or else that of the main function); engraving text and descriptive mounting site (free text or drop-down of earlier values for the same function type); main function check box (auto-cleared if another main function already exists; kept in sync with the same box in the symbol data tab).
- Multiple boxes can be edited together; in global mode the tab is labelled "(device)".
**Acceptance:** Assigning a DT that already has a main function clears the main flag on the new box.

### EDT-028 Structure boxes `[core]`
**Shall:** Seized Schematic shall provide structure boxes that group components under different structure identifiers without being devices.
**Details:**
- May have a displayed DT but no part number or parts data; standard line type equals device box.
- Superordinate units (page, structure box, device box) complete missing parts of a displayed DT. No DT adoption from left/above. A device takes identifiers only if its insertion point is inside; nesting decided by insertion point.
- Identifying properties (all project hierarchy: function designation, installation site, location designation...) versus descriptive (technical data, supplementary fields, function and engraving text).
- Can be cross-reference capable via a "main placement" property: cross-references arise when structure boxes share the DT and exactly one is main placement; reference display property must be enabled on all. Navigation: go to counterpiece reaches the main placement; go to (all representation types)/(cross-referenced) lists all boxes of the same full name.
- Hierarchy recalculated when the box is resized or box/components move. Text scaling like EDT-021.
**Acceptance:** Moving a component into a structure box changes its full DT.

### EDT-029 Adding structure boxes `[core]`
**Shall:** Seized Schematic shall let the user insert structure boxes and set their identifiers.
**Details:** Draw rectangle; in identifier tab edit full DT (identifier blocks); new identifiers sorted alphabetically or appended per user setting, re-sortable in identifier management; grid snapping; polyline variant; optional project graphic setting to draw the structure box with a recess in the upper-left corner for the DT text.
**Acceptance:** Entering a new location designation in the dialog updates the full DT.

### EDT-030 Nested structure boxes `[ext]`
**Shall:** Seized Schematic shall optionally nest structure boxes.
**Details:** Switched on in extended project structure (inheritance, nesting: structure boxes). Boxes =A2+O2, =A3+O3, =A4+O4 nested: fuse -F3 becomes =A2.A3.A4+O2.O3.O4-F3, without nesting =A4+O4-F3. Identifiers complete from outside inwards (page, outer box, inner box, component). Changing the setting forces re-editing of all components in structure boxes; displayed DT identifiers of nested structure boxes are always sub-identifiers even without the period separator. Holding a modifier key while moving a component out keeps its nested DT.
**Acceptance:** Toggling nesting changes the fuse DT as in the example.

### EDT-031 Structure box identifier tab `[core]`
**Shall:** Seized Schematic shall provide an identifier tab for structure boxes.
**Details:** Displayed DT, full DT (button to dialog). Structure identifiers table: structure (identifier block with prefix sign), value or visible (editable; pick from project via identifier block dialog), complete column (with superior identifiers) when extended reference identification is used. Editing a block updates full and displayed DT; displayed DT shows only changed identifiers (=AP+ST1 changing function designation to ANL2 gives full =ANL2+ST1, displayed =ANL2; changing location to +PT1 gives =AP+PT1, displayed +PT1). Multiple selection supported.
**Acceptance:** Changing only location shows only that identifier as displayed DT.

### EDT-032 Search scope and terms `[core]`
**Shall:** Seized Schematic shall search text in all placeable objects, layout space objects, properties of placed and unplaced objects, page data (not page name), layout space data (not name) and project data (not project name).
**Details:** Whole project, selected pages, or a chosen project; any character string with placeholders; multiple related terms allowed (word order kept), not independent phrases ("enclosure control system" will not match "control system in enclosure"); structure identifiers, invisible objects and layers included; results go to result lists.
**Acceptance:** Searching "Enclosure control" finds that phrase but not reordered words.

### EDT-033 DT search with structure `[core]`
**Shall:** Seized Schematic shall search the full DT without structural elements unless the search term includes the structure.
**Details:** To use structure, enter a complete partial structure from the right of the project structure including prefix signs; no placeholders in structural parts. With structure (function, system, installation site, location) valid: ==AA=A++OO+O-K1, =A++OO+O-K1, ++OO+O-K1, +O-K1; invalid: =A-K1 (incomplete), =A++O*+O-K1 (placeholder). Result shows displayed DT; replace changes only the displayed DT's non-structural elements, and nothing if the DT is adopted (displayed DT empty, so not found).
**Acceptance:** "=A++OO+O-K1" finds K1 in that structure; "=A-K1" finds none.

### EDT-034 Placeholders `[core]`
**Shall:** Seized Schematic shall support wildcard search.
**Details:** "*" any number of characters (first or last position); "?" exactly one. Meant for text fields; usable for others like dates under unchanged regional settings. To find literal *, ?, #, [ or - enclose in brackets (e.g. [?]); ! and ] need no brackets; hyphen with other characters goes first or last in the brackets (after ! if present); "[ ]" together means empty so write [[ ]] for both brackets.
**Acceptance:** "wa*" finds wax, wait; "[?]" finds a literal question mark.

### EDT-035 Find dialog `[core]`
**Shall:** Seized Schematic shall provide a Find dialog.
**Details:**
- Filter for functions (e.g. by representation type or function definition): drop-down of filters, "not activated" entry, manage dialog (create, edit, delete, copy, export, import); popup to deactivate or reactivate last filter.
- Find what (placeholders, special-characters menu); Match case (e.g. "Motor" matches "Motor protection circuit breaker" but not "DC motor"); Find whole texts only.
- Search in: DT/designation (general devices, device boxes, PLC boxes, terminals as DT:terminal, plugs, device connection points including potential and PLC connection points, interruption points, cables, connections (placed connection definition points only), potentials, PLC addresses); all properties of all components (excluding DT parts, terminal designation, pin number, connection point designation/description, interruption point designation, cable DT, connection designation, potential designation; includes macro box name/version/source/description and placeholder object name); texts (path function texts, simple texts, special output page texts, all languages, one result per language); placeholder objects (variables and value sets; renaming a value set also updates the last-selected value set property); pre-planning (segments, planning objects); page properties (incl. full page name); project properties.
- Search location: page types to include (results only appear if a selected page's type is ticked), unplaced functions, layout space, hidden project options.
- Fastest search: entire DT, no placeholders, whole texts only, all-properties unchecked (index only).
**Acceptance:** Whole-text "Motor" does not match "DC motor".

### EDT-036 Result lists and Go-to list `[core]`
**Shall:** Seized Schematic shall present results in a "result list" and a "Go to" list.
**Details:**
- Result list: accumulating; entries can be added from selected objects (graphical editor/navigators, "insert into result list", also via ribbon without opening the dialog), replaced, deleted; jump to objects; right-click edit dialogs for single or block selections; text language display switchable.
- Next/previous entry commands jump through placed objects in search-time graphical order (project, page and unplaced data ignored).
- Go to list: cleared before each fill; filled by "go to (cross-referenced)" and "go to (all representation types)", plus ribbon items: cross-referenced function to list (all cross-referenced functions, the source and its references; includes single-line, overview, panel layout objects, report placeholders, 3D part placements, cross-referenced model views; interruption points: all connected points); forward/backward through the list; all representations; part assemblies (all locations where the part appears in parts lists, part number as name).
**Acceptance:** Cross-referenced function on a contact lists the coil, all contacts and itself.

### EDT-037 Result entry content and ordering `[core]`
**Shall:** Seized Schematic shall define result entry content and order.
**Details:** Go-to entries: texts (first display language), functions (displayed DT), interruption points (name), connection definition points (designation), potential definition points (potential name), report placeholders (page type). Not listed: structure boxes, angles/T-nodes/jumpers/double junctions, graphic elements, connections, mounting panels, macro boxes, placeholder objects. Entry fields: hidden index (graphical sequence, unplaced last), object type, object name plus first connection point designation (e.g. -K1:A1), property, value. Order: objects page 1, page 1, objects page 2, page 2 ..., unplaced functions, project; one row per language; sortable by columns; status bar shows full page name, position, page type and language of first selected entry.
**Acceptance:** Unplaced functions appear after all page objects.

### EDT-038 Navigation commands and report jumps `[core]`
**Shall:** Seized Schematic shall provide navigation commands independent of the lists.
**Details:** Go to (graphic): first selected entry; placed to editor, unplaced stay; connection goes to first definition point else source function; on report pages jumps to referenced objects. Go to (counterpiece) in editor: pair partner or main function of an auxiliary; neither fills lists. Jumps from report placeholder text to report page and from report page to objects; modifier-hover shows hand cursor (e.g. table of contents); jumps from reports built from another project offer to open the source project. Synchronize selection: selects the object in all other open navigators and expands trees.
**Acceptance:** Counterpiece on a contact reaches its coil.

### EDT-039 Search results dialog menu `[core]`
**Shall:** Seized Schematic shall provide a results dialog with tabs "list of results" and "go to" and these context actions.
**Details:** delete selected; delete all; find; replace; go to (cross-referenced); go to (all representation types); go to (graphic); edit in table; properties; properties (global); plus the standard table popup entries. Title shows the project. "Show results" toggles: opens, refreshes with active project, or closes when already foreground.
**Acceptance:** "Delete all" empties only the current tab.

### EDT-040 Replace `[core]`
**Shall:** Seized Schematic shall replace values in selected result entries.
**Details:** From selected (multiple allowed) entries: dialog shows first entry value as Find what (editable); Replace with (dictionary picker available); match case; whole texts only. Replaces in all selected entries that match. Replaced texts are not automatically translated; translations stay as they were.
**Acceptance:** Replacing "Motor" with "Drive" in two entries changes only those.

### EDT-041 Editing search entries `[core]`
**Shall:** Seized Schematic shall edit found objects via properties dialogs.
**Details:** Multiple entries: only common properties. Schematic objects, page data and project data can't be mixed in one edit (message to change selection). Multi-user: selected objects are locked; if not all can be locked, none are editable and a message appears.
**Acceptance:** Mixed page and function selection is refused.

### EDT-042 Block editing principle `[core]`
**Shall:** Seized Schematic shall allow changing shared properties of multiple selected objects in one step.
**Details:**
- Projects: only in project management, multiple selected projects, edit mode.
- Pages: only in page navigator within one project (not across projects).
- Components: only on the open page; mixed types open an object-type selection dialog; differing values shown as a "<<...>>" marker, overwritten by a value to unify.
- Function-independent block editing: property overview command edits properties common to all component types (function text, engraving, technical characteristics) via a provided property scheme.
- Other page objects: texts and graphics (including grouped graphics), type selection when mixed.
- Project data in navigators (page, device, terminal strips, cables...): function-dependent properties, type dialog for mixed, never across several projects; device navigator edits placed and unplaced functions.
**Acceptance:** Selecting a terminal and a cable lets the user choose which type to edit.

### EDT-043 Selecting objects for block editing `[core]`
**Shall:** Seized Schematic shall support multiple selection methods.
**Details:** direct click selection; "highlight objects of same type" (hover object then action marks all of that type on the page with insertion points; works with no existing multi-selection); rubber-band area selection with the same highlight action within the area.
**Acceptance:** Highlighting by cable -W20 marks -W21, -W22.

### EDT-044 Block editing of parts data `[ext]`
**Shall:** Seized Schematic shall block edit multiple parts in the parts management.
**Details:** differing values marked "<<...>>"; if line counts differ only the common first lines are editable; a new line is appended after the last common one, copying the selected row as default; deleting all lines in a block is allowed even if some objects lack them.
**Acceptance:** Three parts with 2,3,2 accessory lines show two editable lines.

### EDT-045 Table editing `[core]`
**Shall:** Seized Schematic shall edit selected objects in a table dialog.
**Details:** Objects from different pages together; DTs editable as columns (rename, number); user-defined DT column splits; object kinds: functions, connections, macros, interruption points, potentials, pipings, pre-planning segments (a tab per kind when the selection mixes kinds); copy/paste with spreadsheet software and write-back. Procedure: select objects, open "in table", choose scheme for functions/connections, edit cells, close or switch to adopt. Selection changes require refreshing via the menu action. Connection edits go to the connection and to all its connection definition points where the property was filled (empty ones are not overwritten); if no definition point exists one is placed automatically to hold the value. Name column edits go through the same DT syntax checks as the properties dialog. Cells of read-only properties are greyed. Macro properties editable only in macro projects. Display for connections takes the value of the graphically first definition point having the property filled; a column indicates whether a connection definition point exists. Context actions: customize header (row height, bold; applies to all tabs), go to (graphic), insert into result list, properties, properties (global).
**Acceptance:** Pasting "24-240V" into technical characteristics of ten coil rows updates the coils immediately.

### EDT-046 DT subdivision `[core]`
**Shall:** Seized Schematic shall split DTs into columns by character group.
**Details:** Default split: partial DT 1, partial DT 2, prefix, identifier, counter, subcounter. Alternative split rule: three groups (digits; special characters = + - _ / : & * ? , . ; all other Unicode); a change of group starts a new column. Columns and headings from the scheme; surplus parts go into the last column. Only the DT block is split (not installation number etc.). "0-0W4" gives 0 / W / 4 with three columns or 0 / W4 with two. Functions adopting DT from neighbour and nested DT parts are not editable (greyed; nesting dash in own greyed cell, e.g. U,1,-,F,1).
**Acceptance:** "1V2" with headings circuit number/component code/item number gives 1, V, 2.

### EDT-047 Table editing scheme settings `[core]`
**Shall:** Seized Schematic shall have per-user table-edit schemes.
**Details:** Scheme drop-down + toolbar; stored per user (to ship with a project, export separately). Distribute DT into columns check box and column header list (default five: Section 1..5, rename, add, delete); column configuration check boxes and order arrows; DT subdivision columns cannot be turned off. Schemes only exist for functions and connections.
**Acceptance:** Two users keep different schemes.

### EDT-048 Block property concept `[core]`
**Shall:** Seized Schematic shall provide block properties that format and display several direct/indirect properties together.
**Details:** Reach indirect properties; enter at any component and show on schematic; output in reports; define as user-defined property (project-wide format with multilingual display name, inserted with macros; optional per-object local format via "block format at the object rewritable"); up to 100 indexed pairs (Block property [n] shows result, Block property: Format [n] defines it); result is a plain single-language string; each nested property sets its own language; "all displayed languages" appends them with line breaks; auto-updated on display/query with nested block properties updated first; placed on a separate layer (own colour, hint that it cannot be edited there). Indirect properties reach: project, page, objects linked by connections, connections/cables, main function, parts. Macros: a referenced user-defined property used via indirect block format is stored in the macro; project-level block properties are not stored in macros but found by usage check. Automatic function text via a block format on functions with a "path function text" element; displayed through the automatic function text property; a check message flags functions with both manual and block-defined text.
**Acceptance:** A block property combining DT and page name shows both on the symbol and updates on change.

### EDT-049 Predefinition of block formats and replacement texts `[core]`
**Shall:** Seized Schematic shall resolve block formats from function, symbol, then project.
**Details:** Function format wins; else symbol's format with same index (applied at insertion); else the project's format for that function category (one indexed format per category: interruption point, terminal, PCT loop, ...). Tip: define at a concrete function first, copy to project, delete locally. Replacement text tables: up to 100 project tables (by index); up to ten form tables for form placeholders (form tables take priority, else same-named project table); local tables stored inside the block format, carried along with macros when defined on objects directly or through a referenced user-defined property.
**Acceptance:** A terminal without a format inherits the project's terminal format.

### EDT-050 Defining and displaying block properties `[core]`
**Shall:** Seized Schematic shall let users define formats and show block properties.
**Details:** Define: add a format property to the function, open format editor, navigate property groups (next/previous level for indirect), move chosen elements to selected list, set formatting, reorder (order = output order), preview filled in value. Copy/paste formats. Display: add block property to function (multi-select with modifier), adjust display tab; in macro projects a display mode setting is needed. Reports: placeholder text in forms choosing block property (user-defined or indexed with format defined).
**Acceptance:** Reordering elements changes the output order.

### EDT-051 Format editor dialog `[core]`
**Shall:** Seized Schematic shall provide the format editor with available/selected elements, navigation and preview.
**Details:** Available elements tree with icons (selectable property, navigable level, both, group); shown target in brackets when a concrete object is known; page position preview; selected elements table (name, symbol, format preview, value from marked object); navigation path; next/previous level buttons; preview (read-only). Groups by object:
- Functions: function; structure identifiers; connection definition point; part reference; part; main function; main function of superior device (first auxiliary if none; repeat to reach top); other representation types; other functions of device; main function of subordinate device (up to 50, by index); device group further functions (index 1 = multi-line main); target via connection point and target number (semicolon separated if unspecific); connection via connection point and target number (point 1 source, 2 target); last function via target tracking (PLC); network/bus ports of device (first five single-line bus ports, PLC navigator order, free templates counted); segment data; superior/subordinate 3D part placement; path function text; wire harness (+part, +part reference); cable unit (+part, +part reference); page; project; separator; comment; calculation.
- Interruption points: itself, counterpiece (star), source, target, connection, page, project, separator, comment, calculation.
- Potential/net definition points: itself, page, project, separator, comment.
- Piping definitions: definition, segment data, substance, pipe class, page, project, separator, comment, calculation.
- Change-tracking description templates: project, separator, comment.
- Pre-planning segments: segment data, superior structure/segment, subordinate segment, hierarchical structure segment, links in both directions, part reference, part, main function, page, project, placement, piping planning object, PCT loop (+function), piping definition, substance, pipe class, separator, comment, calculation.
- Tree view objects of navigators: the object's properties and separator; macro navigator objects get macro box properties.
- Callers: function/page/symbol/project format property, user-defined block property, change-tracking template, segment display format, navigator tree format, form placeholders.
**Acceptance:** Navigating terminal -> connection point 1 -> target 1 -> device properties yields that target's full DT.

### EDT-052 Per-property format options `[core]`
**Shall:** Seized Schematic shall provide formatting options for each selected property.
**Details:** category filter (all/data/settings); text filter (names and values; no logic operators or wildcards); minimum digits (0 = variable) with filler character and pad side; compare to parent level (hide identical structure identifiers; document type block always shown); hide-if criteria: empty property (empty when object not found, or all displayed languages empty / specific plus alternative language), has value X, lacks value X (placeholders allowed; for all-languages the first displayed language counts), previous property hidden, previous property not hidden, plus hiding the preceding or following separator; show numeric/Boolean values as text in a language (falls back to alternative language when not an installed dialog language); replacement text table (local table, table n read-only view, or none); language: all displayed languages, one language variable, language-neutral, specific language, displayed language 1-5, source language (tree formats only). Tip: displayed language n follows later changes; a concrete language stays fixed.
**Acceptance:** Min digits 3 with filler 0 and pad left turns 7 into 007.

### EDT-053 Separator and comment format elements `[core]`
**Shall:** Seized Schematic shall offer separator and comment elements.
**Details:** Separator: blank, tabulator, line break, or other characters (any combination); count for blank/tab/line break; not usable: tab in block properties; for PLC formats no line break and tab not for digital/analog address formats. Comment: one per property, always last, language-neutral, never output.
**Acceptance:** Two line-break separators output a blank line.

### EDT-054 User-defined properties `[core]`
**Shall:** Seized Schematic shall support user-defined properties for the project and for the parts database.
**Details:** Unique name; multilingual display name (shown in the dialog language); object assignment (project, page, function, segment template...; parts-database ones only for part); free configuration of input type, selection list defaults, category. Segment templates in pre-planning can hold values as defaults. Project ones stored in project; part ones in parts database, appear in project configuration after sync (read-only there, assignment "part"). Translation: option per property; display name, description, default values have translate settings in extent and parts management; list default translation needs both property and setting on. Block properties may be user-defined (not for parts or part references). Parts management: assign to selected parts via selection or schemes, globally assign scheme (irreversible); existing values never overwritten; deleting a scheme or removing a property from a scheme does not remove it from parts; use as search, filter, pre-filter, tree/list configuration, overview/properties tabs, bill of material and 3D layout filter; carried to main function on selection; part synchronization; parts-archive/XML import/export (record type property).
**Acceptance:** A part-level property is selectable as a filter in the parts management.

### EDT-055 Supplementary fields `[core]`
**Shall:** Seized Schematic shall provide up to 1000 fixed free-use supplementary fields each for projects, pages and functions.
**Details:** Names "Supplementary field [n]" fixed; any data; meaning is the user's responsibility.
**Acceptance:** Field 1 and field 999 on a function both store text.

### EDT-056 Creating user-defined properties `[core]`
**Shall:** Seized Schematic shall provide property creation.
**Details:** From project management area or parts management; new with unique unchangeable identifying name; displayed name (multilingual); description shown in property selection; assignment; "also valid for part references" (parts only); field type (decides permitted characters/format; "multilingual text" if translation wanted); unit group for "value with unit" (no unit means default SI unit); translate value; display type (free input, list, free+list, self-extending list); category; default list values.
**Acceptance:** The new property appears on assigned objects.

### EDT-057 Configure properties dialog `[core]`
**Shall:** Seized Schematic shall provide the configuration dialog.
**Details:**
- Tree/list of properties; "only show do-not-use-anymore"; new/import/export (XML; do-not-use ones excluded in export); find by name and displayed name; context action to put all objects using the property into the result list (project only).
- Identifying name rules: letters, digits and ".-_&"; at least one dot, not first/last; must not start with the vendor name; dots create tree sub-levels (Company code.MyProperties.Property1 shows as "Property 1" under nodes); unique in project; unchangeable; optionally shown in UI if identifier display is on.
- General tab: displayed name, description, assignment (interruption point; part reference - also creates an indexed property on each part-capable object; function in all trades; project; page; connection incl. connection/potential/net definition points; pre-planning; part - parts only) fixed after creation; field type fixed after creation (bool, decimal, date, multilingual text, value with unit, ...). Value with unit behaves like monolingual text except: filter "1 kV" also finds "1000 V"; decimals use OS separators. Unit group changeable; checks flag missing/wrong units. Translate value (multilingual only). Do not use anymore.
- Display tab: display type (bool variations such as yes/no, on/off); free input / selection list / free with list / self-extending list (typed values added to list) / block property (monolingual and value with unit only); category; write-protected in UI (still changeable by API, import, automated interfaces); block format with preview, editable directly, copyable; block format at object rewritable generates a twin "(local format)" property for interruption points, functions, pages, connections, segments, whose value feeds the main one; default values list with new/delete/order.
- Extras: check usage (usage count column), set unused to do-not-use, remove do-not-use.
**Acceptance:** A name "abc" without dot is rejected.

### EDT-058 Deleting user-defined properties `[core]`
**Shall:** Seized Schematic shall delete properties in two stages.
**Details:** Mark "do not use anymore" and confirm (property hidden); then remove marked ones. Properties of parts removed in the parts database get marked automatically on sync. Properties still used in master data can't be removed until usage count 0: remove usages (parts, forms) and compress project; failures logged. Project compression with the "properties not to be used anymore" option also deletes them. Macro/forms/plot frame insertion may bring new property configurations; a setting decides whether they're used.
**Acceptance:** A property with usage 3 stays after removal until usages disappear.

### EDT-059 Properties (global) mode `[core]`
**Shall:** Seized Schematic shall edit shared properties of all representations of a function at once.
**Details:**
- Scope: main function (all representations), auxiliary function (all representations), or DT of all representations of a device. Dialog tab labelled by function category, plus "(device)" for the device-level tab.
- Not globally editable: cross-reference display and its row/column count, revision marker from project comparison, block property and its format, automatically generated flag, originating macro. Display, symbol/function data and format tabs only change the selected representation.
- Enabled by "global" toggle in the edit tab options (then double-click opens the global dialog; the plain properties command still gives single-representation editing), or through the global properties action; toggle off for single-representation editing. Update refresh after confirming.
- Main function: changing displayed DT changes DT for all representations of the device. Auxiliary function: displayed DT is not editable (differs per representation); changing full DT derives displayed DT: in the function tab it detaches these representations from the device; in the device tab it changes the entire device.
**Acceptance:** Changing function text on a single-line coil changes it on multi-line, overview, etc.

### EDT-060 Representation precedence and propagation `[core]`
**Shall:** Seized Schematic shall use a fixed representation order to pick values for global edit, reporting and synchronization.
**Details:**
- Functions: multi-line, overview, pair cross-reference, additional multi-line, additional fluid power, additional P&I, single-line, P&I diagram, topology, panel layout, detailed panel layout, 3D mounting layout, functional, fluid function overview. First non-empty value wins.
- Boolean properties: true if true in any representation.
- Propagation writes only into representations whose field is already non-empty (empty stays empty).
- Connections: multi-line, 3D mounting layout, single-line, P&I diagram, topology.
**Acceptance:** With empty multi-line text, global dialog shows the overview text and the multi-line text stays empty after edit.

### EDT-061 Global editing on report pages `[core]`
**Shall:** Seized Schematic shall edit source objects from placeholder texts on reports.
**Details:** Source/dialog map: page -> page properties (table of contents); function -> global properties (DT lists, connection diagrams, terminal diagrams); connection -> global properties (connection list, cable diagram); part -> edit part (parts lists); project option -> option (options overview); placeholder object -> placeholder text (overview); structure identifier -> identifier management (overview). Mixed types prompt type selection. On OK, the object updates in all logic pages and views; the edited report row/column updates; other reports need updating (manual update; user setting to auto-update on opening). Without global mode double-click only opens placeholder text properties and changes are lost on report update. Also via search results "properties (global)" and a "direct editing" mode (inline edit frame under insertion point for some function properties). Not possible on forms documentation, plot frame documentation, revision overview, symbol overview pages; reports from another project lose their link; entries without source object just open placeholder properties.
**Acceptance:** Changing a DT in a DT list updates schematic pages.

### EDT-062 Correct and convert main functions `[core]`
**Shall:** Seized Schematic shall convert functions between main and auxiliary roles.
**Details:** Assign main function: selected (multi-select allowed) auxiliary becomes main, old main becomes auxiliary, part data moves to the new main; with multiple selection multi-line conversion needs each device once. Same for terminals (assign main terminal). Correction run: project-wide convert surplus main functions to auxiliary, with a priority choice of which representation type stays main (single-line, multi-line, overview); surplus main terminals too.
**Acceptance:** Two main functions of a device end as one after correction with multi-line priority.

### EDT-063 Synchronizing distributed functions and connections `[core]`
**Shall:** Seized Schematic shall synchronize property values across representations.
**Details:** For selection of project, page or function (or connection): choose "source representation to all representations"; values transfer after confirmation. Project setting decides empty property handling during synchronization. Connections apply to multi-line, single-line, topology, 3D layout. Example: single-line motor 5.5 kW overwrites 2.2 kW on multi-line. Order rules per EDT-060.
**Acceptance:** Running single-line to all sets multi-line technical data to 5.5 kW.
