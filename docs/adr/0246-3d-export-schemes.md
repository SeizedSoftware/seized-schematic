# ADR-0246: 3D export schemes, IFC mapping and design space definitions

**Status:** accepted (2026-12-23) · **Spec:** P3D-047, MFG-019, MFG-039, MFG-040 (T14.11) · **Builds on:** ADR-0126
(output rules of the machining exports), ADR-0143 (3D exchange), ADR-0161 (STEP protocols), ADR-0244 (STEP reader)

## Context

ADR-0143 wrote every item of a layout space into one file, with a scheme of three values. The options of the schemes, the
IFC mapping and the define items step were open. Reading our files with other programs also showed two faults:

* OpenCascade 8 read our STEP solids as loose faces: a cuboid came back as six shells of two triangles. The models have a
  vertex per face at sharp edges, and the writer took each as a point of its own.
* Every IFC file had the same GlobalIds, counted from 1, and an enclosure's property sets collided with items beyond the
  5,000th. A building model identifies elements by them.

Neither writer escaped characters outside ASCII, so umlauts in names arrived broken.

## Decision

**Schemes.** The options are in the existing per-user schemes, stored as JSON with defaults for what an older scheme does
not have. The design space export, the design space import and the AutomationML export get a scheme group of their own.
File names and subdirectories follow the rule of the machining exports (`machining::Output::paths`): a number, a
designation, or properties of the enclosure, the layout space and the project, with separators in single quotes.

**STEP content** (`export3d::content`).

* *Separate export per enclosure* gives a file per outermost enclosure and per free mounting panel. What belongs to neither
  goes into a file of its own instead of being dropped.
* *Only the external representation* keeps the enclosure, what is directly on it, and what stands out of its box by more
  than 0.5 mm, such as a lamp in the door. The mounting panel is directly on it, so it is kept although a closed door
  hides it. For a free panel everything mounted on it stands out, so all is kept.
* A macro that contains an enclosure is not reduced to a cuboid: the whole export would be one box.
* Auxiliary elements are polylines in a wireframe representation beside the solids, not thin solids: a receiver can hide
  them, and they have no volume. Routed connections are tubes with their wire's diameter, 2 mm where the part has none.
* Coordinates that are written the same are one vertex, so faces share their edges and a closed model arrives as a solid.

**STEP versions** AP203, AP214 CD, DIS and IS, and AP242 differ in the header and the application context. The texts are
those OpenCascade writes for the same choices.

**IFC** (`export3d::ifc`, `seized_io::export3d::ifc`).

* Versions 2x3 (TC1), 4 and 4.3 (ADD2). The layout space is a building on a site; enclosures stand in it and hold their
  items. IFC 2x3 has no tessellated geometry and only general classes for electrical devices: it gets surface models and
  the next more general class.
* The object table is searched from the top. By default only enclosures have geometry; everything else is written with
  its properties, as the requirement asks. ADR-0143 wrote a cuboid for every item.
* The doors stand open at a right angle. The models have no hinges, so the hinge is taken from the geometry: the door's
  vertical edge beside the enclosure, on the side farther from its middle, on the left for a door over the full width.
  What is mounted on the door turns with it. An enclosure generated as one body has its door in the same mesh and stays
  closed. The dimensions are those of the closed enclosure.
* A GlobalId is the item's own UUID, or a hash of it and the relation's role: the same item keeps its id in every export.
* Property sets come from a table with the columns set, property, and unit or value type (Excel or CSV). An unknown unit
  is refused with its row. Our own sets are called `SeizedSchematic_…`, since `Pset_` belongs to the standard.

**Design space import** asks what each object is before it is added: function definition, item name and whether the
enclosure stands on it. The scheme's table answers for known CAD designations, with `*` and `?`. The enclosure now gets a
placement area under the marked objects, or under all, so it can be placed.

**Overwriting** is asked once for all files of a run, before the first one is written.

## Checked

* IFC files of all three versions with every object class: ifcopenshell 0.9 finds no violation of the schema or its rules,
  and builds the geometry of every element.
* STEP files of all five versions with solids and lines: OpenCascade 8 reads valid solids and the lines.
* Not checked: the receiving programs themselves (RiPanel Processing Center, the CAD add-ins that read a design space,
  building model software).

`SEIZED_EXPORTS=<directory> cargo test -p seized-io --lib export3d` keeps the files of the tests, to check them again.

## Consequences

* A STEP export with the Default scheme leaves out what is inside a closed enclosure, and an IFC export the geometry of the
  devices. Both are options of the scheme.
* All files of a run are held in memory until they are written.
* JT stays out (ADR-0145).
