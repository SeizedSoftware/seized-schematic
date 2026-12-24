# ADR-0126: Machining exports

**Status:** accepted (2026-11-20), extended by ADR-0251 · **Spec:** MFG-001, MFG-002, MFG-003, MFG-014, MFG-015, MFG-016, AUTO-035~ (T8.24
part 1); MFG-017, MFG-018, RPT-016~ (part 2) · **Builds on:** ADR-0138 (drilling patterns and cut-outs),
ADR-0128 (device logic), ADR-0005 (schemes), ADR-0122 (wire fabrication schemes)

## Context

Every machining export works the same way (MFG-001, MFG-016). The user selects items in the layout space and picks a
machine scheme. One file per machined field is written, and a summary lists what was not exported and why. The
exports differ in their file formats:

* NC files for several machine families (T8.25);
* NC-DXF;
* the 1:1 drilling template;
* later, the copper and pipe-bending exports.

What is machined is the same for all of them. It is the holes, threads, rectangles and outlines that drilling
patterns and placed cut-outs (ADR-0138) put on the surfaces of NC-relevant items, in the coordinates of the surface's
field.

## Decision

### One machining list, many writers

* **`machining::fields` builds a machine-independent machining list once.** Each writer turns the list into its own
  format.
* Drill exceptions, tool tables and protection rules (T8.25) will be stages between the list and the writers. They
  are shared, not written into each writer.

### What is machined (MFG-002)

* **The selection.**
  * Selecting an item takes along everything below it.
  * A selected mounting surface stands for its item.
  * *Whole project* takes every item of every layout space.
* **NC relevance.**
  * An item is NC-relevant when its *Machining* flag (`machining`) is set.
  * Without a stored value it defaults on for items whose function definition generates mounting surfaces (bodies,
    mounting panels, doors, panels, partitions, floor sheets, flange plates) and for length-variable items. It
    defaults off otherwise, so a chassis is not machined.
* **The receiving surface decides.** A hole is made where the surface the item is mounted on is NC-relevant, whatever
  the mounted item is. So a duct on a panel gives holes and the same duct on a chassis does not.
* **A field** is one mounting surface of an NC-relevant item that has something to machine.
  * Its rectangle is the surface's stored field size (P3D-027).
  * Surfaces of items whose definition generates surfaces get the surface's extent as their field automatically.
  * Other surfaces, such as those of macro items, need a stored field size. Without one they are reported and not
    exported.
* **A field's features.**
  * They are the surface's pattern holes and its placed cut-outs, relative to the field's bottom left.
  * Pattern holes in restricted cut-out areas are already left out by `surface_holes`.
  * Features outside the field are reported, not exported.
* **Length-variable items.**
  * An NC-relevant rail or duct with a drilling pattern of its own is a field of its own: its length by its profile
    width, with its own holes.
  * **The zero position** (MFG-003) is a project setting, horizontal *Left* (default) or *Right*, vertical *Top*
    (default) or *Bottom*.
    * The item's direction in world coordinates decides which applies: exactly horizontal (along world X) or exactly
      vertical (along world Z).
    * When the item's start is not the chosen side, positions are mirrored along it (x' = length − x, angles negated).
    * Other directions keep the item's own start.

### Checks (MFG-002)

* **Field sizes:** NC-relevant surfaces with something mounted but no field size.
* **Mounting check:** every placement on an NC-relevant surface whose part has no drilling pattern, or names a pattern
  the project does not have.
  * A placement with *item requires holes in mounting surface* explicitly off is exempt.

Both checks run before every export and appear in the summary. They are also available on their own.

### Schemes (MFG-001, MFG-016)

* **Each export kind has a scheme group of company-level schemes:** `machining.nc_dxf` and
  `machining.drilling_template`.
  * Each has a shipped *Default*.
  * New, copy, delete, import and export work as for every scheme (ADR-0005).
  * The values are one serialized struct, as for wire fabrication (ADR-0122).
