# ADR-0244: An own STEP reader

**Status:** accepted (2026-12-23) · **Spec:** P3D-048, MFG-039 (T14.11) · **Builds on:** ADR-0120 (part models and STEP
import), ADR-0145 (JT), ADR-0161 (harness model exchange)

## Context

ADR-0120 read STEP with `truck-stepio` and `truck-meshalgo` and refused every file with an entity they do not read:
offset surfaces, trimmed curves, faceted B-reps, B-reps with voids. We measured how that does on real files: 449 models
of the KiCad 3D library (CC-BY-SA 4.0 with an exception for use in designs), degree of detailing 3, 4 cores.

| | `truck` | own reader |
|---|---:|---:|
| Imported, closed mesh | 267 | 444 |
| Imported with open edges | 86 | 5 |
| Refused | 84 | 0 |
| Stopped at 20 s or 6 GB | 12 | 0 |
| Whole run | 74 s | 5 s |

The refusals were not the worst part. One in five meshes had gaps, some closed ones had the wrong shape (the hollow of a
battery holder filled, a coil's cylinder a third of its volume), and the slow files would have ended the program. These
come from `truck`'s tessellation, not from missing entity types, so adding types to it would not have helped.

## Decision

* **The reader is ours**, in `seized-io` (`step/`), one module per layer: `part21` (the file's records), `structure`
  (units, solids, placements, names, colours), `curve`, `surface`, `face` (one face to triangles) and `shape` (a solid
  to a model). `truck-*` and `ruststep` leave the build. `spade` (constrained Delaunay triangulation, pure Rust) joins.
* **Edges are divided once.** Both faces at an edge use the same points, so a mesh is closed by construction and not by
  joining near points afterwards.
* **Faces are meshed in the surface's parameters:** boundary unrolled over seams and poles, constrained Delaunay
  triangulation, points added inside until the chords keep the tolerance. When boundary chords cross because the
  tolerance is coarse for a narrow face, that face's edges are divided finer, in up to three rounds.
* **Geometry read:** line, circle, ellipse, hyperbola, parabola, B-spline (rational, Bézier, uniform), polyline,
  trimmed, composite, offset, surface and seam curves; plane, cylinder, cone, sphere, torus, B-spline, extrusion,
  revolution, offset and trimmed surfaces; advanced, face-surface and faceted faces; solids, solids with voids, faceted
  solids and surface models.
* **A face that cannot be read is left out and reported,** with its entity and number. ADR-0120 refused the whole file.
  A part of 2,000 faces with one missing is useful, and the user is told how many are missing, which was ADR-0120's
  reason for refusing. A file of which nothing can be read is still refused.
* **Colours** (`STYLED_ITEM`, a face's own before its shell's before its solid's) are kept per face group. The model file
  has a version 2 (`SZMODEL2`) with them. A model without colours is still written as version 1, so its hash, which is
  its identity (ADR-0120), stays the same. Older versions of the program cannot read version 2 files.
* **The side of a face follows `same_sense`,** as the standard says. Deriving it from the loops' direction was tried:
  some systems write loops the wrong way round, and in the library `same_sense` was the one that was right.
* **Imports run on a thread of their own.** The dialog shows the project's import settings, then progress by faces and
  *Cancel*, which takes effect at the next face. The items are committed on the interface thread, as one step, and only
  when the project the import was started for is still the open one. The `import3d` action waits for its import, as a
  script expects. The harness studio's model imports still run on the interface thread.
* **Guards on untrusted files:** nesting is limited to 64 levels, an assembly to 100,000 placements, and a panic in one
  face makes that face a missing one.

## Rejected

* **OpenCASCADE bindings:** the best coverage, but the reasons of ADR-0120 stand: a C++ toolchain on three platforms and
  a large native library for one import.
* **Repairing `truck`:** its tessellation joins separately divided faces by distance. Closed meshes need the shared
  edges above, which changes most of the crate.
* **Reading exact geometry into the project:** we still store meshes (ADR-0120). Nothing uses more.

## Verification

* `crates/seized-io/tests/step_corpus.rs` runs the reader over a folder given in `SEIZED_STEP_CORPUS` and counts closed,
  open, refused and missing. It is ignored by default: the files are too large for the repository.
* 1,349 files of the library (the 449 and 900 more, chosen at random): none refused, 1,341 closed, 8 with open edges,
  one face missing in one file, about 15 s in all. The open ones are mostly broken in the source.
* Of the 260 compared files that `truck` closed too, bounding boxes agree within 0.5 % of the diagonal, and volumes within
  5 % in 255. The five others were looked at, or their volume worked out by hand: ours is right.

## Consequences

* About 4,400 lines of geometry code are ours to maintain, with their tests, against 472 fewer lines of dependencies in
  the lock file.
* **What the library does not show:** most of its files come from Open CASCADE (FreeCAD, CadQuery), a few from Autodesk.
  Files of CATIA, NX, Creo, SolidWorks and Solid Edge are not covered, because no free set of them was reachable from
  the build environment. The corpus test is the way to check them.
