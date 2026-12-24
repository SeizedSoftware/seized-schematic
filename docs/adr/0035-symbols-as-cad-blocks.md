# ADR-0035: Symbols as CAD blocks, and repairing the DXF writer's output

**Status:** accepted (2026-11-05) · **Spec:** PAGE-039, PAGE-040 (and PAGE-027)

## Context

DXF/DWG export (ADR-0017) writes pages as plain CAD entities. PAGE-039 asks for an option to export each placed
symbol as a CAD block, with its OpenPlan properties as block attributes; with the option off, no block references
appear. PAGE-040 lets the scheme rename the attributes (a designation, the attribute's name in CAD) and give them a
command prompt. Properties the scheme does not list are still exported, under a default name. Forms and plot frames as
blocks, and the dynamic report areas of forms, come with forms in Phase 5.

The `dxf` crate (0.6.2, the latest release) writes attributes wrongly from R13 on. It marks every ATTRIB and ATTDEF
as a multi-line attribute and follows each with an empty MTEXT entity whose handle is 0. CAD readers refuse such a
file, and the crate's own reader loses the attributes. Testing the exported files with an independent reader (ezdxf)
turned up more defects, several of them in every export since Phase 2:
* ENDBLK gets its BLOCK's handle.
* The SEQEND of a polyline or insert inside a block keeps handle 0.
* Table heads have no handle.
* Every entity's transparency is written as 0, which is not a valid value.
* R12 files get R13 subclass markers, so readers miss the names of table entries.
* Light-weight polylines (rectangles, polygons, sectors) are left out of R12 files.
* An entity naming the "Standard" style adds a second style beside the drawing's STANDARD. CAD treats the two
  names as one.

## Decision

* **One block per placed symbol.** The block's base point and the insert's location are both the symbol's insertion
  point. The block's entities therefore keep their page coordinates, as named blocks do (GED-056).
  * The block name is `<library>_<symbol name>_<variant>`, made unique in the file.
  * A symbol inside a named block is inserted into that block.
* **Attributes from every property with a value** of the component (its registry definitions, geometry excepted),
  derived values included: the displayed and full DT, and block properties.
  * A property placed on the page becomes a visible attribute, where its text stands and in its look. Its text is
    not written a second time.
  * The others become invisible attributes at the base point, when the scheme's "Export invisible attributes" is
    on.
  * The attribute definitions go into the block, the attributes onto the insert.
* **Naming lives in the scheme's map** (`Maps::attributes`, keyed by element class and property). An unlisted
  property is named by its key. Tags are written in capitals without spaces; slotted properties append the slot
  (`CONNECTION_POINT_DESIGNATION_2`). The prompt defaults to the property's name in the user's language.
* **Import** reads an insert's visible attributes as texts, so a block-mode file re-imports with its device tags.
* **The writer's output is repaired after saving** (`dxf::repair`), one pass over the code pairs, for each defect
  listed above. R12 polylines are written as POLYLINE with vertices; style names resolve without case.
  * With the repair, files of R12, R2000 and R2018 read strictly in ezdxf with no audit errors and no fixes.
  * Unit tests check the repaired structure: unique handles below the seed, no multi-line records, no code 100 in
    R12, handles on table heads, attributes reading back.

## Alternatives

* *Vendoring a patched `dxf` crate:* fixes the defects at their source, but it means carrying a large generated
  library and merging upstream releases into it.
* *Blocks for R12 only,* the one version the crate writes attributes correctly for: users choose newer versions,
  and the other defects would remain.
* *Writing DXF without the crate:* rejected in ADR-0017, and still so.

## Consequences

* `repair` depends on how the crate writes. A crate upgrade has to run the repair tests. When the crate writes these
  records correctly, each rule should be removed: every rule only acts on the defect's exact pattern, so it would
  then simply do nothing.
* Attributes on inserts are written on layer 0: the crate stores an attribute without the entity data that carries
  a layer and colour. The attribute definitions inside the block keep the mapped layer and colour.
* None of this has been opened in AutoCAD or another commercial CAD system here. ezdxf is the independent check.
* Ellipses and images are still left out of R12 files, which have no such entities. PAGE-027 allows that.

## Amended 2026-12-23: every DXF file, and pictures (T14.34)

The repair now goes over the NC-DXF and copper files too, which had been written without it. A drawing with a picture could
not be read by ezdxf: the crate writes one code of the image definition wrongly and leaves out the root dictionary and
the list of images. The repair adds them. ADR-0313 checks all versions every week.
