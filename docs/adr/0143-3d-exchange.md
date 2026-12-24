# ADR-0143: 3D exchange and production planning

**Status:** accepted (2026-11-20) · **Spec:** P3D-047, AUTO-029, API-039, MFG-039, MFG-040, MFG-019, NEWS-019,
NEWS-029 (T8.29) · **Builds on:** ADR-0120 (part models and STEP), ADR-0124 (model views), ADR-0126 (machining
exports), ADR-0142 (AutomationML)

## Context

Layout spaces go to other CAD systems (STEP), to viewers (VRML, glTF) and to building models (IFC) (P3D-047, AUTO-029).
Enclosures modelled elsewhere come in as protected *design spaces*, and go back out with the parts placed in them
(MFG-039, MFG-040). Production planning takes enclosure machining and selected layout spaces (MFG-019, NEWS-019).

The project keeps triangle meshes, not exact B-reps (ADR-0120). JT has no open reader or writer, so ADR-0120 already
left it to Phase 9.

## Decision

### One mesh source, four writers (P3D-047)

* **`export3d::solids` gives each layout space's items as world-space triangle meshes.** Each mesh carries its name,
  device tag and part number.
* **Three degrees of detailing:**
  1. one enclosing cuboid of everything;
  2. one cuboid per item;
  3. the items' own meshes.
* Hidden items are left out.
* Routing connections, cut-outs, locked areas, routing aids and auxiliary lines are not items, so they are never
  exported.
* **The writers, all in `seized-io`:**
  * **STEP** is faceted. Each item is a `MANIFOLD_SOLID_BREP` of planar `ADVANCED_FACE` triangles with shared line
    edges, in one AP214 `ADVANCED_BREP_SHAPE_REPRESENTATION` per file. Our own import reads it back (ADR-0120). No
    analytic surfaces are written, as the spec allows.
  * **VRML 97** writes one `IndexedFaceSet` per item. The `.wri` side file numbers the items with a part number or a
    device tag `ID000001…`, and the same ids are the VRML node names.
  * **IFC 4** writes `IFCTRIANGULATEDFACESET` geometry:
    * the enclosure as `IFCELECTRICDISTRIBUTIONBOARD` with a property set holding its enclosing cuboid's height,
      width and depth and its full weight;
    * other items as `IFCBUILDINGELEMENTPROXY`.
    * A layout space without an enclosure is refused.
  * **glTF 2.0** writes one mesh per item, with the buffer embedded as a data URI.
* **One file per layout space.**
  * File names come from the layout space's name or a consecutive number, as in ADR-0126.
  * Schemes are per user, as for every export, and hold the format, the degree of detailing, the output directory and
    the naming.
* **IFC's object filter and property mapping tables, and their import from Excel, are not built.** IFC exports the fixed
  enclosure set.

### Actions (AUTO-029, API-039, NEWS-029)

* **`export3D`:**
  * `TYPE` is STEP, VRML, IFC or GLTF. JT is refused, naming Phase 9.
  * The layout spaces come from `INSTALLATIONSPACENAMEn` and `STRUCTUREn`, or from the whole project.
  * `DESTINATIONPATH` is created when missing.
  * `EXPORTSCHEME` and `SEPARATEFILES` are accepted.
* **`import3d`:**
  * `TYPE` is STEP (ADR-0120's import) or DESIGNSPACE.
  * `IMPORTFILE`, `SCHEME`.
* **`route`** (NEWS-029) is a new action:
  * `MODE` is `DUCT` (the default: the routing path network, RTE-002) or `FREE` (free routing, ADR-0136), which never
    uses a duct.
  * `CONNECTIONS` names connection ids separated by semicolons; empty routes every routable connection.

### Design spaces (MFG-039, MFG-040)

* **Import (MFG-039):**
  * A STEP file becomes a new layout space named after the file.
  * It holds an enclosure item, function definition *enclosure*, with the imported items below it, not nested further.
  * The items are protected: properties stay editable, but the items cannot be moved or deleted (DEV-062).
  * Mounting surfaces are generated on the items' planar faces (P3D-027). Each surface gets its bounding rectangle as
    its field size.
* **Export (MFG-040):** per layout space, a folder named after it holds
  * one STEP file per placed part: the item's mesh in its own coordinates, named `NNN_<designation>.stp` in navigator
    order so items sharing a designation stay apart;
  * one XML file, in a layout of our own, listing every item:
    * its name, device tag, part number and world placement (translation and unit quaternion);
    * its STEP file;
    * its machined fields with their cut-outs in the machining list's field coordinates.
  * Items with neither a model nor stored bounds have no geometry and are left out.
  * `export3D` takes `TYPE=DESIGNSPACE`; *Design space…* exports the open layout space.
  * The scheme's file-name, format-version, auxiliary-element and simplified-representation settings are not built.

### Production planning (MFG-019, NEWS-019)

* **The AutomationML enclosure machining (ADR-0142) leaves out parts whose generic product group is *Undefined* or
  *Process engineering*.**
  An empty generic product group counts as *Undefined*. Items without a part go out.
* **The production-planning export** writes the AutomationML of the layout spaces selected in the navigator (ctrl-click),
  or the open one when none is selected, or of all layout spaces with *Apply to entire project*. `ExportEnclosureMachiningAml`
  with `WHOLEPROJECT=0` takes the same selection.

## Consequences

* One mesh source feeds every format. A better tessellation improves them all.
* Real files from the receiving systems were not available. The writers follow the formats' public schemas, but
  KNOWN-GAPS records that they are not verified against those systems.

## Amended 2026-12-23: metres and y upwards in glTF and VRML (T14.34)

Both standards prescribe metres with y upwards; the writers gave millimetres with z upwards, so other programs showed a
cabinet a thousand times too large and lying on its back. glTF nodes now have a matrix and VRML a `Transform` that turn the
meshes, whose numbers stay as they were: our own viewers and the markups on them read those.
