# ADR-0245: Drawing part models: instances, smooth shading, edges and transparency

**Status:** accepted (2026-12-23) · **Spec:** P3D-001, P3D-011, P3D-048 (T14.11) · **Builds on:** ADR-0118 (3D
viewport), ADR-0120 (part models), ADR-0164 (textures), ADR-0244 (colours from STEP files)

## Context

The 3D view turned every item into triangles in scene coordinates, gave each triangle its own flat normal and sent all of
it to the graphics card in one buffer, again after every change. Cylinders looked like prisms, faces ran together
without their edges, STEP colours had nowhere to go, and transparent items hid what was behind them whenever they were
drawn first.

Measured with 500 devices of 1,164 triangles (582,000 in all), release build, 1280 × 800, 4 samples, on `llvmpipe`, which
draws on the processor (4 cores):

| | before | after |
|---|---:|---:|
| Scene rebuilt and sent after a selection | 138 ms | 0.3 ms |
| Prepared per frame | 3.2 ms | 0.06 ms |
| Drawn per frame, without edges | 131 to 157 ms | 117 to 133 ms |
| Drawn per frame, with edges | | 176 ms |
| Drawn per frame, all transparent | | 230 to 260 ms |

## Decision

* **A part model is prepared once** (`seized_geom::drawn::Drawn`) and placed as often as the scene needs (`Placed`: model,
  transform, colour). Its vertices are on the graphics card once, whatever the number of placements. A selection changes
  only the list of instances.
* **The scene's own meshes stay meshes in scene coordinates** (axes, aids, routes, harness documents): they are made for the
  scene, so there is nothing to share. The harness views and the production view still use only these.
* **Smooth normals.** A corner takes the mean, by area, of the triangles around it that turn away by less than a limit:
  about 61° within one B-rep face, about 32° across faces. So a cylinder of two halves is round over its seam, and a
  chamfer of 45° keeps its edge. In a plain mesh, triangles sharing a point by its number count as one face.
* **Edges are the B-rep's** (ADR-0120 stores them), drawn as lines in a dark tone of the item's colour. An edge fades out
  between 12 and 3 pixels of length: small parts would turn black otherwise. Faces are moved back by a depth bias, so
  their edges are seen whole.
* **Colours:** a face with a colour from its file is drawn in it. A highlight (selected, colliding, fill state) covers
  it, because it has to be seen on every part.
* **Transparency:** opaque items first, then edges, then transparent items from the farthest to the nearest by their
  centres, each with its far sides before its near ones, without writing depth. Items that reach into each other can be
  sorted wrongly. Drawing them right needs a list of layers per pixel, which no drawing here has asked for.
* **The image export** (`raster3d`, ADR-0161's harness images) follows the same rules on the processor. A test compares
  the two pictures.

## Consequences

* A selection in a large cabinet no longer stops the view. What a frame costs now is the graphics card's time alone.
* **Not measured:** a real graphics card. The build environment has none. The measurement is a test to be run where there
  is one: `cargo test --release -p seized-schematic --lib frame_times -- --ignored --nocapture`. Both it and the
  picture comparison need a Vulkan device, so CI does not run them.
* Edges cost about 40 % more drawing time without a graphics card.
