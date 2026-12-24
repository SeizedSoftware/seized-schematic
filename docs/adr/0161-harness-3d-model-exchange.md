# ADR-0161: 3D model exchange for library windows and harness documents

**Status:** accepted (2026-11-23) · **Spec:** HLIB-055, HPRJ-041, HPRJ-042 (T10.22) · **Builds on:** ADR-0120 (part
models and STEP), ADR-0143 (3D exchange), ADR-0156 (harness 3D documents), ADR-0160 (library part
windows) · **Amended by:** ADR-0288 (more formats)

## Context

A library part's 3D window (ADR-0160) and the harness 3D documents (workspaces and workdesks, ADR-0156) exchange
geometry with mechanical CAD. Exports go to STEP in the protocol the user chooses (AP242 by default, AP214, AP203), to
glTF, STL, OBJ and VRML. Imports come from STEP, glTF, STL and OBJ; an imported model keeps its tree of assemblies and
parts, its parts' custom properties, and can be made transparent, cut and scaled.

The spec lists many more formats (3MF, ACIS, IGES, JT, Parasolid, PRC, U3D, DWG, CATIA, Creo, Inventor, NX, Revit,
Rhino, Solid Edge, SolidWorks …). Most have no public specification, and none has a reader or writer in Rust that we
could take on without a large native dependency.

## Decision

### Exports

* **One mesh source.** A 3D window exports its visible bodies, inserted items and imported bodies as world-space
  triangle meshes (`export3d::Solid`); a 3D document exports its placements' meshes. Logic objects (handles, mounting
  points, leading paths, clip points) and auxiliary objects are never exported.
* **The "3D exportable" flag.** Each placement in a 3D document carries it. When it is not set, the default for the
  item type applies; the defaults live in the data exchange settings. Parts not exportable are left out, together with
  what they hold.
* **STEP stays faceted (ADR-0143), with the protocol chosen.**
  * AP242 is written with the `AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF` schema, AP214 with `AUTOMOTIVE_DESIGN`,
    AP203 with `CONFIG_CONTROL_DESIGN`.
  * The geometric and topological entities are the same in all three (ISO 10303-42), so only the header and the
    application context differ.
  * Our STEP import (ADR-0120) also accepts AP242 files: the entities it reads are the Part 42 ones, whichever
    protocol names them.
* **STL** is written binary (80-byte header, little-endian `f32`), and read binary or ASCII.
* **OBJ** is written with one `o` group per solid; its reader takes `v`, `f` (polygons fanned into triangles,
  negative indices allowed) and `o`/`g` groups.
* **glTF and VRML** reuse ADR-0143's writers.

### Imports

* **The readers are our own,** in `seized-io`, with no new dependencies: STL, OBJ, and glTF 2.0 with embedded
  (data-URI) buffers or a binary `.glb`. A glTF file pointing to external buffer files is refused with that reason.
* **Every reader gives the same tree:** the imported file as the top node, then assemblies, then parts, each part
  with its mesh in the file's coordinates (node transforms are applied while reading). Names and custom properties come with it: glTF `extras`, and STEP product
  names.
  * **STL has no structure:** it imports as one part under the file node.
* **Custom properties become free properties** (HPRT-007: named, typed text) of the imported node, in a 3D window
  and in a document alike. User-defined properties (ADR-0032) need a project-wide definition per name, which an
  import cannot create for every name a file brings.
* **Refused formats are named.** Any other extension gets a message naming the format and saying that it has no
  public specification Seized Schematic can read or write. `KNOWN-GAPS.md` lists them.

### Storage

* **In a library window,** each imported part is a window object (ADR-0160) holding its mesh in the part-model encoding
  (ADR-0120's `Model::encode`) as base64 text.
  * The mesh therefore travels with the part through export, import (T10.16) and multi-user locks, which ADR-0160
    requires.
  * Assemblies and the file node are groups.
  * Embedding gives up the deduplication that ADR-0120's content-addressed files give projects. Library parts rarely
    share imported meshes, and a file beside the library would break the exchange file.
* **In a 3D document,** an imported model is a placement of the new item type *imported model*, listed under Parts.
  * Its parts are child objects that refer to content-addressed mesh files in the project's `models/` directory
    (ADR-0120), as layout spaces already do.
  * The model carries a transparency in [0, 1] that its parts inherit unless they set their own; the viewport draws
    with that alpha.
  * It also carries *Allow cutting* (on by default) and a uniform scale.

## Alternatives considered

* **OpenCascade for the proprietary formats:** rejected for the reasons ADR-0120 gives: a C++ toolchain, binary size,
  and packaging on every platform. Its coverage of ACIS, IGES and others would come with those costs.
* **External mesh files for library windows:** rejected because they would not travel with a part's export file.
* **Exact B-rep STEP:** we store meshes (ADR-0120), so faceted STEP is what we can write honestly.

## Consequences

* An AP242 export of a 3D window reads back through our own import with the same bodies.
* Proprietary and unspecified formats stay out of scope until a pure-Rust reader exists. The refusal message keeps
  this visible.

## Amended 2026-12-23: the unit of glTF (T14.34)

The glTF reader took the numbers of a file as millimetres. It now reads metres with y upwards, as the standard says, and
turns them into millimetres with z upwards. glTF files written by a build before this date come in a thousand times too
large; export them again.
