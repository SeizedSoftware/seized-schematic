# ADR-0288: More 3D model formats, read and written by our own code

**Status:** accepted (2026-12-24) · **Spec:** HLIB-055, HPRJ-041, HPRJ-042 (T14.25) · **Amends:** ADR-0161 (its list of
refused formats) · **Builds on:** ADR-0120 (STEP import), ADR-0246 (IFC export)

## Context

ADR-0161 refused every format outside STEP, glTF, STL, OBJ and VRML, as having no public specification or no reader in
Rust. For many of them that is not so: their specifications are public, and the mesh or surface part of each is small
once the STEP import's surfaces and its reader of ISO 10303-21 files exist.

## Decision

| Format | Read | Written |
|---|---|---|
| Compressed STEP (`stpz`) | ZIP or gzip | ZIP, as the CAx-IF recommended practice says |
| 3MF | Core specification: objects, components, build, units | the same, one object per solid |
| IGES 5.x | trimmed and bounded surfaces, bounded planes, solid B-reps, subfigures, groups | bounded planes in groups |
| IFC 2x3, 4, 4.3 (`ifc`, `ifczip`) | products with their structure and property sets; extruded, revolved and swept disc solids, B-reps of flat faces, tessellations, mapped items | the 3D export has it (ADR-0246) |
| VRML 1.0 and 2.0 | faces, basic solids, height fields | 2.0, as before |
| Collada 1.4, 1.5 | the scene's nodes and meshes | no |
| 3D Studio (`3ds`) | the editor's meshes | no |
| DXF, text and binary | 3D faces, polyface and polygon meshes, meshes, blocks with attributes | no |

* **All give the tree of ADR-0161,** in millimetres with Z up, and are written from the same solids.
* **What is not read is named.** An import that leaves something out says which kinds (curved faces of an IFC B-rep,
  the ACIS data of a DXF solid, openings cut into IFC parts). A file with nothing readable is refused with that reason.
* **Every reader has a budget** for corners and nesting, so that a small file cannot unfold into an endless one.
* **The surfaces of IGES go through the STEP import's mesher.** Its curves become points first.

### Still refused, each by name

* **ACIS (SAB, SAT), Parasolid, DWG solids, and the native files of CATIA, Creo, Inventor, NX, Revit, Solid Edge and
  SolidWorks:** their makers do not publish them. Users export STEP there.
* **Rhino:** its maker's reader is public, but it is a C++ library, which ADR-0120 rules out for the build and the
  packages on every system.
* **JT, PRC, Universal 3D:** public, but nothing here can check what we read or write against files of other programs
  (ADR-0145).
* **STEP as XML:** its schemas are sold, and no file of it was at hand.
* **Exact B-rep STEP** stays out: we keep meshes (ADR-0120).

## Verification

Files were exchanged with other programs once, by hand: IGES read from and into Open CASCADE (areas, bounds), 3MF
from and into trimesh (volumes, closed meshes), Collada from trimesh, DXF from ezdxf in text and binary (bounds), IFC
from IfcOpenShell (bounds, volumes). 3DS and VRML were checked on hand-made files only.

## Consequences

* A shape an IFC file cuts openings into shows without them.
* Round shapes of IFC and VRML have a fixed number of segments; those of STEP and IGES follow a tolerance.
