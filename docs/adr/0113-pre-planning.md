# ADR-0113: Pre-planning segments

**Status:** accepted (2026-11-18) · **Spec:** PRE-001…006, EDT-054~ (T7.24); PRE-013…028 (T7.27, T7.28; PRE-022, PRE-023 graphically in T7.29); PRE-009, PRE-010, PRE-059, PRE-060 (T7.30); PRE-024, PRE-027, PRE-037, API-054, NEWS-028 (T7.31) ·
**Builds on:** ADR-0024 (identifier structure), EDT-057 (user-defined properties)

## Context

Pre-planning models a machine or plant as a tree of segments before schematics exist (PRE-001). The tree later drives
the detailed planning.

* **Structure segments** stand for structure identifiers (PRE-002). They are never placed below planning objects.
* **Planning objects** describe one device each (PRE-003). They have:
  * a technical description;
  * product aspect counters;
  * identifier components that add to, or with ">" replace, those of their superiors (PRE-004).
* **Segment definitions** type every segment (PRE-005):
  * what it is;
  * where it may be inserted;
  * its preceding sign;
  * its properties.

  Nine are predefined. Users add their own under dotted names, which may not use the vendor's prefix (PRE-006).

What exists:

* The property catalogue has the classes `segment_pre_planning`, `segment_definition_pre_planning` and
  `segment_template_pre_planning`. Their keys include designation, description, technical description, the identifier
  single components and the planned PLC counts.
* The identifier syntax gives each block's sign and sub-identifier separator.
* User-defined properties have assignments by class (EDT-057).

## Decision

* **The segment tree is stored in the project.**
  * A segment is an object of class `segment_pre_planning`. Its parent is the project (top level) or its superior
    segment.
  * Its definition is named in `segment_definition_name_identifying`.
  * Its own data use the catalogue's keys: designation, description, technical description, and the identifier single
    components such as `function_designation_single_component`.
  * Links to functions, pages and macros come in T7.27/T7.28 by stable object ids.
* **Segment definitions are project objects** of class `segment_definition_pre_planning`, under the project. They
  carry:
  * an identifying name (`segdef.name`) and a basic kind (`segdef.basic`): structure segment, planning object, PCT
    loop, PCT loop function, container, piping planning object, cable planning object, pipe class or substance;
  * the definitions they can be inserted in (`segdef.insert_in`, one name per line, `<project>` for the top level);
  * the catalogue's displayed name, preceding sign and "preceding sign also at the beginning";
  * the user-defined properties they give their segments (`segdef.properties`);
  * "do not use anymore" (`segdef.do_not_use`).
* **The nine built-in definitions** are `SeizedSoftware.<Kind>`, one per basic kind, with the insertion rules of the
  spec's data model.
  * New projects get them.
  * A project without definitions gets them when first opened writable.
  * Whatever a definition allows, a structure segment is never inserted below a planning object (PRE-002).
* **Names (PRE-006).**
  * A user definition's identifying name uses letters, digits and `. - _ &`.
  * It contains a dot that is neither first nor last.
  * It does not start with the vendor's name (`SeizedSoftware`).
  * It never changes.
* **Identifiers (PRE-002, PRE-004).**
  * A segment's complete identifier for a block is its superiors' components and its own, from the top, joined by the
    block's sub-identifier separator.
  * A component beginning with `>` discards everything above it.
  * The full designation joins the designations with each definition's preceding sign. The sign is left out at the
    start unless the definition says otherwise.
* **Counters (PRE-003).** "Determine new counter" gives a planning object's product aspect component the next number
  for its letters among its siblings: `M` becomes `M1`, the next `M` on that level `M2`. An existing counter is kept.
* **Segment definitions travel as JSON files.** Export and import use the same model; the spec's XML format is a gap.
  An imported definition whose name is unknown is created flagged "do not use anymore".
* **User-defined properties** can be assigned to segments (EDT-054). A definition's properties are those its segments
  are offered.

### Planning object data (T7.27)

* **PLC rows** (PRE-013) are child objects of the segment (`segment_plc_address`) with the catalogue's PLC address
  keys, held single-valued.
  * A row's symbolic address (pre-planning) is the symbolic address components of its segment's chain, from the top
    down, followed by its own. Structure segments carry no rows.