* **Common to all:**
  * the output directory (path variables allowed);
  * the file naming: consecutive number, item designation, or properties of the item then the project;
  * the subdirectories: none, the project structure (the item's structure designations), or properties.
  * Names are sanitised, and a repeated name gets `_2`, `_3`, and so on.
* **NC-DXF (MFG-014):**
  * the AutoCAD version;
  * the field, drawn as a rectangle or not;
  * drill holes as a circle and/or a diameter text with a prefix, and their export mode: always hole, always
    outline, or small as hole and large as outline above a limit diameter;
  * threads as a circle and/or text with the core-hole (DIN 13-1) or nominal diameter;
  * outlines on/off;
  * a layer name and colour for each.
  * The item silhouettes and the copper bending groups are not written yet.
* **Drilling template (MFG-015):**
  * the edges around the field;
  * the dimension text prefixes D, M, W, H, X, R, a.
  * The page is the field plus the edges at 1:1, so a print at 100 % lays on the panel.
* **Drill exceptions** are T8.25's.

### Writers

* **NC-DXF** is written in `seized-io` with the existing DXF library, as for page export (ADR-0017).
  * A circle is written as a circle.
  * A hole written as an outline becomes a closed polyline of two half-circle bulges, which is exact.
  * Rectangles, slots, hexagons and octagons become closed polylines from the shared `machining::contour`.
  * User outlines take their contour from the outline file. The caller resolves it, and an unresolved outline is
    reported.
* **The drilling template** is a one-page PDF of the field plus its edges at 1:1, drawn through the existing PDF
  surface. It shows the field's border, each hole as its circle with a centre cross and labelled with its prefix and
  size, and contours as rings.

### The run and its summary (MFG-001)

* `ExportNCData` and the export dialog take the kind, the scheme, the output directory, the selection or the whole
  project.
* The summary gives:
  * the scheme;
  * the files;
  * the fields and features exported;
  * every item or surface not exported, with its reason;
  * the check results.
* Nothing is written to the project.

### 2D drilling views and the cut-out legend (MFG-017, MFG-018)

* **A drilling view is a model view (ADR-0124) flagged `model_view_drilling_view`.**
  * It keeps the model view's name, layout space, basic items, scale, rotation, frame, frozen state, update, outdated
    notice and numbering.
  * Only its content differs.
* **Its items:**
  * each basic item, or the next item above it that is NC-relevant;
  * a basic surface stands for its item;
  * without basic items, every NC-relevant item of the layout space.
* **Its content is the machining list's surface fields** (the same `machining::fields`), laid side by side 50 mm apart.
  * Each field is drawn as its rectangle.
  * Each feature is drawn as its contour (`machining::contour`).
  * A user outline, whose file the core cannot read, is drawn as a cross at its origin.
  * The fields are scaled and turned into the frame like any model view.
* **Rail and duct fields are left out.** They are machined on the item itself, not on the surface the view shows.
* **The signature** is the fields' data. A moved device or a changed cut-out marks the view out of date. Update
  regenerates it, and a frozen view refuses Update.
* **The cut-out legend** is the report type `cut_out_legend`, with the form type the catalogue already has.
  * With each update, a drilling view generates one record per cut-out on its page: an object of the drilling pattern
    item class, carrying the cut-out keys (type, subtype, X, Y, angle, dimensions, outline) in field coordinates.
  * The form's *cut-out* element reads these records.
  * Each drilling view not suppressing its legend gives one page break, its rows in drawing order.
  * A drilling view's suppress flag is the model view's suppress-legend flag. It suppresses the cut-out legend, and the
    enclosure legend skips drilling views.

## Consequences

* T8.25's machine families add writers and the shared stages. They change neither the list nor the checks.
* Holes are always derived from the current placements and parts. A re-export after a change gives the new holes.
* 2D drilling views and the cut-out legend (part 2) read the same fields.
