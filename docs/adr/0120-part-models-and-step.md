# ADR-0120: Part models and STEP import

**Status:** accepted (2026-11-20) · **Spec:** P3D-048, P3D-026, DEV-062~ (T8.3) · **Builds on:** ADR-0001 (project
storage), ADR-0034 (change protection), ADR-0118 (3D viewport), ADR-0119 (3D scene model) ·
**Amended by:** ADR-0244 (the reader, unsupported entities, colours, the import in the background)

## Context

3D part models come from manufacturers as STEP files. They are imported into a new layout space of a macro project,
turned into logic items, united, given device logic (T8.4) and stored as macros. Later tasks need more than pictures:

* mounting surfaces are generated from planar faces (P3D-027);
* drilling and snapping use cylindrical faces and edges (T8.6, T8.22).

The 3D view (ADR-0118) draws triangle meshes. A STEP reader must parse the file and tessellate its B-rep at the
degree of detailing the user chose.

## Decision

### Reading STEP

* **Reader:** `truck-stepio` 0.3 reads the file and `truck-meshalgo` 0.4 tessellates it, in `seized-io`. Both are pure
  Rust.
  * A prototype read and tessellated a hand-written AP214 cylinder: one cylindrical face and two planar faces, in the
    right bounding box.
  * **OpenCascade bindings are rejected:**
    * they need a C++ toolchain in the build;
    * they produce a large binary;
    * they add packaging cost on every platform;
    * all this for better coverage of unusual entities only.
* **Accepted files:** only AP203 (`CONFIG_CONTROL_DESIGN`) and AP214 (`AUTOMOTIVE_DESIGN`) are accepted, judged by
  `FILE_SCHEMA` (P3D-048). Any other schema is refused, and the refusal names it.
* **Unsupported entities:** `truck` silently skips entities it cannot read. A silent skip would show as a part with
  holes. So before converting, the importer walks every entity reachable from the solids' shells. If one has a type
  `truck` does not read, the file is refused and the refusal names that entity type, for example
  `OFFSET_SURFACE (#412)`.
* **Panics:** `truck`'s conversion is third-party code running on untrusted input. It runs inside `catch_unwind`. A
  panic refuses the file with a message; it does not end the program.
* **Units:** the length unit of the representation context is read.
  * SI prefixes and the conversion-based inch are converted to mm.
  * Any other unit refuses the file, and the refusal names the unit.
* **Assemblies:** `truck` does not apply placements, so the importer does it.
  * It follows each `CONTEXT_DEPENDENT_SHAPE_REPRESENTATION`'s `ITEM_DEFINED_TRANSFORMATION`, which maps the child
    placement onto the parent placement.
  * It composes these transforms up to the root shape representation.
  * A representation used several times gives one object per occurrence.
* **Objects:** each solid (`MANIFOLD_SOLID_BREP`, or a shell of a `SHELL_BASED_SURFACE_MODEL`) is one object of the
  file.
  * An object is named after its solid's name, or else after its product.
  * The file's own name names the layout space.

### Import settings

The import settings are project settings (P3D-048).

* **Function definition:** the definition given to each imported object. The default is *Part placement, general
  device*. The library has no *normal item* definition, so this is the nearest one.
* **Degree of detailing:** five steps, from coarse to fine. The tessellation tolerance is the object's
  bounding-box diagonal times 2 %, 1 %, 0.5 %, 0.25 % or 0.1 %.
* **Separate items:**
  * **Ticked:** each object becomes one logic item.
  * **Unticked:** all objects are merged into one item.
  * **Assemblies:** the setting is ignored and assemblies are always separated (P3D-048).
* **Correct normal vectors and orientation:**
  * Each closed object whose signed volume is negative has its triangles flipped, so no face points inward and
    renders transparent.
  * Open objects are left as they are.
  * The setting cannot be combined with *Separate items* (P3D-048); the dialog greys out the other option.

### Stored meshes

* **What is stored:** the tessellated mesh, not the exact B-rep. Later tasks need only faces and edges, and storing
  the B-rep would tie the project format to `truck`'s types.
* **Mesh file:** a small binary format defined in `seized-geom` (`mesh_file`). It holds:
  * positions in mm as f32, in the object's local coordinates;
  * triangles as u32 indices;
  * face groups: a triangle range with a tag, either *plane* (origin and normal), *cylinder* (axis point, axis
    direction, radius) or *other*;
  * feature edges: the B-rep edges as polylines, for snapping and hidden-line views later.
* **Content addressing:** each mesh is a file under the project's data directory, `models/<sha-256>.szm`.
  * It is written once and never changed.
  * Equal meshes share one file, and copying a placement copies only its reference.
* **Placements** refer to a mesh by its hash. They also store their rigid transform as ADR-0119 decided: translation
  in mm, plus a unit quaternion.

### Logic items and Unite

* **Logic items:** each imported item is a function with the *3D mounting layout* representation (ADR-0119) in the
  new layout space. It carries the configured function definition and its object's name.
* **Unite (P3D-026):**
  * It merges the selected items of one layout space into one item. Their meshes are concatenated, after being
    transformed into the first item's frame, and stored as a new mesh file.
  * The geometry is not combined by Boolean operations.
  * The originals are removed in the same command, so Undo straight afterwards separates the items again.
  * Nothing else can separate them, so after another action they stay one item.

### Change protection

* **On import:** the items are given the automatic change protection source *3D import* (ADR-0034, DEV-062). Edits
  are refused until the protection is lifted.
* **The layout space itself is not protected by the import.** Protection is hierarchical. Protecting the layout space
  would also protect components added to it later, but DEV-062 keeps adding them allowed.
* **Manual and working-section protection:** layout spaces are added to the protectable classes, so they can be
  protected this way.

### Not decided here

* **JT** is left to Phase 9: there is no open Rust reader or writer.

## Consequences

* The build gains `truck-stepio`, `truck-meshalgo` and their `truck-*` and `ruststep` dependencies, and `sha2`, which
  is already in the lock file.
* **Coverage:** files using entities `truck` does not read are refused rather than imported with holes.
  * Known cases are offset surfaces, trimmed curves and faceted B-reps.
  * Users can re-export such files from their CAD system with plain B-spline surfaces.
* **Files no longer referenced:** mesh files whose placements are all gone stay on disk until the project is
  reorganized.
* **Rendering:** the 3D view builds its scene from the placements of the open layout space. Mesh files are loaded
  once per hash.