* **Documents, pages and placeholder values** are stored on the segment:
  * documents as JSON rows of file and designation;
  * pages by id, one per line;
  * placeholder values as JSON, per placeholder and variable.
* **The macro and its variant** use the catalogue's keys. A placeholder object can be flagged "not considered in
  pre-planning".
* **Function templates** (PRE-016): the templates of a planning object's parts come first and are read-only, then its
  own. Its own templates are `function_template` children of the segment. "Find" copies a part's templates without
  assigning the part.
* **Planning objects from parts** (PRE-017) are made by `planning::new_from_part`. It copies the part into the project
  and gives the new planning object a part reference.

### Detailed planning (T7.28)

* **Links.** A function linked to a segment names it in `segment.linked`. Assign sets the link and Split removes it
  (PRE-021).
  * A main function without parts takes the planning object's parts.
  * Structure segments are assigned to structure boxes only.
  * Protected functions are refused.
* **Place (PRE-020).** Placing a planning object makes one unplaced function per template, linked to it, then places
  them one per click as navigator functions are. Each function gets:
  * the template's definition, connection point designations and macro ID;
  * the object's DT;
  * at the main function, the object's parts.
* **DT numbering (PRE-028).** A function's DT is the object's complete structure identifiers and product aspect. Where
  a device not linked to the object has that DT already, it takes the next free subcounter (`M1` → `M1.1`).
* **Pages from macros (PRE-025).** "Generate new page from macro" places each planning object's macro on a new page
  named by the next free number at the object's function and location designations. With "several macros per page",
  the macros go side by side until the page is full. The placed functions are linked to the object, and the page is
  entered in its page list.
* **Macro IDs (PRE-026).** Templates are matched to a macro's functions by equal macro ID first, then by definition.
* **Pre-planning macros (PRE-019)** are files of the project database format (`.sschppm`) holding a segment's
  sub-structure with its links, PLC rows, templates and part references. Assigned pages are left out.
  * On insertion they get fresh ids; links inside the macro point at their copies.
  * A macro with structure segments is refused below a planning object.

### Graphical pre-planning (T7.29; PRE-022, PRE-023)

* **The pre-planning page type** (`pre_planning`) draws no autoconnect lines: these pages hold no connection points
  or logical connections.
* **Placements.** A segment shown on a page is a *segment placement*: an object of its own class on the page with the
  segment's id and a geometry.
  * Structure segments and planning objects take a rectangle or a closed polygon.
  * The segment stays in its tree; a segment may have several placements.
  * The first is its *main* placement, marked. Later ones are marked "further" and may not lie inside another box: a
    second placement inside a box is refused (PRE-022).
* **Hierarchy from nesting.** Drawing a new box creates a segment, of the definition the command names (a structure
  segment or a planning object), below the segment of the innermost main-placement box that contains the new box.
  * With no containing box it is a top node.
  * The definitions' insertion rules apply (PRE-002).
  * Placing an existing segment's first placement inside another segment's box moves the segment below that one; else
    its hierarchy stays.
* **Drawing.** The scene draws a placement as its outline, the segment's full designation, and its cross-references
  below it.
* **Cross-references (PRE-023).**
  * The main placement refers to the segment's further placements and to the pages of the linked functions' main
    function (T7.28).
  * A further placement refers to the main one.
  * The text is page and column, as interruption points write it. Go to (counterpart) follows the first reference.

### Connection planning objects (T7.30; PRE-009, PRE-010, PRE-059, PRE-060)

* **Source and target.** A piping or cable planning object names its source and target segments by id in
  `source_segment` / `target_segment`.
  * Drawn on a pre-planning page as an open polyline, the segments of the innermost boxes around its first and last
    points become source and target, and the fields are read-only while it is placed. The polyline must start and end
    inside boxes.
  * The new object goes below the closest common ancestor of the two segments, else below the source or one of its
    ancestors, else below the target's, as the insertion rules allow.
* **Exchange source and target** swaps the two fields and reverses the points of every polyline placement.
* **Check 023001** (class pre-planning) reports a connection planning object without source or target.
* **Cable data (PRE-010).** Assigning a cable planning object to a cable function (T7.28's assign) copies:
  * its cable type to the cable's type;
  * its length (a quantity) to the cable's length, in metres with the unit metres;
  * its number of conductors to the cable's number of connections.
* **Interconnect devices (PRE-059)** is T7.7's dialog: an unequal selection gives as many connections as the smaller
  side.
* **Placing connected functions (PRE-060).** For a placed function, the unplaced functions at the other ends of its
  unplaced connections are placed in a row to its right with their definitions' default symbols. The connections stay
  logical (unplaced): no lines are drawn between them.

### Updating detailed planning and import (T7.31; PRE-024, PRE-027, PRE-037, API-054, NEWS-028)

* **Update detailed planning (PRE-024)** acts on the selected segments and their descendants, with the options the
  dialog sets.
  * *Device tags:* each linked function takes its segment's DT again (PRE-028), and each linked structure box its
    segment's structure identifiers. So a changed superior location reaches the placed DTs.
  * *Parts (PRE-027):* each linked main function's parts become its segment's:
    * parts on both keep the function's order;
    * parts only on the function are removed;
    * parts only on the segment are appended in the segment's order.
  * Placing macros again, placeholder value sets and piping data are refused with a reason until their parts exist.
* **The import (PRE-037)** reads a table: a spreadsheet's sheet, or a delimited text file with a header row.
  * *The field assignment scheme* maps external columns to properties. Each row names a level, the segment definition
    created at that level, the property, whether it identifies, and an optional filter (a value, or a comparison such
    as `> 100`).
  * Schemes are user settings (`user.pre_planning.import.schemes`).
  * *Records.* Each record makes a chain of segments, one per level, below the target segment. A segment is matched by
    its definition and its identifying properties, the designation when none is marked.
  * *Synchronisation.* As for harness data (ADR-0111), each row gets a status and a default action:
    * New: Import, or None with "only update existing";
    * Identical: None;
    * Changed: Change with "overwrite", else None;
    * Deleted: Delete with "delete missing", else None;
    * Invalid: None, for an ambiguous definition or designation.
  * Applying creates, sets and deletes in one step, whatever the dialog's filters show. Created segments are marked
    `automatically_generated = import`.
  * *Tables of a workbook (T14.22).* Its sheets, its named ranges, and per filtered sheet the rows the filter shows.
  * *Object IDs (T14.22).* A property "Object ID" at level 0 finds a segment anywhere in the project; the levels below
    are found by designation. An unknown ID is invalid, never new, and such an import deletes nothing: the source
    does not claim to be complete.
  * *Segment templates (T14.22).* An assigned template gives its own data. Its subordinate segments come with the
    option, or with the next *Update segments*, which therefore treats imported segments like generated ones.
* **Actions (API-054).** `ImportPrePlanningData` takes:
  * the file, scheme, sheet or named range, delimiter, header flag and target designation;
  * skip errors, overwrite and update-only.

  `UpdateDetailEngineering` takes the five options and refuses the three unsupported ones.

### PCT loops (T7.25; PRE-007, PRE-008, PRE-039, PRE-040, NEWS-020)

* **A loop's designation is composed, then stored.** PCT loops and loop functions keep the components technical
  facility, measurand, processing functions and number; `pct::compose` joins the non-empty ones with spaces
  (`T 1 IC`, the facility first) and the result is written to the segment's designation whenever a component changes.
  Storing it keeps the tree, links, reports and `full_designation` unchanged.
  * Several processing functions are one text, letters separated by commas, shown joined (`IC`).
* **Identifier lists (PRE-039)** are project settings holding JSON rows of identifier and description, one for
  measurands and one for processing functions; the loop tab offers them, typing stays free.
* **Numbering (PRE-040, NEWS-020)** is a pure function over the settings:
  * the identifying components chosen for loops (and, with "transfer the loop number" off, separately for loop
    functions) form groups; each group counts from the start value by the increment, skipping numbers taken;
  * with "transfer the loop number" on, a loop function takes its loop's number, across planning objects between them;
  * "retain leading zeros" keeps the width of an existing number when counting on.
* **Uniqueness (PRE-040)** is a check, not a refusal at entry: "allow identical designation up to level n" scopes the
  duplicate search to the ancestor at tree level n (level 1 is a top segment); 0 means project-wide. Loops and loop
  functions are checked separately (checks 23006, 23007), functions project-wide unless allowed.
* **Containers and loop functions (PRE-008)** need nothing new: the built-in insertion rules already allow loop
  functions only below loops and containers only below structure segments and containers; user definitions widen
  this, as NEWS-020 asks.

### Segment templates, pipe classes and protection (T7.32; PRE-030…033, PRE-038, DEV-062, DEV-067)

* **One template class for three kinds.** A `segment_template` object below the project root is a segment template, a
  pipe class or a substance (`segment_template.kind`). All three share the identifying name (unique across templates),
  the description and the part rows; only segment templates name a segment definition and subordinate templates.
  * *Values* are held as one JSON map from segment property key to value (`segment_template.values`), not as properties
    of the template object: a template carries whatever a segment of its definition can carry, user-defined
    properties included, and the property registry validates per class. Pipe class data (nominal pressure level,
    material, standard) lives in the same map.
  * *Parts* are part reference children, as at segments and functions; a substance refuses them.
  * *Subordinate templates* are an ordered JSON list of template names; the order is the order of generated children.
* **Assignment records what it filled.** A segment names its template (`segment_template`, read-only in the property
  editor so assignment always goes through the template logic) and lists the keys the template filled
  (`segment_template.filled`), plus whether its parts came from the template (`segment_template.parts`).
  * *Assign* fills empty values only and copies the parts when the segment has none; the definitions must match.
  * *Remove assignment* drops the filled values still equal to the template's; a value changed since is manual and
    stays.
  * *Reset* overwrites with every template value and the template's parts.
  * *Update segments* renews the filled values and template-supplied parts of every segment using the template and
    fills newly empty ones; manual values and manual parts are never touched.
  * *Differences* are highlighted only for keys the template has a value for.
  * *Instantiating* a template creates a segment, then one segment per subordinate template, recursively, each assigned
    and marked `automatically_generated = segment template` (3).
  * Assigning a template carrying sub-templates to an existing segment transfers only its own data (PRE-030).
* **Deletion and renaming keep references whole.** A template a segment, another template's sub-list, or an object's
  pipe class or substance names cannot be deleted. Renaming updates all of them in the same change.
* **Pipe classes filter parts.** An object's pipe class (`pipe_class` text naming a class) restricts part selection to
  the class's parts when the class holds any; device selection applies the restriction like the preselection list.
  Checks report a pipe class or substance naming no template, and a part at a segment, function or connection outside
  its pipe class.
* **Segment protection reuses DEV-062.** Segments join the change- and device-protectable classes.
  * *Change protection* needs nothing new: the hierarchical walk already covers subordinate segments, and the session
    guard already refuses edits, deletion, moves and new children below a protected object.
  * *Device protection* of a segment refuses deleting it, its superior and its subordinate segments, moving it, and any
    change to its part references and function templates. Other properties stay editable.
* **The general pre-planning settings (PRE-038)** are project settings below `project.pre_planning`:
  * device protection for functions linked to objects when placed, assigned or generated;
  * change protection (source "pre-planning") for pages generated from macros, set after all macros are placed;
  * several macros per page, the margin, the spacing and the vertical arrangement, replacing the constants of T7.28.

  The structure-identifier, page-name and cross-reference-prefix settings are left out until something reads them.
* **Exchange** is JSON (templates with values, parts and sub-lists), as for harness data, not the reference's XML.

### Pre-planning reports and checks (T7.33; PRE-034…036, PRE-041, FDEF-053)

* **Report records, not new machinery.** The eight pre-planning form types of FDEF-053 become report types whose
  records follow the existing record model (`report_preplanning`):
  * *structure segment overview / plan*: a record per structure segment; the plan gives each directly subordinate
    segment a row, the structure segment as header object and page break;
  * *planning object overview / plan*: a record per planning object with its parts, part references, PLC rows, linked
    functions, pages, superior and subordinate segments, source and target; the plan breaks the page per object;
  * *segment template overview / plan*: a record per template, the plan a row per segment using it;
  * *pipe class / substance overview*: a record per template of that kind.

  Data elements map to classes by name (segments, templates, PLC rows), so form placeholders offer their properties.
* **Totals are derived, never stored.** A segment's own I/O counts come from its PLC rows: binary output, analog output,
  binary input, counter input and analog input, by direction, the counter flag and the data type (`BOOL`/`BIT`/empty
  is binary, anything else analog). The `total_*` properties sum a segment and every segment below it: the I/O counts,
  power consumption, calculation value and the three expenditures (read as numbers; text that is no number counts 0).
  The VDI 3814 function list is the planning object overview with a form placing these properties.
* **Hook-ups are the assembly/module overview.** Part references at segments join it; references held by segments
  give one block per assembly, so a device filter on the product group "hook-up" outputs one page per used hook-up
  assembly.
* **Depth checks (PRE-041)** are a project setting holding JSON rows: a message name, a segment definition (a
  definition name, a basic kind, or empty for all) and up to ten mandatory property keys. A property fails when it is
  empty, false, or the "undefined" code 0 of a choice. Each failure is one message (check 23004, the row's name as
  text). Segments of a definition marked "do not use anymore" are reported too (check 23005).

### P&I diagram pages (T7.34; PRE-042…045, PRE-053, FDEF-029…042, EDT-006)

* **Process engineering definitions** are generated from the spec tables by the same generator as fluid power
  (`tools/gen_area_definitions.py`), every point a process point.
* **The P&I page** already counts grid units from the lower left (GED-003); nothing rotates it.
* **Loops on P&I pages are segment placements**, as segments on pre-planning pages are, not functions: a PCT loop has
  no parts or function templates to make functions from (PRE-007), and its placement is a box the user sizes. Place
  in the pre-planning navigator draws one on a P&I page as on a pre-planning page.
* **The PCT type matrix (PRE-044)** is the loop's implementation (general, control system, process computer, PLC) by
  activation site (on site, measuring station, control room, both not visible). The instrument symbol is drawn from
  the cell, not taken from a symbol library: a circle, a circle in a square, a hexagon, or a diamond in a square, with
  none, one or two lines across, dashed where not visible (after ISA 5.1 / EN 62424). The type is read when drawing,
  so changing implementation or activation site changes the symbol at once. A cell's number (1 to 20) names it.
* **Shortened designations (PRE-045)**: a loop's placement inside the box of a superior structure segment shows the
  part of its full designation below that segment; elsewhere the part below its own nearest structure segment after a
  `>`.
* **Colouring (PRE-042)** is applied when the page is drawn: on P&I pages, placements and functions linked to a segment
  with a colour take it, while the project setting is on.
* **Fill patterns (PRE-053)** keep their GED-054 model; `format::fill_choices` limits what may be chosen: patterns
  only for graphical elements on P&I pages, else no fill or a single colour, a pasted pattern only removable.
* **Additional representation types (EDT-006)** are three new representation types appended to the list, so stored
  codes keep their meaning. A project setting per type names the type its placements refer to; such a placement and
  the exact counterpart (definition and designations) refer to each other pair-style, and nothing shows without one.

### P&I macros and display (T7.37; PRE-054…057, EDT-051~, NEWS-026)

* **Variant exchange keeps identities by the macro exchange's own pairing** (MAC-010: macro ID, then position or
  definition). What P&I adds is the *delete planning objects* step: the segments the old variant placed that have no
  placement left are listed with action delete (default) or none, and where they are still used (pre-planning page,
  linked functions). Deleting takes their subordinates and placements; none leaves them.
* **Colour and visibility (PRE-055)** are resolved when the page is drawn, walking from the linked segment up: at
  each segment its layer (`layer_for_color_and_visibility`) wins over its colour; the first segment with either
  decides. A switched-off layer drops the linked components and placements from the page; connection lines are drawn
  apart and stay.
* **Block properties (PRE-057, EDT-051)**: segments and piping definition points join the classes with block
  properties, their own properties at level 0 and the project above. A PCT loop without a format of its own takes the
  project's PCT loop format (`block_property_format_pct_loop`), a loop function its own, other segments the
  pre-planning one, piping definition points the piping definition one.
* **The P&I library (NEWS-026)** is drawn in code like the starter library, on a 5 mm grid: pumps, compressors,
  fans, shut-off and check valves, crushers and containers with process engineering definitions, machines and valves
  horizontal with the outlet first. Its half-size twin is the same library scaled by the existing library scaling, so
  names, numbers and definitions are equal by construction.

## Consequences

* T7.27 adds planning object data (PLC addresses, documents, macros, function templates) on this tree. T7.28 adds the
  links that generate detailed planning.
* Copying a segment to another project brings its user definitions along (PRE-005); copying segments comes with the
  pre-planning navigator's clipboard, later.
